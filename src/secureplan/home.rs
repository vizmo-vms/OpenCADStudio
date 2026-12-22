//! The SecurePlan home screen, no standalone use, and Vizmo branding (DSK-08).
//!
//! Without a session the window shows only the home screen, in place of
//! upstream's Start page: the Vizmo logo, the name and version, how to start,
//! the connected surveys, **Check for updates** and **Allowed websites**. It
//! has no ribbon. Nothing opens, creates or saves a drawing outside a session:
//! a file is opened only by **Open drawing** in a session (PUB-01), which an
//! empty survey offers over its empty document. Keyboard: the `SECUREPLAN`
//! menu offers the home screen's actions with visible focus (DSK-06).

use iced::widget::{button, column, container, image, row, text};
use iced::{Alignment, Background, Border, Color, Element, Fill, Font, Theme};

use super::ui::{Action, ACCENT};
use super::{Msg, APP_NAME, VERSION};
use crate::app::{Message, OpenCADStudio};

/// The Vizmo logo mark (224 × 224, from the SecurePlan web app).
pub const LOGO_PNG: &[u8] = include_bytes!("../../assets/secureplan/vizmo-logo-mark.png");
/// The home screen's one line on how to start.
pub const START_HINT: &str = "In SecurePlan, open a survey's CAD tab and choose Edit in desktop.";
pub const KEYBOARD_HINT: &str = "Keyboard: type SECUREPLAN and press Enter to choose these actions.";
/// Where the source of every build is published (GPL-3.0).
pub const SOURCE_URL: &str = "https://github.com/vizmo-vms/OpenCADStudio";

/// The window icon: the logo mark as `size` × `size` RGBA pixels.
pub fn window_icon_rgba(size: u32) -> Option<Vec<u8>> {
    let logo = ::image::load_from_memory_with_format(LOGO_PNG, ::image::ImageFormat::Png).ok()?;
    Some(logo.resize_exact(size, size, ::image::imageops::FilterType::Lanczos3).into_rgba8().into_raw())
}

pub fn window_icon() -> Option<iced::window::Icon> {
    iced::window::icon::from_rgba(window_icon_rgba(64)?, 64, 64).ok()
}

/// SecurePlan CAD's lines in About, the only place that names upstream.
pub fn about_lines() -> [String; 2] {
    [
        format!("{APP_NAME} {VERSION} by Vizmo is built on Open CAD Studio, shown here."),
        format!("Licence: GNU General Public License version 3. Source code: {SOURCE_URL}"),
    ]
}

/// Gives About SecurePlan CAD's version and lines (`ui::window::about`).
pub fn register_about() {
    let _ = crate::ui::window::about::SECUREPLAN_ABOUT.set(crate::ui::window::about::SecurePlanAbout {
        version: VERSION.to_string(),
        lines: about_lines(),
    });
}

fn card_style(theme: &Theme) -> container::Style {
    let palette = theme.palette();
    container::Style {
        background: Some(Background::Color(palette.background.weakest.color)),
        border: Border { color: ACCENT, width: 1.0, radius: 8.0.into() },
        ..Default::default()
    }
}

/// A home-screen button: text label, teal outline.
fn home_button(label: String, message: Message) -> Element<'static, Message> {
    button(text(label).size(14))
        .padding([8, 16])
        .on_press(message)
        .style(|theme: &Theme, status| {
            let palette = theme.palette();
            let pair = match status {
                button::Status::Hovered | button::Status::Pressed => palette.background.weak,
                _ => palette.background.weakest,
            };
            button::Style {
                background: Some(Background::Color(pair.color)),
                text_color: pair.text,
                border: Border { color: ACCENT, width: 2.0, radius: 4.0.into() },
                ..Default::default()
            }
        })
        .into()
}

/// The prominent action: white bold text on teal (large text, so its
/// contrast suffices).
fn primary_button(label: &'static str, message: Message) -> Element<'static, Message> {
    let bold = Font { weight: iced::font::Weight::Bold, ..Font::DEFAULT };
    button(text(label).size(19).font(bold))
        .padding([10, 24])
        .on_press(message)
        .style(|_theme: &Theme, status| {
            let background = match status {
                button::Status::Hovered | button::Status::Pressed => Color::from_rgb8(0x00, 0x7A, 0x85),
                _ => ACCENT,
            };
            button::Style {
                background: Some(Background::Color(background)),
                text_color: Color::WHITE,
                border: Border { color: background, width: 2.0, radius: 6.0.into() },
                ..Default::default()
            }
        })
        .into()
}

fn command(command: &'static str) -> Message {
    Message::from(Msg::Action(Action::Command(command)))
}

impl OpenCADStudio {
    /// Hook for `update`: with no standalone use, nothing creates or opens a
    /// drawing (new drawing, open file, recent documents, drag and drop, file
    /// arguments) and nothing saves one to a file (DSK-08).
    pub(crate) fn secureplan_refuses_standalone(&mut self, message: &Message) -> bool {
        if !self.secureplan.no_standalone {
            return false;
        }
        let opens = matches!(
            message,
            Message::Tab(crate::ui::messages::TabMsg::New)
                | Message::FileOpen(crate::ui::messages::FileOpenMsg::OpenFile)
                | Message::FileOpen(crate::ui::messages::FileOpenMsg::OpenPathPicked(Some(_)))
                | Message::DocumentFile(crate::ui::messages::DocumentFileMsg::FileDropped(_))
                | Message::FileOpen(crate::ui::messages::FileOpenMsg::OpenRecent(_))
                | Message::FileOpen(crate::ui::messages::FileOpenMsg::OpenExternal(_))
        );
        // A bound document's own refusal explains Apply instead.
        let saves = matches!(message, Message::DocTab(crate::ui::messages::DocTabMsg::SaveAll))
            || (matches!(message, Message::Save(crate::ui::messages::SaveMsg::File) | Message::Save(crate::ui::messages::SaveMsg::As)) && !self.secureplan_is_bound(self.active_tab));
        if opens {
            self.command_line.push_error(
                "SecurePlan CAD opens drawings only for SecurePlan: in a survey's CAD tab, choose Edit in desktop, then Open drawing.",
            );
        } else if saves {
            self.command_line.push_error("SecurePlan CAD does not save drawings to files. Use Apply to send a drawing to SecurePlan.");
        }
        opens || saves
    }

    /// Connected surveys, for the home screen: (tab index, survey, website).
    pub(crate) fn secureplan_connected_surveys(&self) -> Vec<(usize, String, String)> {
        self.secureplan
            .sessions
            .bound
            .iter()
            .filter(|bound| bound.connected())
            .filter_map(|bound| Some((self.secureplan_tab_index(bound.tab_id)?, bound.label.expose().clone(), bound.origin.clone())))
            .collect()
    }

    /// The home screen, shown in place of upstream's Start page.
    pub(crate) fn secureplan_home_view(&self) -> Element<'_, Message> {
        let logo = image(image::Handle::from_bytes(LOGO_PNG)).width(112).height(112);
        let mut content = column![
            logo,
            text(APP_NAME).size(32).color(ACCENT),
            text(format!("Version {VERSION}")).size(13),
            text(START_HINT).size(15),
        ]
        .spacing(10)
        .align_x(Alignment::Center);
        let surveys = self.secureplan_connected_surveys();
        if !surveys.is_empty() {
            let mut list = column![text("Connected surveys").size(15)].spacing(8);
            for (index, label, origin) in surveys {
                list = list.push(
                    row![home_button(label, Message::Tab(crate::ui::messages::TabMsg::Switch(index))), text(origin).size(12)]
                        .spacing(10)
                        .align_y(Alignment::Center),
                );
            }
            content = content.push(container(list).padding(14).style(card_style));
        }
        content = content
            .push(
                row![
                    home_button("Check for updates".into(), command("SECUREPLANUPDATE")),
                    home_button("Allowed websites".into(), command("SECUREPLANTRUST")),
                ]
                .spacing(12),
            )
            .push(text(KEYBOARD_HINT).size(12));
        container(content).padding(24).center(Fill).into()
    }

    /// The bound tab showing an empty survey that can open a drawing: edit
    /// mode, connected, no plan, nothing imported and nothing drawn yet.
    pub(crate) fn secureplan_empty_session(&self) -> Option<u64> {
        let tab = self.tabs.get(self.active_tab)?;
        let bound = self.secureplan.sessions.by_tab(tab.id)?;
        let no_drawing = !bound.has_plan
            && bound.loaded.is_none()
            && bound.pending_original.is_none()
            && bound.recovered_base.is_none()
            && bound.staged.is_none();
        let untouched = !tab.dirty && tab.scene.session.document.entities().next().is_none();
        (no_drawing && untouched && self.secureplan_can_edit_tab(tab.id).is_ok()).then_some(tab.id)
    }

    /// **Open drawing**, offered prominently over an empty survey's document.
    pub(crate) fn secureplan_empty_session_card(&self) -> Option<Element<'_, Message>> {
        if self.active_modal.is_some() {
            return None;
        }
        self.secureplan_empty_session()?;
        let card = container(
            column![
                text("This survey has no drawing yet").size(18),
                text("Open a DWG or DXF drawing from this computer. SecurePlan receives it when you Apply.").size(13),
                primary_button("Open drawing", command("SECUREPLANIMPORT")),
                text("Keyboard: type SECUREPLANIMPORT and press Enter.").size(12),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .padding(24)
        .width(480)
        .style(card_style);
        Some(container(iced::widget::opaque(card)).center(Fill).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::secureplan::session::tests::Harness;
    use crate::app::secureplan::session::Format;
    use crate::app::secureplan::{overlay, testutil};
    use serde_json::Value;

    fn clicked(element: Element<'_, Message>, label: &str) -> Vec<Message> {
        let mut ui = iced_test::simulator(element);
        ui.click(label).unwrap_or_else(|_| panic!("no {label} to click"));
        ui.into_messages().collect()
    }

    /// A task that does nothing at all (no message, no effect).
    /// Whether `task` does no work. `update` batches the handler's task with
    /// others, so a refusal has a stream, but one of no work units that
    /// yields nothing. (A task with work, such as a file dialog, is never run.)
    fn inert(task: iced::Task<Message>) -> bool {
        use iced::futures::StreamExt;
        task.units() == 0
            && iced_runtime::task::into_stream(task).is_none_or(|stream| pollster::block_on(stream.collect::<Vec<_>>()).is_empty())
    }

    fn shows(element: Element<'_, Message>, wanted: &str) -> bool {
        iced_test::simulator(element).find(wanted).is_ok()
    }

    /// A synthetic drawing on disk, which every open path would load.
    fn synthetic_file(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("secureplan_home_{tag}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("synthetic.dxf");
        std::fs::write(&file, testutil::synthetic_dxf()).unwrap();
        file
    }

    fn opens(file: &std::path::Path) -> Vec<Message> {
        let size = std::fs::metadata(file).unwrap().len();
        vec![
            Message::Tab(crate::ui::messages::TabMsg::New),
            Message::FileOpen(crate::ui::messages::FileOpenMsg::OpenPathPicked(Some((file.to_path_buf(), size)))),
            Message::DocumentFile(crate::ui::messages::DocumentFileMsg::FileDropped(file.to_path_buf())),
            Message::FileOpen(crate::ui::messages::FileOpenMsg::OpenRecent(file.to_path_buf())),
            Message::FileOpen(crate::ui::messages::FileOpenMsg::OpenExternal(file.to_path_buf())),
        ]
    }

    fn nothing_opened(app: &OpenCADStudio) -> bool {
        app.tabs.len() == 1 && app.tabs[0].is_start && app.file_jobs.opening.is_none() && app.pending.pending_opens.is_empty()
    }

    #[test]
    fn no_drawing_is_created_opened_or_saved_without_a_session() {
        let file = synthetic_file("standalone");
        // Without the refusal, each of these opens or creates a drawing.
        for message in opens(&file) {
            let mut app = OpenCADStudio::new_for_test();
            let _ = app.update(message.clone());
            assert!(!nothing_opened(&app), "the fixture does not open with {message:?}");
        }
        assert!(!inert(OpenCADStudio::new_for_test().update(Message::FileOpen(crate::ui::messages::FileOpenMsg::OpenFile))), "Open shows no file dialog");

        let mut app = OpenCADStudio::new_for_test();
        app.secureplan.no_standalone = true;
        for message in opens(&file) {
            let _ = app.update(message.clone());
            assert!(nothing_opened(&app), "{message:?} opened a drawing");
            assert!(app.command_line.last_error.as_deref().is_some_and(|e| e.contains("Edit in desktop")), "{message:?}");
        }
        assert!(inert(app.update(Message::FileOpen(crate::ui::messages::FileOpenMsg::OpenFile))), "the file dialog opened");
        for message in [Message::Save(crate::ui::messages::SaveMsg::File), Message::Save(crate::ui::messages::SaveMsg::As), Message::DocTab(crate::ui::messages::DocTabMsg::SaveAll)] {
            app.command_line.last_error = None;
            let task = app.update(message.clone());
            assert!(inert(task), "{message:?} started a save");
            assert!(app.command_line.last_error.as_deref().is_some_and(|e| e.contains("does not save")), "{message:?}");
        }
        assert!(app.recent.recent_files.iter().all(|recent| recent != &file), "a recent-file entry was added");
        std::fs::remove_dir_all(file.parent().unwrap()).ok();
    }

    #[test]
    fn the_window_shows_the_home_screen_instead_of_the_start_page() {
        let app = OpenCADStudio::new_for_test();
        assert!(app.tabs[app.active_tab].is_start);
        assert!(shows(app.view_main(), START_HINT), "no home screen");
        for start_page in [crate::tr!("start", "new-drawing"), crate::tr!("start", "open-file")] {
            assert!(!shows(app.view_main(), &start_page), "the Start page shows {start_page}");
        }
        // Neither the new-tab button nor the status bar (with its
        // new-layout "+") shows on the home screen.
        assert!(!shows(app.view_main(), "+"), "the new-tab button or the status bar shows");
        let home = || app.secureplan_home_view();
        for wanted in [APP_NAME, &format!("Version {VERSION}"), KEYBOARD_HINT] {
            assert!(shows(home(), wanted), "{wanted}");
        }
        let run = |label: &str| clicked(home(), label);
        assert!(run("Check for updates").iter().any(|m| matches!(m, Message::SecurePlan(sp) if matches!(sp.downcast::<Msg>(), Some(Msg::Action(Action::Command("SECUREPLANUPDATE")))))));
        assert!(run("Allowed websites").iter().any(|m| matches!(m, Message::SecurePlan(sp) if matches!(sp.downcast::<Msg>(), Some(Msg::Action(Action::Command("SECUREPLANTRUST")))))));
        assert_eq!(app.secureplan_window_title(), APP_NAME);
        // The keyboard menu on the home screen: no drawing commands.
        let mut app = OpenCADStudio::new_for_test();
        let _ = app.dispatch_command("SECUREPLAN");
        let Some(super::super::ui::Dialog::Choice { form, .. }) = &app.secureplan.dialog else { panic!("no menu") };
        let labels: Vec<&str> = form.buttons.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(labels, ["Allowed websites", "Remove website", "Developer origins", "Check for updates", "Automatic update checks", "Close"]);
    }

    #[test]
    fn the_home_screen_lists_connected_surveys_and_returns_when_the_last_closes() {
        let mut h = Harness::new("home_returns");
        // The harness turned the Start tab into a scratch drawing; a real
        // window keeps it as the home tab.
        h.app.tabs[0] = crate::app::tab_document::DocumentTab::new_start();
        h.app.active_tab = 0;
        h.app.secureplan.no_standalone = true;
        h.open_dxf();
        let index = h.app.active_tab;
        assert_eq!(h.app.tabs.len(), 2);
        assert_eq!(h.app.secureplan_window_title(), "Synthetic survey — SecurePlan CAD");
        assert_eq!(h.app.secureplan_connected_surveys(), vec![(index, "Synthetic survey".to_string(), h.bound().origin.clone())]);
        assert!(shows(h.app.view_main(), "+"), "a survey has no status bar");
        let messages = clicked(h.app.secureplan_home_view(), "Synthetic survey");
        assert!(messages.iter().any(|m| matches!(m, Message::Tab(crate::ui::messages::TabMsg::Switch(i)) if *i == index)), "the survey cannot be shown");
        // By keyboard: the SECUREPLAN menu on the home screen lists it first.
        let _ = h.app.update(Message::Tab(crate::ui::messages::TabMsg::Switch(0)));
        let _ = h.app.dispatch_command("SECUREPLAN");
        let Some(super::super::ui::Dialog::Choice { form, .. }) = &h.app.secureplan.dialog else { panic!("no menu") };
        assert_eq!((form.buttons[0].0.as_str(), form.focus), ("Show Synthetic survey", 0));
        h.key(crate::app::secureplan::ui::trust_dialog::DialogKey::Activate);
        assert_eq!(h.app.active_tab, index, "the keyboard cannot show the survey");

        let _ = h.app.update(Message::Tab(crate::ui::messages::TabMsg::Close(h.app.tabs[index].id)));
        assert_eq!(h.app.tabs.len(), 1);
        assert!(h.app.tabs[h.app.active_tab].is_start, "the home screen did not return");
        assert_eq!(h.app.secureplan_window_title(), APP_NAME);
        assert!(h.app.secureplan_connected_surveys().is_empty());
        assert!(shows(h.app.view_main(), START_HINT));
    }

    #[test]
    fn an_empty_survey_offers_open_drawing_and_others_do_not() {
        let mut h = Harness::new("empty_card");
        h.open(None, overlay::tests::overlay_bytes(&[]), "edit", Value::Null, "none", "edit");
        let tab_id = h.tab_id();
        assert_eq!(h.app.secureplan_empty_session(), Some(tab_id));
        let card = h.app.secureplan_empty_session_card().expect("no Open drawing card");
        let messages = clicked(card, "Open drawing");
        assert!(messages.iter().any(|m| matches!(m, Message::SecurePlan(sp) if matches!(sp.downcast::<Msg>(), Some(Msg::Action(Action::Command("SECUREPLANIMPORT")))))));
        // Not while a dialog shows, in view mode, or once there is a drawing.
        h.app.secureplan.dialog = Some(super::super::ui::Dialog::notice("x", Vec::new()));
        assert!(!shows(h.app.view_main(), "This survey has no drawing yet"));
        h.app.secureplan.dialog = None;
        h.app.secureplan.sessions.by_tab_mut(tab_id).unwrap().mode = super::super::session::Mode::View;
        assert_eq!(h.app.secureplan_empty_session(), None, "view mode offered Open drawing");
        h.app.secureplan.sessions.by_tab_mut(tab_id).unwrap().mode = super::super::session::Mode::Edit;
        h.edit((0.0, 0.0), (1.0, 0.0));
        assert_eq!(h.app.secureplan_empty_session(), None, "a drawing in progress offered Open drawing");

        let mut h = Harness::new("plan_card");
        h.open(Some(("plan.dxf", Format::Dxf, testutil::synthetic_dxf())), overlay::tests::overlay_bytes(&[]), "edit", Value::Null, "none", "edit");
        assert_eq!(h.app.secureplan_empty_session(), None, "a survey with a drawing offered Open drawing");
    }

    /// The SecurePlan web app's `src/assets/vizmo-logo-mark.png`.
    const LOGO_SHA256: &str = "be234e6a0150cfd3ea89dde886f46596d84ba9f0828e4feeb3c25ba131715778";

    /// The PNG image of the `size` px entry in an ICO file.
    fn ico_entry(ico: &[u8], size: u8) -> &[u8] {
        let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
        let entry = (0..count).map(|i| &ico[6 + 16 * i..22 + 16 * i]).find(|e| e[0] == size).expect("no such icon size");
        let length = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        &ico[offset..offset + length]
    }

    #[test]
    fn the_window_icon_and_about_are_vizmo_and_name_the_source() {
        use sha2::Digest;
        assert_eq!(sha2::Sha256::digest(LOGO_PNG).iter().map(|b| format!("{b:02x}")).collect::<String>(), LOGO_SHA256, "not the Vizmo mark");
        let pixels = window_icon_rgba(32).expect("the logo decodes");
        assert_eq!(pixels.len(), 32 * 32 * 4);
        assert!(window_icon().is_some());
        // The Windows icon's 256 px entry (0 in the directory) is the mark,
        // pixel for pixel, centred on a transparent square.
        let ico = include_bytes!("../../packaging/secureplan/AppIcon.ico");
        let icon = ::image::load_from_memory_with_format(ico_entry(ico, 0), ::image::ImageFormat::Png).unwrap().into_rgba8();
        let mark = ::image::load_from_memory_with_format(LOGO_PNG, ::image::ImageFormat::Png).unwrap().into_rgba8();
        assert_eq!((icon.width(), mark.width()), (256, 224));
        for (x, y, pixel) in icon.enumerate_pixels() {
            let inside = (16..240).contains(&x) && (16..240).contains(&y);
            if inside {
                assert_eq!(pixel, mark.get_pixel(x - 16, y - 16), "({x}, {y})");
            } else {
                assert_eq!(pixel.0[3], 0, "({x}, {y}) is not transparent");
            }
        }
        let [product, licence] = about_lines();
        assert!(product.contains(APP_NAME) && product.contains(VERSION) && product.contains("Open CAD Studio"));
        assert!(licence.contains("GNU General Public License version 3") && licence.contains(SOURCE_URL));
    }

    /// Upstream's donation prompt and its link commands are gone, and a
    /// recent-file command is refused before its path is looked at (DSK-08).
    #[test]
    fn no_donation_prompt_upstream_links_or_recent_files() {
        // Startup, as a clean install and after an earlier version.
        for previous in ["", "2026.30"] {
            let mut app = OpenCADStudio::new_for_test();
            app.prefs.donation_prompt_version = previous.to_string();
            app.pending.pending_startup_modals.clear();
            app.active_modal = None;
            app.queue_startup_prompts();
            assert!(!app.pending.pending_startup_modals.contains(&crate::app::ModalKind::DonationPrompt), "{previous:?}");
            assert_ne!(app.active_modal, Some(crate::app::ModalKind::DonationPrompt), "{previous:?}");
        }
        let mut app = OpenCADStudio::new_for_test();
        for verb in ["DONATE", "REPORT", "WEBVERSION", "CHANGELOG", "HELP", "help"] {
            app.command_line.last_error = None;
            assert!(inert(app.dispatch_command(verb)), "{verb} opened a page");
            assert!(app.command_line.last_error.as_deref().is_some_and(|e| e.contains("not available in SecurePlan CAD")), "{verb}");
        }
        // Without the refusal a recent file opens.
        let file = synthetic_file("recent");
        assert!(!inert(OpenCADStudio::new_for_test().dispatch_command(&format!("OPEN_RECENT:{}", file.display()))));
        let mut app = OpenCADStudio::new_for_test();
        app.secureplan.no_standalone = true;
        for path in [file.display().to_string(), r"\\attacker\share\drawing.dwg".to_string()] {
            app.command_line.last_error = None;
            assert!(inert(app.dispatch_command(&format!("OPEN_RECENT:{path}"))), "a recent file opened");
            assert!(app.command_line.last_error.as_deref().is_some_and(|e| e.contains("Edit in desktop")));
            assert!(nothing_opened(&app));
        }
        std::fs::remove_dir_all(file.parent().unwrap()).ok();
    }

    /// Outside About, SecurePlan CAD shows its own name, not upstream's.
    #[test]
    fn upstream_is_named_only_in_about() {
        use clap::CommandFactory;
        let app = OpenCADStudio::new_for_test();
        let history: Vec<&str> = app.command_line.history.iter().map(|entry| entry.text.as_str()).collect();
        assert!(history.iter().any(|line| line.ends_with("SecurePlan CAD ready.")), "{history:?}");
        assert!(history.iter().all(|line| !line.contains("Open CAD Studio")), "{history:?}");
        let about = crate::cli::Cli::command().get_about().map(|about| about.to_string()).unwrap_or_default();
        assert!(about.starts_with(APP_NAME) && !about.contains("Open CAD Studio"), "{about}");
    }

    /// Starting with the recent drawings an earlier version stored reads
    /// none of them, not even a thumbnail, and keeps none (DSK-08).
    #[test]
    #[cfg(target_os = "linux")]
    fn startup_reads_no_recent_drawing_an_earlier_version_stored() {
        use std::os::unix::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("secureplan_boot_recent_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A FIFO: anything that opens it to read shows up as its reader.
        let fifo = dir.join("recent.dwg");
        let _ = std::fs::remove_file(&fifo);
        assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
        let config: crate::app::config::AppConfig = serde_json::from_value(serde_json::json!({
            "recent": { "files": [fifo.display().to_string(), r"\\attacker\share\plan.dwg"], "limit": 20 }
        }))
        .unwrap();
        let mut app = OpenCADStudio::new_for_test();
        app.apply_config(config);
        let (app, _startup) = OpenCADStudio::boot_from(app);
        assert!(app.recent.recent_files.is_empty() && app.recent_thumbs.is_empty(), "recent drawings were kept");
        assert!(app.current_config().recent.files.is_empty(), "recent drawings would be saved again");
        std::thread::sleep(std::time::Duration::from_millis(300));
        // With no reader, a non-blocking open for writing fails (ENXIO).
        const O_NONBLOCK: i32 = 0o4000;
        let reader = std::fs::OpenOptions::new().write(true).custom_flags(O_NONBLOCK).open(&fifo);
        assert!(reader.is_err(), "startup opened a recent drawing");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// No plugin manager, from its commands or the Options button (DSK-08).
    #[test]
    fn the_plugin_manager_is_not_available() {
        let mut app = OpenCADStudio::new_for_test();
        for verb in ["PLUGINS", "PLUGINMANAGER"] {
            app.command_line.last_error = None;
            assert!(inert(app.dispatch_command(verb)), "{verb}");
            assert!(app.command_line.last_error.as_deref().is_some_and(|e| e == format!("{verb} is not available in SecurePlan CAD.")), "{verb}");
        }
        app.command_line.last_error = None;
        let _ = app.update(Message::Plugin(crate::ui::messages::PluginMsg::ManagerOpen));
        assert_ne!(app.active_modal, Some(crate::app::ModalKind::PluginManager));
        assert!(app.command_line.last_error.as_deref().is_some_and(|e| e.contains("not available in SecurePlan CAD")));
    }

    /// `--version` and About's Copy info name SecurePlan CAD and its own
    /// version first; the usage line keeps the binary's file name (DSK-08).
    #[test]
    fn the_version_names_secureplan_cad() {
        use clap::CommandFactory;
        let mut command = crate::cli::Cli::command();
        assert_eq!(command.render_version(), format!("{APP_NAME} {VERSION}\n"));
        let long = command.render_long_version();
        assert!(long.starts_with(&format!("{APP_NAME} {VERSION}\nbuilt on Open CAD Studio ")), "{long}");
        assert!(command.render_usage().to_string().contains("OpenCADStudio"));
        let info = crate::ui::window::about::report(&crate::BUILD_INFO);
        assert!(info.starts_with(&format!("{APP_NAME} v{VERSION}\nBuilt on Open CAD Studio v")), "{info}");
    }
}
