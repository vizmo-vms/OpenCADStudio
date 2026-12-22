//! The application seam: every hook the upstream app calls under
//! `cfg(feature = "secureplan")`. With no SecurePlan activity they leave the
//! editor exactly as upstream draws and runs it.
//!
//! Hook points in upstream files (paths as of Open CAD Studio 2026.52):
//! - `src/main.rs`: the update helper (`--secureplan-update-helper`) runs
//!   before anything else; a process started by links alone decides before
//!   any window whether to start, and then starts without the editor window;
//! - `src/app/mod.rs`: the `Message::from` variant, the `secureplan`
//!   state field, the window title, and booting without the editor window;
//! - `src/app/update/mod.rs`: `Message::from` dispatch, keyboard
//!   capture while a SecurePlan dialog is open, the prompt window's close
//!   button, and refusing Save, Save As, plotting, printing and exports for a
//!   bound document;
//! - `src/app/update/file/save.rs`: no save of a bound document, a recovery copy
//!   instead of its autosave, recovery copies kept on exit, and a pending
//!   update's helper started on exit;
//! - `crates/ocs_io/src/io/update_check.rs`: the fork's release endpoints (the upstream
//!   check stays inert; `update` checks with the SecurePlan settings);
//! - `src/app/update/command/tabs.rs`: closing a bound document (Apply, Discard or
//!   Keep);
//! - `crates/ocs_io/src/io/mod.rs`: the entity admission limit (DSK-01);
//! - `src/app/view/mod.rs`: the subscription, the prompt-only window, the
//!   viewport overlay layer, the dialog layer above the in-canvas modals, and
//!   the home screen in place of the Start page, with no ribbon on it and no
//!   new-tab button (DSK-08);
//! - `src/app/tab_document.rs`: the home tab's name; `src/app/mod.rs`: the
//!   window icon (and the Start page's now unused parts in `src/app/mod.rs`,
//!   `src/app/helpers.rs` and `crates/ocs_ui/src/ui/ribbon/widgets.rs`);
//!   `crates/ocs_ui/src/ui/window/about.rs`: SecurePlan CAD's licence and source link;
//!   `build.rs`: the Windows executable's icon (DSK-08);
//! - `src/app/startup.rs`, `crates/ocs_ui/src/ui/window/options.rs`,
//!   `crates/ocs_io/src/io/file_association.rs`: no file-association prompt, control or
//!   registration;
//! - `crates/ocs_ui/src/ui/ribbon/mod.rs`: the SecurePlan ribbon tab, and no New, Open,
//!   Save, Save As or Print quick-access buttons (DSK-08);
//! - `src/app/commands/mod.rs`: SecurePlan commands and the command guard;
//! - `crates/ocs_io/src/io/xref.rs`, `crates/ocs_io/src/io/mod.rs`, `crates/ocs_render/src/scene/model/image_model.rs`,
//!   `crates/ocs_render/src/scene/model/pdf_raster.rs`, `crates/ocs_model/src/text/font_face.rs`,
//!   `crates/ocs_model/src/text/shx.rs`, `crates/ocs_render/src/scene/view/render.rs`,
//!   `crates/ocs_render/src/scene/model/material_model.rs`, `crates/ocs_render/src/scene/centerline.rs`,
//!   `src/app/annotation_data.rs`: the external-resource guard;
//! - `crates/ocs_io/src/io/mod.rs`, `src/app/automation.rs`, `src/main.rs`: diagnostics
//!   without file paths;
//! - `src/main.rs`, `src/app/automation.rs`: release builds refuse
//!   `--export`, `--dwg-thumbnail` and `--script` (DSK-08);
//! - `src/app/startup.rs`: no donation prompt; `src/app/view/mod.rs`: no
//!   status bar on the home screen (DSK-08);
//! - `src/cli.rs`, `crates/ocs_ui/src/ui/command_line.rs`,
//!   `crates/ocs_ui/src/ui/window/options/spacemouse.rs`, `crates/ocs_ui/src/input/spacemouse/navlib.rs`,
//!   `crates/ocs_commands/src/output/pdf_export.rs`, `crates/ocs_ui/src/ui/window/plugin_manager.rs`,
//!   `src/app/update/mod.rs`: "SecurePlan CAD" where upstream's name showed
//!   outside About (DSK-08).
//! - `crates/ocs_ui/src/ui/window/assistant.rs`,
//!   `crates/ocs_commands/src/modules/view/mod.rs`, `src/app/commands/ole.rs`:
//!   no assistant service or ribbon tool and no OLE document opened (DSK-02);
//! - `crates/ocs_commands/src/output/pdf_export.rs`: the published page
//!   (`secureplan_page_pdf`), drawn in drawing units through its own map
//!   with the published vertices and no fitted curves (CON-05);
//! - `src/app/update/undo_record_guard_known.txt` (tests only): SecurePlan's
//!   plan loads and replacements, which reset history as an open does;
//! - `crates/ocs_base/src/servers.rs`, `src/app/server_prompt.rs`,
//!   `crates/ocs_ui/src/ui/window/options.rs`: no file on another machine
//!   even on a server the user allowed, no question about servers and no
//!   servers setting (DSK-02);
//! - `src/app/update/file/save.rs` (`wblock_write`), `src/app/node_graph/ops.rs`
//!   (Write CSV), `src/app/commands/layers.rs` (LAYERSTATE EXPORT): no write
//!   of a bound document's content (DSK-03);
//! - `src/app/tool_windows.rs`, `src/app/view/mod.rs`,
//!   `crates/ocs_ui/src/ui/wrap_bar.rs`: no drawing tab detached into a
//!   window of its own (DSK-04).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use iced::{Element, Subscription, Task};

use super::bridge::{self, Bridge, BridgeEvent};
use super::guards::{command_verb, CommandGuard};
use super::pairing::{self, LaunchRequest};
use super::redact::Redacted;
use super::settings::{self, is_built_in, Settings, BUILT_IN_ORIGINS};
use super::trust::{Decision, PromptButton, Trust};
use super::ui::trust_dialog::{self, DialogKey};
use super::ui::{Action, Dialog};
use crate::app::{Message, OpenCADStudio};

/// Messages routed to the SecurePlan integration.
#[derive(Debug, Clone)]
pub enum Msg {
    /// A `secureplan-cad:` launch URL, from the OS hand-off or the test driver.
    Launch(Redacted<String>),
    /// Another launch without a URL: show the window (one window only).
    Focus,
    /// A launch URL (`Some`) or a request for the window (`None`) handed over
    /// by another launch; it is acted on only if taken with its receipt.
    HandedOff(Option<Redacted<String>>, Receipt),
    Bridge(BridgeEvent),
    TrustAnswer(bool),
    DialogKey(DialogKey),
    /// A link-started process has waited as long as its pairings can live.
    ColdStartExpired,
    /// Periodic while a SecurePlan document is open: `sessionState` changes,
    /// progress and notices.
    Tick,
    /// A drawing finished loading on a worker.
    Loaded(super::import::LoadDone),
    /// Apply's outputs finished building on a worker.
    ApplyBuilt(super::session::ApplyBuilt),
    /// The drawing check that opens Align or Apply finished on a worker.
    Checked(super::session::Checked),
    /// Conversion candidates were assembled on a worker.
    Converted(super::convert::Done),
    /// An export's drawing was read and the design added, on a worker.
    ExportComposed(super::export::ComposeDone),
    /// An export was written and checked, on a worker.
    ExportWritten(super::export::WriteDone),
    /// The export's Save dialog closed (tab id, export, chosen file).
    ExportPicked(u64, super::export::JobKey, Option<Redacted<PathBuf>>),
    /// An export was written to its file, on a worker.
    ExportSaved(super::export::SaveDone),
    /// The import file dialog closed (tab id, the drawing generation it was
    /// opened for, chosen file).
    ImportPicked(u64, u64, Option<Redacted<PathBuf>>),
    /// Mouse input in a dialog field.
    FormInput(usize, String),
    /// A dialog dropdown's choice (field, option).
    FormSelect(usize, usize),
    /// A dialog button.
    Action(Action),
    /// Time for the automatic update check (startup, then daily; DSK-07).
    UpdateDue,
    /// An update check finished (`true` when the user asked for it).
    UpdateChecked(bool, super::update::Checked),
    /// An update download finished and was verified, or failed.
    UpdateDownloaded(Result<super::update::Staged, String>),
    /// A `secureplan-test` stdin driver command.
    #[cfg(feature = "secureplan-test")]
    Driver(super::testdriver::Command),
}

impl From<Msg> for Message {
    fn from(msg: Msg) -> Self {
        Message::SecurePlan(crate::ui::messages::SecurePlanMsg::new(msg))
    }
}

/// SecurePlan state held by the application.
#[derive(Debug)]
pub struct State {
    /// Refuses file-writing commands (PLOT, WBLOCK, Save, …) for bound
    /// documents once configured.
    pub command_guard: CommandGuard,
    pub settings: Settings,
    /// Where `settings` are saved (the user's config directory).
    pub settings_path: Option<PathBuf>,
    pub trust: Trust,
    /// The listener; the process-wide one unless a test supplies its own.
    pub bridge: Option<Arc<Bridge>>,
    /// Started by a `secureplan-cad:` link alone: no editor window until a
    /// session opens.
    pub cold_start: bool,
    /// The window showing only the trust prompt while there is no editor window.
    pub prompt_window: Option<iced::window::Id>,
    /// Whether a pairing was handed to the bridge, so a windowless start has
    /// a session to wait for.
    pub pairing_started: bool,
    /// Bound documents and their sessions (DSK-03, BRG-05).
    pub sessions: super::session::Sessions,
    /// The SecurePlan dialog showing, if any (below the trust prompt).
    pub dialog: Option<Dialog>,
    /// The Apply progress dialog (PUB-03), kept apart from `dialog`: it shows
    /// whenever no other dialog does, so a question asked during an Apply
    /// (a reconnect, a close) covers it only until it is answered.
    pub apply_progress: Option<Box<super::ui::apply_progress::ApplyProgress>>,
    /// The alignment dialog, hidden while a length is measured in the drawing.
    pub measuring: Option<super::ui::align_dialog::Measuring>,
    /// The Align or Apply dialog waiting for its drawing check.
    pub checking: Option<super::session::Checking>,
    /// Whether a drawing check's worker is running, and the latest check
    /// waiting for it (an older waiting one is dropped unstarted).
    pub check_running: bool,
    pub check_pending: Option<super::session::PendingCheck>,
    pub recovery: super::recovery::Store,
    /// Whether the read-only design overlay is drawn (OVL-01).
    pub overlay_visible: bool,
    pub next_job: u64,
    /// Per bound tab, the load or import whose result is awaited; any other
    /// result for that tab is dropped.
    pub load_jobs: std::collections::HashMap<u64, u64>,
    /// Per bound tab: whether a parser worker is running, and the latest
    /// load waiting for it (older waiting loads are dropped unstarted).
    pub loads_running: std::collections::HashSet<u64>,
    pub loads_pending: std::collections::HashMap<u64, super::import::PendingLoad>,
    /// Worker jobs (parses, Apply builds) still running. While any runs,
    /// external references stay refused even if every bound tab closed.
    pub workers: usize,
    /// How long a message may wait for a transfer before the session is
    /// ended (tests shorten it).
    pub transfer_wait: Duration,
    /// Unit tests stand in for the import file picker with this file.
    #[cfg(test)]
    pub test_pick: Option<PathBuf>,
    /// Unit tests can hold worker jobs to interleave their completions.
    #[cfg(test)]
    pub held_jobs: Option<HeldJobs>,
    /// Unit tests stand in for an open export Save dialog: a written export
    /// with no file waits in `Saving`.
    #[cfg(test)]
    pub test_hold_save: bool,
    /// Unit tests make the next worker job panic.
    #[cfg(test)]
    pub test_panic_next_job: bool,
    /// A notice for the command line once the editor runs (expired recovery copies).
    pub notice: Option<String>,
    /// The main window is closing and SecurePlan drawings are being decided.
    pub quitting: bool,
    /// Updates from the fork's GitHub Releases (DSK-07).
    pub update: super::update::Updater,
    /// No standalone CAD use (DSK-08): nothing opens, creates or saves a
    /// drawing outside a session. Off only in unit tests, where upstream's
    /// own tests open and save drawings of their own.
    pub no_standalone: bool,
}

impl Default for State {
    fn default() -> Self {
        let settings_path = settings::path();
        let mut command_guard = CommandGuard::default();
        for verb in super::session::REFUSED_COMMANDS {
            command_guard.refuse(verb);
        }
        let mut state = Self {
            command_guard,
            settings: settings_path.as_deref().map(Settings::load_from).unwrap_or_default(),
            settings_path,
            trust: Trust::default(),
            bridge: None,
            cold_start: COLD_START.load(Ordering::SeqCst),
            prompt_window: None,
            pairing_started: false,
            sessions: Default::default(),
            dialog: None,
            apply_progress: None,
            measuring: None,
            checking: None,
            check_running: false,
            check_pending: None,
            recovery: Default::default(),
            overlay_visible: true,
            next_job: 0,
            load_jobs: Default::default(),
            loads_running: Default::default(),
            loads_pending: Default::default(),
            workers: 0,
            transfer_wait: super::session::TRANSFER_WAIT,
            #[cfg(test)]
            test_pick: None,
            #[cfg(test)]
            held_jobs: None,
            #[cfg(test)]
            test_hold_save: false,
            #[cfg(test)]
            test_panic_next_job: false,
            notice: None,
            quitting: false,
            update: Default::default(),
            no_standalone: !cfg!(test),
        };
        // Recovery copies older than 30 days go, with a notice (DSK-03).
        // Unit tests never touch the user's folder.
        if !cfg!(test) {
            let deleted = state.recovery.sweep(std::time::SystemTime::now());
            if deleted > 0 {
                state.notice = Some(format!(
                    "SecurePlan: {deleted} recovery cop{} older than 30 days {} deleted.",
                    if deleted == 1 { "y" } else { "ies" },
                    if deleted == 1 { "was" } else { "were" }
                ));
            }
            // What the update helper did before this start (DSK-07).
            super::update::sweep_stale(&state.update.staging_root);
            if let Some(outcome) = super::update_helper::result_path().and_then(|path| super::update_helper::take_outcome(&path)) {
                state.show_update_outcome(outcome);
            }
        }
        state
    }
}

impl State {
    /// At the first start after an update: a notice when it installed, the
    /// reason in a dialog when it did not (DSK-07).
    pub(crate) fn show_update_outcome(&mut self, outcome: super::update_helper::Outcome) {
        if outcome.installed {
            let line = format!("SecurePlan: {}", outcome.message);
            self.notice = Some(match self.notice.take() {
                Some(notice) => format!("{notice} {line}"),
                None => line,
            });
        } else {
            self.dialog = Some(Dialog::notice(
                "Update not installed",
                vec![format!("SecurePlan CAD {} was not installed.", outcome.version), outcome.message],
            ));
        }
    }
}

/// Worker jobs a unit test holds, to run them later in a chosen order.
#[cfg(test)]
#[derive(Default)]
pub struct HeldJobs(pub Vec<Box<dyn FnOnce() -> Msg + Send>>);

#[cfg(test)]
impl std::fmt::Debug for HeldJobs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HeldJobs({})", self.0.len())
    }
}

#[cfg(test)]
impl OpenCADStudio {
    /// Run held job `index` and deliver its result.
    pub(crate) fn secureplan_release_job(&mut self, index: usize) -> Task<Message> {
        let job = self.secureplan.held_jobs.as_mut().expect("jobs are held").0.remove(index);
        let message = job();
        self.secureplan_update(message)
    }
}

// ── Starting from a link ────────────────────────────────────────────────────

static COLD_START: AtomicBool = AtomicBool::new(false);

/// How long a link-started process waits for a session: a pairing's lifetime
/// plus a handshake begun just before it expired.
pub const COLD_START_WAIT: Duration = Duration::from_secs(pairing::TOKEN_TTL.as_secs() + bridge::HANDSHAKE_TIMEOUT.as_secs());

/// What a process started only by `secureplan-cad:` links does, decided
/// before any window exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColdStart {
    /// Every link is invalid or from a website that may never pair: open nothing.
    Exit,
    /// Start without the editor window: a trusted website pairs silently and
    /// the editor appears when its session opens; a new one shows only the
    /// trust prompt.
    Windowless,
}

pub fn cold_start(urls: &[String], settings: &Settings) -> ColdStart {
    let eligible = urls
        .iter()
        .filter_map(|url| pairing::parse_launch_url(url).ok())
        .any(|request| super::trust::origin_eligible(&request.origin, settings.developer_loopback_origins));
    if eligible {
        ColdStart::Windowless
    } else {
        ColdStart::Exit
    }
}

/// For `main`, when the process was started by links alone: whether to start
/// at all. Starting, the application boots without the editor window.
pub fn begin_cold_start(urls: &[String]) -> bool {
    let settings = settings::path().as_deref().map(Settings::load_from).unwrap_or_default();
    let start = cold_start(urls, &settings) == ColdStart::Windowless;
    COLD_START.store(start, Ordering::SeqCst);
    start
}

fn after(wait: Duration, message: Message) -> Task<Message> {
    let (sender, receiver) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        std::thread::sleep(wait);
        let _ = sender.send(());
    });
    Task::perform(async move { receiver.await.ok() }, move |_| message.clone())
}

// ── Launch inbox ────────────────────────────────────────────────────────────

struct Inbox {
    sender: Mutex<mpsc::Sender<Msg>>,
    receiver: Mutex<Option<mpsc::Receiver<Msg>>>,
}

fn inbox() -> &'static Inbox {
    static INBOX: OnceLock<Inbox> = OnceLock::new();
    INBOX.get_or_init(|| {
        let (sender, receiver) = mpsc::channel();
        Inbox { sender: Mutex::new(sender), receiver: Mutex::new(Some(receiver)) }
    })
}

/// For `main`, when the macOS launcher started this process while a link is
/// on its way: boot without the editor window, as a link start does.
pub fn begin_awaiting_launch() {
    COLD_START.store(true, Ordering::SeqCst);
}

/// Hand a launch URL to the running application (OS hand-off, test driver).
pub fn deliver_launch(url: String) {
    let _ = inbox().sender.lock().unwrap_or_else(|e| e.into_inner()).send(Msg::Launch(url.into()));
}

/// The answer to a handed-over request: sent once the application has
/// taken it, unless the hand-off gave up first.
#[derive(Clone)]
pub struct Receipt(Arc<Mutex<Option<mpsc::Sender<()>>>>);

impl std::fmt::Debug for Receipt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Receipt")
    }
}

impl Receipt {
    pub fn new(sender: mpsc::Sender<()>) -> Self {
        Self(Arc::new(Mutex::new(Some(sender))))
    }

    /// The application takes the request: `false` when the hand-off has
    /// given up on it already.
    fn take(&self) -> bool {
        match self.0.lock().unwrap_or_else(|e| e.into_inner()).take() {
            Some(sender) => sender.send(()).is_ok(),
            None => false,
        }
    }

    /// The hand-off gives up: `true` if the application took it meanwhile.
    fn withdraw(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take().is_none()
    }
}

/// A request another launch handed over (the hand-off listener): whether the
/// application took it within [`handoff::TAKE_WAIT`](super::handoff::TAKE_WAIT).
pub fn hand_off(request: super::handoff::Request) -> bool {
    let (sender, receiver) = mpsc::channel();
    let receipt = Receipt::new(sender);
    let url = match request {
        super::handoff::Request::Launch(url) => Some(url.into()),
        super::handoff::Request::Focus => None,
    };
    if inbox().sender.lock().unwrap_or_else(|e| e.into_inner()).send(Msg::HandedOff(url, receipt.clone())).is_err() {
        return false;
    }
    receiver.recv_timeout(super::handoff::TAKE_WAIT).is_ok() || receipt.withdraw()
}

/// Forward a blocking std receiver into an iced subscription stream.
fn forward<T: Send + 'static>(
    receiver: Option<mpsc::Receiver<T>>,
    wrap: fn(T) -> Message,
) -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(16, move |output: iced::futures::channel::mpsc::Sender<Message>| async move {
        if let Some(receiver) = receiver {
            std::thread::spawn(move || {
                use iced::futures::SinkExt;
                let mut output = output;
                for item in receiver {
                    if pollster::block_on(output.send(wrap(item))).is_err() {
                        break;
                    }
                }
            });
        }
        std::future::pending::<()>().await;
    })
}

fn bridge_events() -> impl iced::futures::Stream<Item = Message> {
    forward(bridge::global().and_then(|bridge| bridge.take_events()), |event| {
        Message::from(Msg::Bridge(event))
    })
}

#[cfg(feature = "secureplan-test")]
fn driver_commands() -> impl iced::futures::Stream<Item = Message> {
    forward(super::testdriver::take_commands(), |command| Message::from(Msg::Driver(command)))
}

fn launches() -> impl iced::futures::Stream<Item = Message> {
    let receiver = inbox().receiver.lock().unwrap_or_else(|e| e.into_inner()).take();
    forward(receiver, Message::from)
}

fn dialog_key(event: iced::Event, status: iced::event::Status, _window: iced::window::Id) -> Option<Message> {
    match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            let key = DialogKey::from_key(&key, modifiers)?;
            // A text field focused with the mouse already took the typing.
            let typed = matches!(key, DialogKey::Char(_) | DialogKey::Backspace);
            (!(typed && status == iced::event::Status::Captured)).then_some(Message::from(Msg::DialogKey(key)))
        }
        _ => None,
    }
}

impl OpenCADStudio {
    pub(crate) fn secureplan_update(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Launch(url) => self.secureplan_launch(url.expose()),
            Msg::Focus => self.secureplan_focus(),
            // Exiting, this process takes nothing more: the other launch
            // retries and starts afresh once this one has ended.
            Msg::HandedOff(_, receipt) if super::handoff::stopping() || !receipt.take() => Task::none(),
            Msg::HandedOff(Some(url), _) => self.secureplan_launch(url.expose()),
            Msg::HandedOff(None, _) => self.secureplan_focus(),
            Msg::TrustAnswer(accept) => self.secureplan_answer_trust(accept),
            Msg::DialogKey(key) if self.secureplan.trust.prompt().is_some() => match key {
                DialogKey::Next | DialogKey::Previous | DialogKey::Left | DialogKey::Right => {
                    self.secureplan.trust.move_focus();
                    Task::none()
                }
                DialogKey::Activate | DialogKey::Space => {
                    let accept = self.secureplan.trust.prompt().is_some_and(|p| p.focus == PromptButton::Allow);
                    self.secureplan_answer_trust(accept)
                }
                DialogKey::Cancel => self.secureplan_answer_trust(false),
                DialogKey::Char(_) | DialogKey::Backspace => Task::none(),
            },
            Msg::DialogKey(key) => {
                let form = match (self.secureplan.dialog.as_mut(), self.secureplan.apply_progress.as_mut()) {
                    (Some(dialog), _) => Some(dialog.form_mut()),
                    (None, progress) => progress.map(|progress| &mut progress.form),
                };
                let action = form.and_then(|form| form.key(key));
                self.secureplan_refresh_dialog();
                match action {
                    Some(action) => self.secureplan_action(action),
                    None => Task::none(),
                }
            }
            Msg::FormInput(index, value) => {
                if let Some(dialog) = self.secureplan.dialog.as_mut() {
                    dialog.form_mut().set_text(index, value);
                    dialog.form_mut().focus = index;
                }
                Task::none()
            }
            Msg::FormSelect(index, option) => {
                if let Some(dialog) = self.secureplan.dialog.as_mut() {
                    dialog.form_mut().select(index, option);
                    dialog.form_mut().focus = index;
                }
                self.secureplan_refresh_dialog();
                Task::none()
            }
            Msg::Action(action) => self.secureplan_action(action),
            Msg::UpdateDue => self.secureplan_check_updates(false),
            Msg::UpdateChecked(manual, checked) => self.secureplan_update_checked(manual, checked),
            Msg::UpdateDownloaded(result) => self.secureplan_update_downloaded(result),
            Msg::Tick => {
                if let Some(notice) = self.secureplan.notice.take() {
                    self.command_line.push_info(&notice);
                }
                self.secureplan_expire_waiting();
                self.secureplan_check_apply_progress();
                self.secureplan_show_waiting_export();
                self.secureplan_report_states();
                Task::none()
            }
            Msg::Loaded(done) => {
                self.secureplan_worker_done();
                self.secureplan_loaded(done)
            }
            Msg::ApplyBuilt(built) => {
                self.secureplan_worker_done();
                self.secureplan_apply_built(built)
            }
            Msg::Checked(done) => {
                self.secureplan_worker_done();
                self.secureplan_checked(done)
            }
            Msg::Converted(done) => {
                self.secureplan_worker_done();
                self.secureplan_converted(done)
            }
            Msg::ExportComposed(done) => {
                self.secureplan_worker_done();
                self.secureplan_export_composed(done)
            }
            Msg::ExportWritten(done) => {
                self.secureplan_worker_done();
                self.secureplan_export_written(done)
            }
            Msg::ExportPicked(tab_id, key, path) => self.secureplan_export_picked(tab_id, key, path.map(|path| path.expose().clone())),
            Msg::ExportSaved(done) => {
                self.secureplan_worker_done();
                self.secureplan_export_saved(done);
                Task::none()
            }
            Msg::ImportPicked(tab_id, generation, Some(path)) => {
                // The tab the picker was opened for, if it may still import.
                if let Err(reason) = self.secureplan_can_edit_tab(tab_id) {
                    self.command_line.push_error(&reason);
                    return Task::none();
                }
                // The drawing the user agreed to replace, or the empty survey,
                // is still the one there: nothing replaced it meanwhile (a
                // plan update, a reconnect or a restore) (PUB-01).
                if self.secureplan.sessions.by_tab(tab_id).is_some_and(|bound| bound.generation != generation) {
                    self.command_line.push_error(
                        "SecurePlan: the survey's drawing changed while you chose a file, so nothing was imported. Choose Open drawing again.",
                    );
                    return Task::none();
                }
                self.secureplan_import_path(tab_id, path.expose())
            }
            Msg::ImportPicked(_, _, None) => Task::none(),
            #[cfg(feature = "secureplan-test")]
            Msg::Driver(command) => self.secureplan_driver(command),
            Msg::Bridge(event) => self.secureplan_bridge_event(event),
            // Nothing opened in time: leave without ever showing the editor.
            Msg::ColdStartExpired if self.windows.main_window.is_none() => self.exit_app(),
            Msg::ColdStartExpired => Task::none(),
        }
    }

    /// A link start (or the macOS launcher's awaiting start) leaves if no
    /// session opens in time, even when no link ever arrives.
    pub(crate) fn secureplan_cold_start_expiry(&self) -> Task<Message> {
        after(COLD_START_WAIT, Message::from(Msg::ColdStartExpired))
    }

    /// Bring the editor window to the front for another launch: restored if
    /// minimised, then focused. Waiting for a session with no window yet,
    /// the launch opens the editor as a first launch would.
    fn secureplan_focus(&mut self) -> Task<Message> {
        if self.windows.main_window.is_none() && self.secureplan_windowless() {
            return Task::batch([self.open_main_window(), self.focus_cmd_input()]);
        }
        self.secureplan_raise_window()
    }

    /// Restore the editor window if minimised, then focus it.
    fn secureplan_raise_window(&self) -> Task<Message> {
        match self.windows.main_window {
            Some(id) => iced::window::minimize(id, false).chain(iced::window::gain_focus(id)),
            None => Task::none(),
        }
    }

    /// Whether the editor window is still waiting for a session.
    fn secureplan_windowless(&self) -> bool {
        self.secureplan.cold_start && self.windows.main_window.is_none()
    }

    /// The small window that shows only the trust prompt.
    fn secureplan_open_prompt_window(&mut self) -> Task<Message> {
        if self.secureplan.prompt_window.is_some() {
            return Task::none();
        }
        let (id, open) = iced::window::open(iced::window::Settings {
            size: iced::Size::new(560.0, 320.0),
            position: iced::window::Position::Centered,
            resizable: false,
            exit_on_close_request: false,
            icon: super::home::window_icon(),
            ..Default::default()
        });
        self.secureplan.prompt_window = Some(id);
        Task::batch([open.map(|_| Message::Noop), iced::window::gain_focus(id)])
    }

    fn secureplan_close_prompt_window(&mut self) -> Task<Message> {
        match self.secureplan.prompt_window.take() {
            Some(id) => iced::window::close(id),
            None => Task::none(),
        }
    }

    /// The prompt-only window's close button declines, like Escape.
    pub(crate) fn secureplan_window_close_requested(&mut self, id: iced::window::Id) -> Option<Task<Message>> {
        if self.secureplan.prompt_window == Some(id) {
            return Some(self.secureplan_answer_trust(false));
        }
        if self.windows.main_window != Some(id) {
            return None;
        }
        // Quitting: each SecurePlan drawing with unapplied work is decided
        // first (Apply, Discard or Keep, DSK-03); then the upstream prompt
        // handles any other unsaved drawing.
        match (0..self.tabs.len()).find(|&index| self.secureplan_has_unapplied(index)) {
            Some(index) => {
                self.secureplan.quitting = true;
                self.active_tab = index;
                let tab_id = self.tabs[index].id;
                self.secureplan_open_close_dialog(tab_id);
                Some(Task::none())
            }
            None => {
                self.secureplan.quitting = false;
                None
            }
        }
    }

    /// After a bound tab closed during a quit, go on quitting.
    fn secureplan_continue_quit(&mut self, closed: Task<Message>) -> Task<Message> {
        match (self.secureplan.quitting, self.windows.main_window) {
            (true, Some(id)) => Task::batch([closed, Task::done(Message::Window(crate::ui::messages::WindowMsg::CloseRequested(id)))]),
            _ => closed,
        }
    }

    /// The view of a SecurePlan-owned window, if `id` is one.
    pub(crate) fn secureplan_window_view(&self, id: iced::window::Id) -> Option<Element<'_, Message>> {
        if self.secureplan.prompt_window != Some(id) {
            return None;
        }
        let base: Element<'_, Message> = iced::widget::Space::new().width(iced::Length::Fill).height(iced::Length::Fill).into();
        Some(match self.secureplan.trust.prompt() {
            Some(prompt) => trust_dialog::view(base, prompt),
            None => base,
        })
    }

    pub(crate) fn secureplan_bridge(&mut self) -> Option<Arc<Bridge>> {
        if self.secureplan.bridge.is_none() {
            self.secureplan.bridge = bridge::global_arc();
            self.secureplan_sync_trust();
        }
        self.secureplan.bridge.clone()
    }

    /// Tell the bridge which origins may pair now. Revoking an origin or
    /// turning the developer setting off drops its pending pairings and
    /// handshakes and closes its sessions (BRG-02).
    fn secureplan_sync_trust(&self) {
        let Some(bridge) = &self.secureplan.bridge else { return };
        let settings = &self.secureplan.settings;
        let allowed = settings
            .allowed_origins()
            .into_iter()
            .filter(|origin| super::trust::origin_eligible(origin, settings.developer_loopback_origins))
            .collect();
        bridge.set_trusted_origins(allowed);
    }

    fn secureplan_launch(&mut self, url: &str) -> Task<Message> {
        let windowless = self.secureplan_windowless();
        let request = match pairing::parse_launch_url(url) {
            Ok(request) => request,
            Err(error) => {
                self.command_line
                    .push_warning(&format!("SecurePlan: ignored an invalid SecurePlan CAD link ({}).", error.reason()));
                return self.secureplan_leave_if_nothing_waits();
            }
        };
        let received = Instant::now();
        let decision = self.secureplan.trust.on_launch(request, &self.secureplan.settings, received);
        if !windowless {
            if let Decision::Pair(request) = decision {
                self.secureplan_pair(request, received);
            }
            return Task::none();
        }
        // No editor yet: a trusted website pairs silently, a new one gets the
        // prompt on its own; either way the process leaves if no session
        // opens while the pairing can live.
        let shown = match decision {
            Decision::Pair(request) => {
                self.secureplan_pair(request, received);
                Task::none()
            }
            Decision::Prompt => self.secureplan_open_prompt_window(),
            // A link no website may use (BRG-02), or one that must wait.
            Decision::Ignore => return self.secureplan_leave_if_nothing_waits(),
        };
        Task::batch([shown, after(COLD_START_WAIT, Message::from(Msg::ColdStartExpired))])
    }

    /// A windowless start that has nothing to wait for (no trust prompt and
    /// no pairing started) leaves at once, as a link start that no website
    /// may use does (BRG-02).
    fn secureplan_leave_if_nothing_waits(&mut self) -> Task<Message> {
        if self.secureplan_windowless() && self.secureplan.trust.prompt().is_none() && !self.secureplan.pairing_started {
            return self.exit_app();
        }
        Task::none()
    }

    fn secureplan_answer_trust(&mut self, accept: bool) -> Task<Message> {
        let closed = self.secureplan_close_prompt_window();
        let settings = &mut self.secureplan.settings;
        let Some((request, received)) = self.secureplan.trust.answer(accept, settings, Instant::now()) else {
            // Declined with no editor open: nothing more will happen.
            if self.secureplan_windowless() {
                return Task::batch([closed, self.exit_app()]);
            }
            return closed;
        };
        self.secureplan_save_settings();
        self.secureplan_pair(request, received);
        closed
    }

    fn secureplan_save_settings(&mut self) {
        let saved = match &self.secureplan.settings_path {
            Some(path) => self.secureplan.settings.save_to(path),
            None => Err(std::io::Error::other("no configuration directory")),
        };
        if saved.is_err() {
            self.command_line.push_error("SecurePlan: the settings could not be saved.");
        }
    }

    fn secureplan_pair(&mut self, request: LaunchRequest, received: Instant) {
        match self.secureplan_bridge() {
            Some(bridge) => {
                self.secureplan_sync_trust();
                bridge.add_pending_received(request, received);
                self.secureplan.pairing_started = true;
            }
            None => self.command_line.push_error(
                "SecurePlan CAD could not listen on 127.0.0.1:47815–47819. Close other copies of SecurePlan CAD and try again.",
            ),
        }
    }

    fn secureplan_bridge_event(&mut self, event: BridgeEvent) -> Task<Message> {
        match event {
            BridgeEvent::Opened { session, origin, survey, intent, needs_confirmation } => {
                self.command_line.push_info(&format!("SecurePlan: connected to {origin}."));
                if needs_confirmation {
                    // Re-pairing to a drawing that is open here (BRG-05).
                    self.secureplan.dialog = Some(Dialog::choice(
                        "Reconnect this drawing?",
                        vec![format!("{origin} wants to reconnect a SecurePlan drawing that is open here.")],
                        vec![
                            ("Reconnect".to_string(), Action::Repair(session, true)),
                            ("Don't reconnect".to_string(), Action::Repair(session, false)),
                        ],
                    ));
                }
                self.secureplan_session_opened(session, origin, survey, intent);
                // The editor appears once there is a session to work in; an
                // editor already open comes forward for it (DSK-04). A pairing
                // still pending never moves it (BRG-02).
                if self.secureplan_windowless() {
                    return Task::batch([self.open_main_window(), self.focus_cmd_input()]);
                }
                return self.secureplan_raise_window();
            }
            BridgeEvent::Closed { session, .. } => {
                if self.secureplan.sessions.by_session_mut(session).is_some() {
                    self.command_line.push_info("SecurePlan: disconnected. Your edits stay here; open the survey from SecurePlan again to Apply them.");
                } else {
                    self.command_line.push_info("SecurePlan: disconnected.");
                }
                self.secureplan_session_closed(session);
            }
            BridgeEvent::Message { session, message } => {
                if let super::protocol::Inbound::Session { kind, request_id, body } = message {
                    return self.secureplan_message(session, kind, request_id, body);
                }
            }
            BridgeEvent::Transfer { session, transfer } => return self.secureplan_transfer(session, transfer),
        }
        Task::none()
    }

    pub(crate) fn secureplan_subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![Subscription::run(bridge_events), Subscription::run(launches)];
        #[cfg(feature = "secureplan-test")]
        subscriptions.push(Subscription::run(driver_commands));
        if self.secureplan_dialog_open() {
            subscriptions.push(iced::event::listen_with(dialog_key));
        }
        // Automatic update checks: at startup, then daily, unless turned off.
        if self.secureplan.update.automatic(&self.secureplan.settings) {
            subscriptions.push(Subscription::run(super::update::schedule));
        }
        if !self.secureplan.sessions.bound.is_empty() || self.secureplan.notice.is_some() || !self.secureplan.sessions.deferred.is_empty() {
            subscriptions.push(iced::time::every(Duration::from_millis(500)).map(|_| Message::from(Msg::Tick)));
        }
        // The Apply progress dialog's stage and bytes sent, redrawn often.
        if self.secureplan.apply_progress.as_ref().is_some_and(|d| !d.finished()) {
            subscriptions.push(iced::time::every(Duration::from_millis(150)).map(|_| Message::Noop));
        }
        Subscription::batch(subscriptions)
    }

    /// Whether a SecurePlan dialog owns the keyboard.
    pub(crate) fn secureplan_dialog_open(&self) -> bool {
        self.secureplan.trust.prompt().is_some() || self.secureplan.dialog.is_some() || self.secureplan.apply_progress.is_some()
    }

    /// Non-entity layer drawn over the drawing viewport, below the viewport's
    /// input layers: the read-only design overlay (OVL-01). `None` draws
    /// nothing.
    pub(crate) fn secureplan_viewport_overlay(&self) -> Option<Element<'_, Message>> {
        self.secureplan_overlay_layer()
    }

    /// SecurePlan dialogs stacked above the editor and its in-canvas modals.
    pub(crate) fn secureplan_view_layer<'a>(&'a self, base: Element<'a, Message>) -> Element<'a, Message> {
        match (self.secureplan.trust.prompt(), &self.secureplan.dialog) {
            (Some(prompt), _) => trust_dialog::view(base, prompt),
            (None, Some(dialog)) => super::ui::view(base, dialog),
            (None, None) if self.secureplan.apply_progress.is_some() => {
                super::ui::progress_view(base, self.secureplan.apply_progress.as_deref().expect("checked"))
            }
            // An empty survey offers Open drawing over its empty document.
            (None, None) => match self.secureplan_empty_session_card() {
                Some(card) => iced::widget::stack![base, card].into(),
                None => base,
            },
        }
    }

    /// Run `work` off the UI thread and handle its message when it is done.
    /// If `work` panics, `failed` is delivered instead, so the operation it
    /// belongs to always ends (never busy for good). Unit tests run it at
    /// once, on their own thread.
    pub(crate) fn secureplan_run_job<F>(&mut self, work: F, failed: Msg) -> Task<Message>
    where
        F: FnOnce() -> Msg + Send + 'static,
    {
        // References stay refused for the worker's whole life (DSK-02).
        self.secureplan.workers += 1;
        self.secureplan_refresh_guards();
        #[cfg(test)]
        let test_panic = std::mem::take(&mut self.secureplan.test_panic_next_job);
        let guarded = move || {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                #[cfg(test)]
                if test_panic {
                    panic!("a worker failed (test)");
                }
                work()
            }))
            .unwrap_or(failed)
        };
        #[cfg(test)]
        {
            if let Some(held) = self.secureplan.held_jobs.as_mut() {
                held.0.push(Box::new(guarded));
                return Task::none();
            }
            let message = guarded();
            self.secureplan_update(message)
        }
        #[cfg(not(test))]
        {
            let (sender, receiver) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = sender.send(guarded());
            });
            Task::perform(async move { receiver.await.ok() }, |message| match message {
                Some(message) => Message::from(message),
                None => Message::Noop,
            })
        }
    }

    /// A worker finished: references may be allowed again if nothing else
    /// needs them refused.
    fn secureplan_worker_done(&mut self) {
        self.secureplan.workers = self.secureplan.workers.saturating_sub(1);
        self.secureplan_refresh_guards();
    }

    /// Keep a form dialog's derived state in step with its fields.
    fn secureplan_refresh_dialog(&mut self) {
        match self.secureplan.dialog.as_mut() {
            Some(Dialog::Align(dialog)) => dialog.refresh(),
            Some(Dialog::Apply(dialog)) => dialog.refresh(),
            Some(Dialog::Export(dialog)) => dialog.refresh(),
            _ => {}
        }
    }

    /// Carry out a dialog button.
    pub(crate) fn secureplan_action(&mut self, action: Action) -> Task<Message> {
        // The dialog that asked closes, unless the action keeps it.
        let keeps_dialog =
            matches!(
                action,
                Action::AlignConfirm
                    | Action::AlignMeasure
                    | Action::ApplyConfirm
                    | Action::ApplyReset
                    | Action::ApplyProgressCancel
                    | Action::ApplyProgressClose
                    | Action::ExportSave
                    | Action::ExportCancel
            );
        if !keeps_dialog {
            self.secureplan.dialog = None;
        }
        // Anything but Discard or Keep in the close prompt stops a quit and
        // abandons a Close All.
        if !matches!(action, Action::CloseDiscard(_) | Action::CloseKeep(_)) {
            self.secureplan.quitting = false;
            self.pending.pending_tab_closes.clear();
        }
        let task = match action {
            Action::Dismiss => Task::none(),
            Action::CancelLoad(tab_id) => {
                self.secureplan_cancel_load(tab_id);
                Task::none()
            }
            Action::CloseApply(tab_id) => {
                if let Some(index) = self.secureplan_tab_index(tab_id) {
                    self.active_tab = index;
                }
                self.secureplan_begin_apply()
            }
            Action::CloseDiscard(tab_id) => {
                self.secureplan_discard_recovery(tab_id);
                let closed = self.secureplan_close_tab(tab_id);
                self.secureplan_continue_quit(closed)
            }
            Action::CloseKeep(tab_id) => {
                let kept = self
                    .secureplan_tab_index(tab_id)
                    .is_some_and(|index| self.secureplan_keep_recovery(index) != super::session::Preserve::Failed);
                if kept {
                    let closed = self.secureplan_close_tab(tab_id);
                    self.secureplan_continue_quit(closed)
                } else {
                    // Nothing closes without its copy.
                    self.secureplan.quitting = false;
                    self.pending.pending_tab_closes.clear();
                    self.secureplan.dialog = Some(Dialog::notice(
                        "Not closed",
                        vec!["The recovery copy could not be saved, so the drawing stays open with your edits.".into()],
                    ));
                    Task::none()
                }
            }
            // Answering the recovery offer continues an import the page
            // asked for.
            Action::RecoveryRestore(tab_id) => {
                self.secureplan_restore_recovery(tab_id);
                self.secureplan_continue_import(tab_id)
            }
            Action::RecoveryDiscard(tab_id) => {
                self.secureplan_discard_recovery(tab_id);
                self.secureplan_continue_import(tab_id)
            }
            Action::RecoveryLater(tab_id) => self.secureplan_continue_import(tab_id),
            Action::Repair(session, accept) => {
                if let Some(bridge) = self.secureplan_bridge() {
                    bridge.confirm(session, accept);
                }
                Task::none()
            }
            Action::Command(command) => self.dispatch_command(command),
            Action::ImportReplace(tab_id) => self.secureplan_pick_import(tab_id),
            Action::ShowSurvey(tab_id) => match self.secureplan_tab_index(tab_id) {
                Some(index) => self.update(Message::Tab(crate::ui::messages::TabMsg::Switch(index))),
                None => Task::none(),
            },
            Action::AlignConfirm => self.secureplan_confirm_align(),
            Action::AlignMeasure => {
                self.secureplan_measure_start();
                Task::none()
            }
            Action::ApplyConfirm => self.secureplan_confirm_apply(),
            Action::ApplyReset => {
                if let Some(Dialog::Apply(dialog)) = self.secureplan.dialog.as_mut() {
                    dialog.reset_window();
                }
                Task::none()
            }
            Action::ApplyProgressCancel => {
                self.secureplan_apply_progress_cancel();
                Task::none()
            }
            Action::ApplyProgressClose => {
                if self.secureplan.dialog.is_none() {
                    self.secureplan.apply_progress = None;
                }
                Task::none()
            }
            Action::Convert(tab_id, kind) => self.secureplan_convert(tab_id, kind),
            Action::ExportSave => self.secureplan_export_save(),
            Action::ExportCancel => {
                self.secureplan_export_cancel();
                Task::none()
            }
            Action::UpdateStart => self.secureplan_update_start(),
            Action::UpdateKeepAndStart => self.secureplan_update_keep_and_start(),
            Action::UpdateApplyFirst(tab_id) => self.secureplan_update_apply_first(tab_id),
            Action::UpdateInstall => self.secureplan_update_install(),
            Action::UpdateCancelDownload => {
                self.secureplan_update_cancel_download();
                Task::none()
            }
        };
        // An export dialog that waited for this one comes up now.
        self.secureplan_show_waiting_export();
        task
    }

    /// Run a SecurePlan command, or refuse a guarded one. `None` lets the
    /// command run normally.
    pub(crate) fn secureplan_dispatch(&mut self, command: &str) -> Option<Task<Message>> {
        let tab = self.tabs[self.active_tab].id;
        if let Err(refused) = self.secureplan.command_guard.check(tab, command) {
            self.command_line.push_error(&refused.to_string());
            return Some(Task::none());
        }
        // A recent-file open is refused before its path is looked at, so a
        // network path is never touched (DSK-08).
        if command.starts_with("OPEN_RECENT:") && self.secureplan_refuses_standalone(&Message::FileOpen(crate::ui::messages::FileOpenMsg::OpenRecent(Default::default()))) {
            return Some(Task::none());
        }
        let argument = command.split_whitespace().nth(1);
        match command_verb(command).as_str() {
            // Registration as the .dwg/.dxf opener is not part of SecurePlan CAD (DSK-05).
            "FILEASSOC" => self.command_line.push_error("FILEASSOC is not available in SecurePlan CAD."),
            // Upstream's donation, report, web-version, changelog and help
            // pages: upstream appears only in About; no plugin manager
            // (DSK-08); no assistant service and no OLE document opened in
            // another program (DSK-02).
            verb @ ("DONATE" | "REPORT" | "WEBVERSION" | "CHANGELOG" | "HELP" | "PLUGINS" | "PLUGINMANAGER" | "APPLOAD"
            | "ASSISTANT" | "AI" | "OLEOPEN") => {
                self.command_line.push_error(&format!("{verb} is not available in SecurePlan CAD."));
            }
            // "Allowed websites" (BRG-02): the list, also as a dialog for the
            // home screen's button.
            "SECUREPLANTRUST" => {
                let settings = &self.secureplan.settings;
                let listing = BUILT_IN_ORIGINS
                    .iter()
                    .map(|origin| format!("{origin} (built in)"))
                    .chain(settings.trusted_origins.iter().cloned())
                    .collect::<Vec<_>>();
                let developer = if settings.developer_loopback_origins { "on" } else { "off" };
                let developer = format!("Developer loopback origins (http://localhost, http://127.0.0.1): {developer}");
                self.command_line.push_output(&format!("SecurePlan allowed websites: {}", listing.join(", ")));
                self.command_line.push_output(&developer);
                let mut lines = vec!["SecurePlan CAD connects only to these websites:".to_string()];
                lines.extend(listing.iter().map(|origin| format!("• {origin}")));
                lines.push(developer);
                let mut buttons = Vec::new();
                if !settings.trusted_origins.is_empty() {
                    buttons.push(("Remove a website".to_string(), Action::Command("SECUREPLANREVOKE")));
                }
                buttons.push(("Close".to_string(), Action::Dismiss));
                self.secureplan.dialog = Some(Dialog::choice("Allowed websites", lines, buttons));
            }
            "SECUREPLANREVOKE" => match argument {
                Some(origin) if is_built_in(origin) => {
                    self.command_line.push_error(&format!("{origin} is built in and cannot be removed."));
                }
                Some(origin) if self.secureplan.settings.revoke(origin) => {
                    self.secureplan_save_settings();
                    self.secureplan_sync_trust();
                    self.command_line.push_output(&format!("SecurePlan no longer allows {origin}."));
                }
                // From the ribbon: list the websites the user allowed and
                // start the command so the user types (or pastes) the one to
                // remove.
                None => {
                    let origins = &self.secureplan.settings.trusted_origins;
                    if origins.is_empty() {
                        let built_in = BUILT_IN_ORIGINS.join(" and ");
                        self.command_line.push_output(&format!("No websites were added. {built_in} are built in."));
                    } else {
                        self.command_line.push_output(&format!("Websites you allowed: {}", origins.join(", ")));
                        self.command_line.push_info("Type the website to remove and press Enter.");
                        self.command_line.input = "SECUREPLANREVOKE ".to_string();
                        return Some(self.focus_cmd_input());
                    }
                }
                _ => self.command_line.push_error("Usage: SECUREPLANREVOKE <allowed website origin>"),
            },
            "SECUREPLANDEVORIGINS" => match argument.map(str::to_ascii_uppercase).as_deref() {
                // From the ribbon: toggle.
                None => {
                    let on = !self.secureplan.settings.developer_loopback_origins;
                    return self.secureplan_dispatch(if on { "SECUREPLANDEVORIGINS ON" } else { "SECUREPLANDEVORIGINS OFF" });
                }
                Some(value @ ("ON" | "OFF")) => {
                    self.secureplan.settings.developer_loopback_origins = value == "ON";
                    self.secureplan_save_settings();
                    self.secureplan_sync_trust();
                    self.command_line.push_output(&format!(
                        "Developer loopback origins (http://localhost, http://127.0.0.1): {}",
                        value.to_ascii_lowercase()
                    ));
                }
                _ => self.command_line.push_error("Usage: SECUREPLANDEVORIGINS ON|OFF"),
            },
            // The SecurePlan tab's buttons as a keyboard menu with visible focus.
            "SECUREPLAN" => {
                // The home screen offers only what needs no survey drawing.
                // It lists the connected surveys first, as the home screen
                // does, so the keyboard reaches them too (DSK-06).
                let home = self.tabs[self.active_tab].is_start;
                let surveys = if home { self.secureplan_connected_surveys() } else { Vec::new() };
                let mut buttons: Vec<(String, Action)> = surveys
                    .into_iter()
                    .map(|(index, label, _)| (format!("Show {label}"), Action::ShowSurvey(self.tabs[index].id)))
                    .collect();
                buttons.extend(
                    super::ribbon::COMMANDS
                        .iter()
                        .filter(|(command, ..)| !(home && super::ribbon::needs_drawing(command)))
                        .map(|(command, label, _)| (label.to_string(), Action::Command(command))),
                );
                buttons.push(("Close".to_string(), Action::Dismiss));
                self.secureplan.dialog = Some(Dialog::choice("SecurePlan", vec!["Choose a SecurePlan action.".to_string()], buttons));
            }
            "SECUREPLANIMPORT" => return Some(self.secureplan_start_import(self.tabs[self.active_tab].id)),
            "SECUREPLANALIGN" => return Some(self.secureplan_open_align(false)),
            "SECUREPLANAPPLY" => return Some(self.secureplan_begin_apply()),
            "SECUREPLANCONVERT" => match argument.map(super::convert::Kind::parse) {
                None => return Some(self.secureplan_open_convert(None)),
                Some(Some(kind)) => return Some(self.secureplan_open_convert(Some(kind))),
                Some(None) => self.command_line.push_error("Usage: SECUREPLANCONVERT [WALLS|ROUTE]"),
            },
            // Updates (DSK-07): check now; automatic checks on or off.
            "SECUREPLANUPDATE" => return Some(self.secureplan_update_command()),
            "SECUREPLANAUTOUPDATE" => match argument.map(str::to_ascii_uppercase).as_deref() {
                None => {
                    let on = self.secureplan.settings.update_checks_off;
                    return self.secureplan_dispatch(if on { "SECUREPLANAUTOUPDATE ON" } else { "SECUREPLANAUTOUPDATE OFF" });
                }
                Some(value @ ("ON" | "OFF")) => {
                    self.secureplan.settings.update_checks_off = value == "OFF";
                    self.secureplan_save_settings();
                    self.command_line.push_output(&format!(
                        "Automatic update checks (at startup and daily): {}. SECUREPLANUPDATE checks now.",
                        value.to_ascii_lowercase()
                    ));
                }
                _ => self.command_line.push_error("Usage: SECUREPLANAUTOUPDATE ON|OFF"),
            },
            "SECUREPLANOVERLAY" => {
                self.secureplan.overlay_visible = !self.secureplan.overlay_visible;
                let state = if self.secureplan.overlay_visible { "shown" } else { "hidden" };
                self.command_line.push_output(&format!("{}: {state}.", super::overlay::LABEL));
            }
            _ => return None,
        }
        Some(Task::none())
    }

    pub(crate) fn secureplan_window_title(&self) -> String {
        let title = self.secureplan_window_title_without_update();
        format!("{title}{}", self.secureplan_update_title_suffix())
    }

    /// "SecurePlan CAD", and "<survey> — SecurePlan CAD" in a session (DSK-08).
    fn secureplan_window_title_without_update(&self) -> String {
        self.secureplan_window_title_for_bound().unwrap_or_else(|| super::APP_NAME.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::secureplan::bridge::tests::{connect_web, next_event, test_bridge, ORIGIN};
    use crate::app::secureplan::pairing::tests::launch;

    fn app_with_drawing() -> OpenCADStudio {
        let mut app = OpenCADStudio::new_for_test();
        app.automation_op(r#"{"op":"new"}"#);
        app.secureplan.settings = Settings::default();
        // Each test its own settings folder: they run in parallel.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        app.secureplan.settings_path = Some(
            std::env::temp_dir()
                .join(format!("secureplan_hooks_{}_{n}", std::process::id()))
                .join("secureplan.json"),
        );
        app
    }

    fn active_command(app: &OpenCADStudio) -> Option<&'static str> {
        app.tabs[app.active_tab].active_cmd.as_ref().map(|cmd| cmd.name())
    }

    fn launch_url(request: &LaunchRequest) -> String {
        use crate::app::secureplan::channel::b64url_encode;
        format!(
            "secureplan-cad://pair?v=1&origin={}&pairing={}&token={}&survey={}&intent=edit",
            url::form_urlencoded::byte_serialize(request.origin.as_bytes()).collect::<String>(),
            b64url_encode(request.pairing.expose()),
            b64url_encode(request.token.expose()),
            request.survey.expose(),
        )
    }

    #[test]
    fn command_guard_blocks_a_refused_command_for_a_bound_tab() {
        let mut app = app_with_drawing();
        let tab = app.tabs[app.active_tab].id;
        app.secureplan.command_guard.refuse("LINE");
        app.secureplan.command_guard.bind_tab(tab);
        let _ = app.dispatch_command("LINE");
        assert_eq!(active_command(&app), None, "refused command started");
        let _ = app.dispatch_command("_line");
        assert_eq!(active_command(&app), None, "prefixed refused command started");

        // Other commands, and the same command in an unbound tab, still run.
        let _ = app.dispatch_command("CIRCLE");
        let circle = active_command(&app).expect("CIRCLE runs in a bound tab");
        app.secureplan.command_guard.unbind_tab(tab);
        let _ = app.dispatch_command("LINE");
        let line = active_command(&app).expect("LINE runs in an unbound tab");
        assert_ne!(line, circle);
    }

    #[test]
    fn file_associations_can_never_be_registered_or_removed() {
        let mut app = app_with_drawing();
        assert!(!app.pending.pending_startup_modals.contains(&crate::app::ModalKind::AssocPrompt), "startup queued the association prompt");
        app.queue_startup_prompts();
        assert!(!app.pending.pending_startup_modals.contains(&crate::app::ModalKind::AssocPrompt));
        assert_ne!(app.active_modal, Some(crate::app::ModalKind::AssocPrompt));
        let before = app.prefs.file_assoc_enabled;
        for command in ["FILEASSOC", "FILEASSOC 1", "FILEASSOC 0", "_fileassoc 0"] {
            let _ = app.dispatch_command(command);
            assert_eq!(active_command(&app), None, "{command} started a prompt");
            assert_eq!(app.prefs.file_assoc_enabled, before, "{command} changed the setting");
        }
        // The platform calls themselves refuse, so no other path can register,
        // unregister or install thumbnails either.
        assert!(crate::io::file_association::register_as_handler().is_err());
        assert!(crate::io::file_association::unregister_handler().is_err());
        assert!(pollster::block_on(crate::io::file_association::set_default_app()).is_err());
    }

    #[test]
    fn the_first_start_after_an_update_reports_its_outcome() {
        use crate::app::secureplan::update_helper::Outcome;
        let mut app = app_with_drawing();
        app.secureplan.show_update_outcome(Outcome { version: "0.2.0".into(), installed: true, message: "SecurePlan CAD was updated to 0.2.0.".into() });
        assert!(app.secureplan.dialog.is_none(), "a successful update opens no dialog");
        let _ = app.update(Message::from(Msg::Tick));
        let history: Vec<String> = app.command_line.history.iter().map(|entry| entry.text.clone()).collect();
        assert!(history.iter().any(|line| line.contains("updated to 0.2.0")), "{history:?}");
        app.secureplan.show_update_outcome(Outcome { version: "0.2.0".into(), installed: false, message: "Windows Installer stopped with error 1603; SecurePlan CAD is unchanged.".into() });
        let Some(Dialog::Choice { title, lines, .. }) = &app.secureplan.dialog else { panic!("no dialog for a failed update") };
        assert_eq!(title, "Update not installed");
        assert!(lines.iter().any(|line| line.contains("1603")), "{lines:?}");
    }

    #[test]
    fn title_names_the_secureplan_product() {
        // Outside a session the title is the product alone: no drawing name,
        // no dirty marker, no version (DSK-08).
        let mut app = app_with_drawing();
        app.tabs[app.active_tab].dirty = true;
        assert_eq!(app.secureplan_window_title(), "SecurePlan CAD");
    }

    #[test]
    fn keyboard_trust_prompt_pairs_a_new_origin() {
        let mut app = app_with_drawing();
        let bridge = Arc::new(test_bridge(bridge::PING_INTERVAL));
        let events = bridge.take_events().unwrap();
        app.secureplan.bridge = Some(Arc::clone(&bridge));
        let request = launch(ORIGIN, 60);
        let _ = app.update(Message::from(Msg::Launch(launch_url(&request).into())));
        assert!(app.secureplan_dialog_open(), "an untrusted origin prompts");
        // Keys meant for the drawing are swallowed while the prompt is open.
        let _ = app.update(Message::CommandInput("LINE".into()));
        assert!(app.command_line.input.is_empty());
        let _ = app.update(Message::from(Msg::DialogKey(DialogKey::Next)));
        let _ = app.update(Message::from(Msg::DialogKey(DialogKey::Activate)));
        assert!(!app.secureplan_dialog_open());
        assert!(app.secureplan.settings.is_trusted(ORIGIN));
        let saved = Settings::load_from(app.secureplan.settings_path.as_ref().unwrap());
        assert!(saved.is_trusted(ORIGIN), "trust persisted");
        let _web = connect_web(bridge.port(), &request).expect("the accepted launch pairs");
        assert!(matches!(next_event(&events), BridgeEvent::Opened { .. }));
        std::fs::remove_dir_all(app.secureplan.settings_path.clone().unwrap().parent().unwrap()).ok();
    }

    #[test]
    fn escape_declines_and_nothing_pairs() {
        let mut app = app_with_drawing();
        let bridge = Arc::new(test_bridge(bridge::PING_INTERVAL));
        app.secureplan.bridge = Some(Arc::clone(&bridge));
        let request = launch(ORIGIN, 61);
        let _ = app.update(Message::from(Msg::Launch(launch_url(&request).into())));
        let _ = app.update(Message::from(Msg::DialogKey(DialogKey::Activate)));
        assert!(!app.secureplan_dialog_open(), "Enter on the default button declines");
        assert!(!app.secureplan.settings.is_trusted(ORIGIN));
        assert!(connect_web(bridge.port(), &request).is_err());
    }

    #[test]
    fn revoking_by_command_invalidates_a_pending_pairing() {
        let mut app = app_with_drawing();
        let bridge = Arc::new(test_bridge(bridge::PING_INTERVAL));
        app.secureplan.bridge = Some(Arc::clone(&bridge));
        app.secureplan.settings.trust(ORIGIN);
        let request = launch(ORIGIN, 62);
        let _ = app.update(Message::from(Msg::Launch(launch_url(&request).into())));
        assert!(!app.secureplan_dialog_open(), "a trusted origin pairs silently");
        let _ = app.dispatch_command(&format!("SECUREPLANREVOKE {ORIGIN}"));
        assert!(connect_web(bridge.port(), &request).is_err(), "the pending pairing survived the revoke");
        std::fs::remove_dir_all(app.secureplan.settings_path.clone().unwrap().parent().unwrap()).ok();
    }

    #[test]
    fn trust_commands_revoke_and_toggle_the_developer_setting() {
        let mut app = app_with_drawing();
        app.secureplan.settings.trust(ORIGIN);
        let _ = app.dispatch_command("SECUREPLANDEVORIGINS on");
        assert!(app.secureplan.settings.developer_loopback_origins);
        let _ = app.dispatch_command(&format!("SECUREPLANREVOKE {ORIGIN}"));
        assert!(!app.secureplan.settings.is_trusted(ORIGIN));
        let saved = Settings::load_from(app.secureplan.settings_path.as_ref().unwrap());
        assert!(saved.developer_loopback_origins && !saved.is_trusted(ORIGIN));
        std::fs::remove_dir_all(app.secureplan.settings_path.clone().unwrap().parent().unwrap()).ok();
    }
    #[test]
    fn a_link_start_decides_before_any_window() {
        let mut settings = Settings::default();
        let url = |origin: &str| launch_url(&launch(origin, 90));
        assert_eq!(cold_start(&[url(ORIGIN)], &settings), ColdStart::Windowless);
        // A website that may never pair, or no valid link at all: nothing opens.
        assert_eq!(cold_start(&[url("http://secureplan.example")], &settings), ColdStart::Exit);
        assert_eq!(cold_start(&[url("http://localhost:5173")], &settings), ColdStart::Exit);
        assert_eq!(cold_start(&["secureplan-cad://pair?v=1".to_string()], &settings), ColdStart::Exit);
        assert_eq!(cold_start(&[], &settings), ColdStart::Exit);
        settings.developer_loopback_origins = true;
        assert_eq!(cold_start(&[url("http://localhost:5173")], &settings), ColdStart::Windowless);
    }

    fn link_started_app(pairing: u8) -> (OpenCADStudio, Arc<Bridge>, mpsc::Receiver<BridgeEvent>, LaunchRequest) {
        let mut app = app_with_drawing();
        app.secureplan.cold_start = true;
        let bridge = Arc::new(test_bridge(bridge::PING_INTERVAL));
        let events = bridge.take_events().unwrap();
        app.secureplan.bridge = Some(Arc::clone(&bridge));
        (app, bridge, events, launch(ORIGIN, pairing))
    }

    /// One window: another launch without a URL brings the editor forward;
    /// a link start still waiting for its session opens the editor as a
    /// first launch would.
    #[test]
    fn another_launch_brings_the_window_forward() {
        let mut app = app_with_drawing();
        let main = iced::window::Id::unique();
        app.windows.main_window = Some(main);
        let task = app.update(Message::from(Msg::Focus));
        assert_eq!(window_actions(task), raised(main), "the window was not restored and focused");
        assert_eq!(app.windows.main_window, Some(main), "a second window opened");
        let (mut app, ..) = link_started_app(92);
        assert_eq!(app.windows.main_window, None);
        let _ = app.update(Message::from(Msg::Focus));
        assert!(app.windows.main_window.is_some(), "the editor did not open");
    }

    /// The window actions a task runs, in order.
    fn window_actions(task: Task<Message>) -> Vec<String> {
        use iced::futures::StreamExt;
        use iced_runtime::window::Action as Window;
        let Some(stream) = iced_runtime::task::into_stream(task) else { return Vec::new() };
        pollster::block_on(stream.collect::<Vec<_>>())
            .into_iter()
            .filter_map(|action| match action {
                iced_runtime::Action::Window(Window::Minimize(id, minimized)) => Some(format!("minimize {id:?} {minimized}")),
                iced_runtime::Action::Window(Window::GainFocus(id)) => Some(format!("focus {id:?}")),
                iced_runtime::Action::Window(_) => Some("another window action".to_string()),
                _ => None,
            })
            .collect()
    }

    /// Whether `task` ends the application.
    fn exits(task: Task<Message>) -> bool {
        use iced::futures::StreamExt;
        let Some(stream) = iced_runtime::task::into_stream(task) else { return false };
        pollster::block_on(stream.collect::<Vec<_>>()).iter().any(|action| matches!(action, iced_runtime::Action::Exit))
    }

    fn raised(id: iced::window::Id) -> Vec<String> {
        vec![format!("minimize {id:?} false"), format!("focus {id:?}")]
    }

    /// DSK-04: a request handed over by another launch counts as delivered
    /// only once the application has taken it. One the hand-off gave up on
    /// (too late) is not acted on.
    #[test]
    fn a_handed_over_request_is_answered_only_once_the_application_takes_it() {
        let (mut app, _bridge, _events, _request) = link_started_app(121);
        app.secureplan.cold_start = false;
        let main = iced::window::Id::unique();
        app.windows.main_window = Some(main);
        let (sender, receiver) = mpsc::channel();
        let taken = app.update(Message::from(Msg::HandedOff(None, Receipt::new(sender))));
        assert!(receiver.try_recv().is_ok(), "the hand-off was not answered");
        assert_eq!(window_actions(taken), raised(main));
        let (sender, receiver) = mpsc::channel();
        let receipt = Receipt::new(sender);
        assert!(!receipt.withdraw(), "withdrawn before it was taken");
        let late = app.update(Message::from(Msg::HandedOff(None, receipt)));
        assert!(window_actions(late).is_empty(), "a withdrawn request was acted on");
        assert!(receiver.try_recv().is_err());
    }

    /// DSK-04: a link handed to a running editor brings it forward once its
    /// session opens; while the pairing is pending, or only prompted for,
    /// the window stays as it is (BRG-02).
    #[test]
    fn a_session_opened_brings_the_running_editor_forward_and_a_pending_pairing_does_not() {
        for trusted in [true, false] {
            let (mut app, bridge, events, request) = link_started_app(if trusted { 97 } else { 98 });
            app.secureplan.cold_start = false;
            let main = iced::window::Id::unique();
            app.windows.main_window = Some(main);
            if trusted {
                app.secureplan.settings.trust(ORIGIN);
            }
            let pending = app.update(Message::from(Msg::Launch(launch_url(&request).into())));
            assert!(window_actions(pending).is_empty(), "trusted {trusted}: a pending pairing moved the window");
            if !trusted {
                let answered = app.update(Message::from(Msg::TrustAnswer(true)));
                assert!(window_actions(answered).is_empty(), "the answer alone moved the window");
            }
            let _web = connect_web(bridge.port(), &request).expect("the link pairs");
            let opened = next_event(&events);
            assert!(matches!(opened, BridgeEvent::Opened { .. }));
            let task = app.update(Message::from(Msg::Bridge(opened)));
            assert_eq!(window_actions(task), raised(main), "trusted {trusted}");
            assert_eq!(app.windows.main_window, Some(main), "a second window opened");
            std::fs::remove_dir_all(app.secureplan.settings_path.clone().unwrap().parent().unwrap()).ok();
        }
    }

    /// F2d/BRG-02: the macOS launcher starts the editor with only a flag
    /// while the link follows over the hand-off; it boots windowless, like a
    /// link start, whatever the link's website turns out to be.
    #[test]
    fn the_launchers_awaiting_start_stays_windowless_for_every_origin() {
        use clap::Parser;
        let cli = crate::cli::Cli::try_parse_from(["SecurePlanCAD", super::super::handoff::AWAITING_LAUNCH_ARG]).unwrap();
        assert!(cli.secureplan_awaiting_launch && cli.files.is_empty(), "the flag carries nothing else");
        for (n, case) in ["trusted", "declined", "ineligible"].into_iter().enumerate() {
            let (app, bridge, events, request) = link_started_app(100 + n as u8);
            // As `main` boots it after `begin_awaiting_launch`.
            let (mut app, _boot) = OpenCADStudio::boot_from(app);
            assert_eq!(app.windows.main_window, None, "{case}: the editor opened before any link");
            let request = if case == "ineligible" { launch("http://secureplan.example", 110) } else { request };
            if case == "trusted" {
                app.secureplan.settings.trust(ORIGIN);
            }
            let launched = app.update(Message::from(Msg::Launch(launch_url(&request).into())));
            assert_eq!(app.windows.main_window, None, "{case}: the editor opened before the session");
            // A link no website may use: the process leaves at once (BRG-02).
            // (The other cases also wait on the expiry timer: not collected.)
            if case == "ineligible" {
                assert!(exits(launched), "an ineligible link left the process waiting");
            }
            match case {
                "trusted" => {
                    let _web = connect_web(bridge.port(), &request).expect("a trusted link pairs silently");
                    let opened = next_event(&events);
                    let _ = app.update(Message::from(Msg::Bridge(opened)));
                    assert!(app.windows.main_window.is_some(), "the editor opens with the session");
                }
                "declined" => {
                    assert!(app.secureplan.prompt_window.is_some(), "only the trust prompt shows");
                    let _ = app.update(Message::from(Msg::TrustAnswer(false)));
                    assert_eq!((app.secureplan.prompt_window, app.windows.main_window), (None, None));
                }
                _ => {
                    assert_eq!(app.secureplan.prompt_window, None, "an ineligible website was prompted for");
                    assert_eq!(app.windows.main_window, None);
                }
            }
            std::fs::remove_dir_all(app.secureplan.settings_path.clone().unwrap().parent().unwrap()).ok();
        }
    }

    #[test]
    fn a_trusted_link_start_shows_the_editor_only_when_the_session_opens() {
        let (mut app, bridge, events, request) = link_started_app(91);
        app.secureplan.settings.trust(ORIGIN);
        let _ = app.update(Message::from(Msg::Launch(launch_url(&request).into())));
        assert_eq!(app.windows.main_window, None, "the editor opened before the session");
        assert_eq!(app.secureplan.prompt_window, None, "a trusted website was prompted for");
        let _web = connect_web(bridge.port(), &request).expect("the link pairs silently");
        let opened = next_event(&events);
        assert!(matches!(opened, BridgeEvent::Opened { .. }));
        let _ = app.update(Message::from(Msg::Bridge(opened)));
        assert!(app.windows.main_window.is_some(), "the editor opens with the session");
    }

    /// F13: https://secureplan.vizmo.dev and https://secureplan.vizmo.app
    /// pair with no prompt, even from a link start, and cannot be removed;
    /// an https look-alike still prompts and an http one never pairs (BRG-02).
    #[test]
    fn the_built_in_websites_pair_without_a_prompt_and_cannot_be_removed() {
        for (origin, pairing) in BUILT_IN_ORIGINS.into_iter().zip([94, 97]) {
            let (mut app, bridge, events, _) = link_started_app(pairing);
            let request = launch(origin, pairing);
            assert_eq!(cold_start(&[launch_url(&request)], &app.secureplan.settings), ColdStart::Windowless);
            let _ = app.update(Message::from(Msg::Launch(launch_url(&request).into())));
            assert_eq!(app.secureplan.prompt_window, None, "{origin} was prompted for");
            assert!(!app.secureplan_dialog_open());
            let _web = connect_web(bridge.port(), &request).expect("the built-in website pairs");
            assert!(matches!(next_event(&events), BridgeEvent::Opened { .. }));

            let _ = app.dispatch_command(&format!("SECUREPLANREVOKE {origin}"));
            assert!(app.command_line.last_error.as_deref().is_some_and(|e| e.contains("built in")));
            assert!(app.secureplan.settings.is_trusted(origin));
            let _ = app.dispatch_command("SECUREPLANTRUST");
            let Some(Dialog::Choice { title, lines, form }) = &app.secureplan.dialog else { panic!("no Allowed websites") };
            assert_eq!(title, "Allowed websites");
            for built_in in BUILT_IN_ORIGINS {
                assert!(lines.iter().any(|l| l.contains(built_in) && l.contains("built in")), "{lines:?}");
            }
            assert!(form.buttons.iter().all(|(label, _)| label != "Remove a website"), "nothing the user added to remove");
            app.secureplan.dialog = None;
        }

        for (look_alike, plain, pairing) in [
            ("https://secureplan.vizmo.dev:8443", "http://secureplan.vizmo.dev", 95),
            ("https://secureplan.vizmo.app:8443", "http://secureplan.vizmo.app", 98),
        ] {
            let (mut app, _bridge, _events, _) = link_started_app(pairing);
            let look_alike = launch(look_alike, pairing);
            let _ = app.update(Message::from(Msg::Launch(launch_url(&look_alike).into())));
            assert!(app.secureplan.prompt_window.is_some(), "an https look-alike was not prompted for");
            let plain = launch_url(&launch(plain, 96));
            assert_eq!(cold_start(&[plain], &app.secureplan.settings), ColdStart::Exit, "an http look-alike may pair");
        }
    }

    #[test]
    fn a_new_website_link_start_shows_only_the_trust_prompt() {
        // Declined, by button or by closing the prompt's window: nothing else appears.
        for decline in [Message::from(Msg::TrustAnswer(false)), Message::Window(crate::ui::messages::WindowMsg::CloseRequested(iced::window::Id::unique()))] {
            let (mut app, bridge, _events, request) = link_started_app(92);
            let _ = app.update(Message::from(Msg::Launch(launch_url(&request).into())));
            let prompt = app.secureplan.prompt_window.expect("the prompt has its own window");
            assert_eq!(app.windows.main_window, None, "the editor opened behind the prompt");
            assert!(app.secureplan_window_view(prompt).is_some());
            let decline = match decline {
                Message::Window(crate::ui::messages::WindowMsg::CloseRequested(_)) => Message::Window(crate::ui::messages::WindowMsg::CloseRequested(prompt)),
                other => other,
            };
            let _ = app.update(decline);
            assert_eq!(app.secureplan.prompt_window, None);
            assert_eq!(app.windows.main_window, None);
            assert!(!app.secureplan.settings.is_trusted(ORIGIN));
            assert!(connect_web(bridge.port(), &request).is_err());
        }
        // Accepted: the prompt goes, and the editor waits for the session.
        let (mut app, bridge, events, request) = link_started_app(93);
        let _ = app.update(Message::from(Msg::Launch(launch_url(&request).into())));
        let _ = app.update(Message::from(Msg::TrustAnswer(true)));
        assert_eq!(app.secureplan.prompt_window, None);
        assert_eq!(app.windows.main_window, None);
        let _web = connect_web(bridge.port(), &request).expect("the accepted link pairs");
        let opened = next_event(&events);
        let _ = app.update(Message::from(Msg::Bridge(opened)));
        assert!(app.windows.main_window.is_some());
        std::fs::remove_dir_all(app.secureplan.settings_path.clone().unwrap().parent().unwrap()).ok();
    }
}
