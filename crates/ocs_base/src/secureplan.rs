//! SecurePlan CAD's seam in the workspace crates.
//!
//! The SecurePlan integration lives in the application crate
//! (`src/secureplan/`), which the workspace crates cannot reach. What their
//! hook points need lives here instead, behind this crate's `secureplan`
//! feature, which the application's `secureplan` feature turns on in every
//! workspace crate that has a hook point:
//!
//! - the external-resource guard ([`ExternalResource`],
//!   [`external_resource_allowed`], [`reference_allowed`]), which the
//!   application sets while a SecurePlan document is bound;
//! - [`is_remote_reference`] and the path helpers below, which never stat a
//!   path on another machine and keep file paths out of diagnostics (DSK-02);
//! - the network allowlist [`enforce_allowlist`] installed by
//!   [`crate::network::agent`] (DSK-02);
//! - SecurePlan CAD's name and settings folder (DSK-08).
//!
//! Without the feature the helpers behave exactly as upstream: every
//! reference is local, paths show in full and nothing is refused.

use std::path::Path;

/// Whether a drawing reference names another machine: a UNC path
/// (`\\host\share`, `//host/share`, `\\?\UNC\…`, other `\\?\` and `\\.\`
/// device paths) or a URL. Even a stat of such a path can reach the network
/// (and on Windows send the user's credentials), so a SecurePlan build never
/// touches one (DSK-02).
pub fn is_remote_reference(reference: &str) -> bool {
    let normalised = reference.trim().replace('\\', "/");
    normalised.starts_with("//") || normalised.contains("://")
}

/// Whether a drawing-controlled file reference may be looked up on disk: in
/// SecurePlan builds never when it names another machine (UNC path or URL),
/// since even a stat can reach the network (DSK-02). Always true otherwise.
pub fn reference_is_local(reference: &str) -> bool {
    !cfg!(feature = "secureplan") || !is_remote_reference(reference)
}

/// [`reference_is_local`] for a path.
pub fn path_is_local(path: &Path) -> bool {
    reference_is_local(&path.to_string_lossy())
}

/// A path as diagnostics, errors and performance traces show it. SecurePlan
/// CAD never writes file paths there (DSK-02).
pub fn diagnostic_path(path: &Path) -> String {
    if cfg!(feature = "secureplan") {
        "[redacted]".to_string()
    } else {
        path.display().to_string()
    }
}

/// Remove every trace of `paths` (the full path, its folder and its file
/// name) from a diagnostic in SecurePlan builds, whatever produced it.
pub fn scrub_paths(message: &str, paths: &[&Path]) -> String {
    if !cfg!(feature = "secureplan") {
        return message.to_string();
    }
    let mut pieces: Vec<String> = Vec::new();
    for path in paths {
        pieces.push(path.display().to_string());
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            pieces.push(parent.display().to_string());
        }
        if let Some(name) = path.file_name() {
            pieces.push(name.to_string_lossy().into_owned());
        }
        if let Some(stem) = path.file_stem() {
            pieces.push(stem.to_string_lossy().into_owned());
        }
    }
    // Longest first, so a folder never leaves part of a full path behind.
    pieces.sort_by_key(|piece| std::cmp::Reverse(piece.len()));
    let mut scrubbed = message.to_string();
    for piece in pieces.iter().filter(|piece| piece.len() > 1) {
        scrubbed = scrubbed.replace(piece.as_str(), "[redacted]");
    }
    scrubbed
}

/// Whether a launch argument is a `secureplan-cad:` link.
pub fn is_launch_url(argument: &str) -> bool {
    argument.get(..15).is_some_and(|scheme| scheme.eq_ignore_ascii_case("secureplan-cad:"))
}

/// The product name shown wherever upstream showed its own, outside About.
pub const PRODUCT_NAME: &str = if cfg!(feature = "secureplan") { "SecurePlan CAD" } else { "Open CAD Studio" };

#[cfg(feature = "secureplan")]
pub use enabled::*;

#[cfg(feature = "secureplan")]
mod enabled {
    use std::sync::atomic::{AtomicBool, Ordering};

    /// SecurePlan CAD's name (DSK-08).
    pub const APP_NAME: &str = "SecurePlan CAD";

    /// The settings folder's name: never upstream's, so the two never share
    /// settings.
    pub const CONFIG_DIR_NAME: &str = "SecurePlanCAD";

    /// The message shown for anything the SecurePlan build refuses.
    pub const DISABLED: &str = "This feature is not available in SecurePlan CAD.";

    /// External resources a drawing can reference.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ExternalResource {
        /// An Xref drawing read from disk.
        Xref,
        /// A raster image, underlay, material texture or light profile read
        /// from disk or fetched over the network.
        Image,
        /// A table's data link: a spreadsheet or CSV file the drawing names,
        /// read by DATALINKUPDATE and written by DATALINKUPDATE WRITE.
        DataLink,
    }

    static REFUSE_XREF: AtomicBool = AtomicBool::new(false);
    static REFUSE_IMAGE: AtomicBool = AtomicBool::new(false);
    static REFUSE_DATA_LINK: AtomicBool = AtomicBool::new(false);

    fn flag(kind: ExternalResource) -> &'static AtomicBool {
        match kind {
            ExternalResource::Xref => &REFUSE_XREF,
            ExternalResource::Image => &REFUSE_IMAGE,
            ExternalResource::DataLink => &REFUSE_DATA_LINK,
        }
    }

    // The application's unit tests run in parallel threads of one process,
    // and many upstream tests resolve images and Xrefs: a test that binds a
    // SecurePlan document must not refuse them for every other test. Test
    // builds therefore also keep a per-thread refusal, set only by the
    // application's tests. A reference is allowed only if neither refuses it.
    #[cfg(any(test, feature = "test-isolation"))]
    thread_local! {
        static THREAD_REFUSED: std::cell::Cell<[bool; 3]> = const { std::cell::Cell::new([false; 3]) };
    }

    /// Refuse (or allow again) every resolution of `kind`, process-wide.
    pub fn set_external_resource_refused(kind: ExternalResource, refused: bool) {
        flag(kind).store(refused, Ordering::SeqCst);
    }

    /// Refuse (or allow again) every resolution of `kind` on this thread
    /// only. Test builds only.
    #[cfg(any(test, feature = "test-isolation"))]
    pub fn set_external_resource_refused_on_thread(kind: ExternalResource, refused: bool) {
        THREAD_REFUSED.with(|cell| {
            let mut flags = cell.get();
            flags[kind as usize] = refused;
            cell.set(flags);
        });
    }

    /// Whether a reference of `kind` may be resolved. Consulted before any
    /// disk read or network request for it.
    pub fn external_resource_allowed(kind: ExternalResource) -> bool {
        #[cfg(any(test, feature = "test-isolation"))]
        if THREAD_REFUSED.with(|cell| cell.get()[kind as usize]) {
            return false;
        }
        !flag(kind).load(Ordering::SeqCst)
    }

    /// Whether the reference `reference` of `kind` may be resolved: the kind
    /// is not refused and the reference is local.
    pub fn reference_allowed(kind: ExternalResource, reference: &str) -> bool {
        external_resource_allowed(kind) && !super::is_remote_reference(reference)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub use network::*;

    /// DSK-02: the SecurePlan build makes no network request except the
    /// DSK-07 updater's requests to the GitHub Releases of
    /// `vizmo-vms/OpenCADStudio` and their asset downloads. Every native
    /// HTTP request goes through [`crate::network::agent`], which installs
    /// [`enforce_allowlist`] and follows no redirects.
    #[cfg(not(target_arch = "wasm32"))]
    mod network {
        use ureq::http::{Request, Response, Uri};
        use ureq::middleware::MiddlewareNext;
        use ureq::{Body, SendBody};

        /// `(host, path prefix)` pairs the updater may request, over HTTPS
        /// only. Release assets redirect from `github.com` to the
        /// `githubusercontent.com` asset hosts; the updater must follow that
        /// redirect itself (the agent follows none) and each hop is checked
        /// here.
        const ALLOWED: &[(&str, &str)] = &[
            ("api.github.com", "/repos/vizmo-vms/OpenCADStudio/releases"),
            ("github.com", "/vizmo-vms/OpenCADStudio/releases/"),
            ("objects.githubusercontent.com", "/"),
            ("release-assets.githubusercontent.com", "/"),
        ];

        /// Whether the SecurePlan build may request `uri`.
        pub fn request_allowed(uri: &Uri) -> bool {
            if uri.scheme_str() != Some("https") || uri.port_u16().is_some_and(|port| port != 443) {
                return false;
            }
            // Credentials in the authority are refused outright.
            if uri.authority().is_some_and(|authority| authority.as_str().contains('@')) {
                return false;
            }
            let (Some(host), path) = (uri.host(), uri.path()) else {
                return false;
            };
            let path_is_plain = !path.split('/').any(|segment| segment == ".." || segment == ".");
            path_is_plain
                && ALLOWED.iter().any(|(allowed_host, prefix)| {
                    host.eq_ignore_ascii_case(allowed_host) && path_within(path, prefix)
                })
        }

        /// `prefix` ending in `/` admits everything below it; otherwise it
        /// admits itself and everything below it.
        fn path_within(path: &str, prefix: &str) -> bool {
            match path.strip_prefix(prefix) {
                Some(rest) => prefix.ends_with('/') || rest.is_empty() || rest.starts_with('/'),
                None => false,
            }
        }

        /// ureq middleware refusing every request outside [`request_allowed`].
        pub fn enforce_allowlist(
            request: Request<SendBody>,
            next: MiddlewareNext,
        ) -> Result<Response<Body>, ureq::Error> {
            if request_allowed(request.uri()) {
                next.handle(request)
            } else {
                Err(ureq::Error::BadUri(
                    "Network access outside the SecurePlan CAD updater is not allowed.".to_string(),
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_references_are_recognised() {
        for remote in [r"\\host\share\a.png", "//host/share/a.png", r"\\?\UNC\host\a", "https://example.com/a.png", " file://x"] {
            assert!(is_remote_reference(remote), "{remote}");
        }
        for local in ["C:/plans/a.png", "a.png", "/home/user/a.png", r"C:\plans\a.png"] {
            assert!(!is_remote_reference(local), "{local}");
        }
    }

    #[cfg(feature = "secureplan")]
    #[test]
    fn helpers_hide_paths_and_remote_references() {
        let path = Path::new("/home/user/plans/site.dwg");
        assert_eq!(diagnostic_path(path), "[redacted]");
        assert!(!reference_is_local("//host/share/a.png"));
        let scrubbed = scrub_paths("cannot open /home/user/plans/site.dwg (site)", &[path]);
        assert!(!scrubbed.contains("site") && !scrubbed.contains("/home"), "{scrubbed}");
    }

    #[cfg(not(feature = "secureplan"))]
    #[test]
    fn helpers_are_inert_without_the_feature() {
        let path = Path::new("/home/user/plans/site.dwg");
        assert_eq!(diagnostic_path(path), path.display().to_string());
        assert!(reference_is_local("//host/share/a.png"));
        assert_eq!(scrub_paths("x /home/user/plans/site.dwg", &[path]), "x /home/user/plans/site.dwg");
    }

    #[cfg(feature = "secureplan")]
    #[test]
    fn thread_refusal_stays_on_its_thread() {
        set_external_resource_refused_on_thread(ExternalResource::Xref, true);
        assert!(!external_resource_allowed(ExternalResource::Xref));
        std::thread::spawn(|| assert!(external_resource_allowed(ExternalResource::Xref))).join().unwrap();
        set_external_resource_refused_on_thread(ExternalResource::Xref, false);
        assert!(external_resource_allowed(ExternalResource::Xref));
    }
}
