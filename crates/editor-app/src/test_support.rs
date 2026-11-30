//! Private test fixtures survive PID reuse and clean up during panic unwinding.
use std::{
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
pub(super) struct TempDir(PathBuf);
impl TempDir {
    pub(super) fn new(label: &str) -> Self {
        assert!(label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        for attempt in 0..32 {
            let path = std::env::temp_dir()
                .join(format!("{label}-{}-{nonce}-{attempt}", std::process::id()));
            match std::fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("Cannot create private test fixture: {e}"),
            }
        }
        panic!("Private fixture name collision limit")
    }
    pub(super) fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Save a PNG of `window` to `$HYPRLAND_EDITOR_TEST_CAPTURE{suffix}` when that
/// variable is set (the CI `ui-review` job collects these).
pub(super) fn capture(window: &impl gtk::prelude::IsA<gtk::Native>, suffix: &str) {
    use gtk::prelude::*;
    let Ok(path) = std::env::var("HYPRLAND_EDITOR_TEST_CAPTURE") else {
        return;
    };
    let window = window.upcast_ref::<gtk::Native>();
    // A window that has not drawn yet gives an empty snapshot: let the main
    // loop run (up to 2 s) before giving up on this one screenshot.
    let mut node = None;
    for _ in 0..100 {
        let paintable = gtk::WidgetPaintable::new(Some(window));
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(&snapshot, window.width() as f64, window.height() as f64);
        node = snapshot.to_node();
        if node.is_some() {
            break;
        }
        let context = gtk::glib::MainContext::default();
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let Some(node) = node else {
        eprintln!(
            "capture{suffix}: the window drew nothing (mapped: {}, {} × {}); no screenshot",
            window.is_mapped(),
            window.width(),
            window.height()
        );
        return;
    };
    window
        .renderer()
        .unwrap()
        .render_texture(&node, None)
        .save_to_png(format!("{path}{suffix}"))
        .unwrap();
}

/// Every widget under `root`, depth first, in sibling order.
pub(super) fn descendants(root: &gtk::Widget) -> Vec<gtk::Widget> {
    use gtk::prelude::*;
    let mut out = vec![];
    let mut child = root.first_child();
    while let Some(widget) = child {
        out.push(widget.clone());
        out.extend(descendants(&widget));
        child = widget.next_sibling();
    }
    out
}
