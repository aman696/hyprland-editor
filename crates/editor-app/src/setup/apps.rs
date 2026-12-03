//! The everyday apps a desktop opens with shortcuts, and which are installed.
use std::ffi::OsStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Terminal,
    Browser,
    Files,
}

/// A known app: its name as people know it and the command that opens it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct App {
    pub name: &'static str,
    pub command: &'static str,
}

const fn app(name: &'static str, command: &'static str) -> App {
    App { name, command }
}

const TERMINALS: &[App] = &[
    app("Kitty", "kitty"),
    app("Foot", "foot"),
    app("Alacritty", "alacritty"),
    app("WezTerm", "wezterm"),
    app("Ghostty", "ghostty"),
    app("GNOME Terminal", "gnome-terminal"),
    app("Konsole", "konsole"),
];
const BROWSERS: &[App] = &[
    app("Firefox", "firefox"),
    app("Chromium", "chromium"),
    app("Google Chrome", "google-chrome-stable"),
    app("Brave", "brave"),
    app("Zen", "zen-browser"),
];
const FILES: &[App] = &[
    app("Dolphin", "dolphin"),
    app("Files (Nautilus)", "nautilus"),
    app("Thunar", "thunar"),
    app("Nemo", "nemo"),
    app("PCManFM", "pcmanfm"),
];

pub(crate) fn known(kind: Kind) -> &'static [App] {
    match kind {
        Kind::Terminal => TERMINALS,
        Kind::Browser => BROWSERS,
        Kind::Files => FILES,
    }
}

/// The known apps of `kind` installed in `path` (a `PATH` value).
pub(crate) fn installed(kind: Kind, path: &OsStr) -> Vec<&'static App> {
    known(kind)
        .iter()
        .filter(|a| {
            let binary = a.command.split_whitespace().next().unwrap_or(a.command);
            crate::desktop::tools::installed_in(binary, path)
        })
        .collect()
}

/// The name people know `command` by (the command itself when unknown).
pub(crate) fn name_of(command: &str) -> String {
    [Kind::Terminal, Kind::Browser, Kind::Files]
        .iter()
        .flat_map(|k| known(*k))
        .find(|a| a.command == command)
        .map_or_else(|| command.to_string(), |a| a.name.to_string())
}

/// What the shortcuts open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Choices {
    pub terminal: String,
    pub browser: String,
    pub files: String,
    pub launcher: String,
}

impl Choices {
    /// The first installed app of each kind (Hyprland's own example names
    /// when none is), and rofi as the launcher.
    pub(crate) fn detect(path: &OsStr) -> Choices {
        let pick = |kind: Kind, fallback: &str| {
            installed(kind, path)
                .first()
                .map_or_else(|| fallback.to_string(), |a| a.command.to_string())
        };
        Choices {
            terminal: pick(Kind::Terminal, "kitty"),
            browser: pick(Kind::Browser, "firefox"),
            files: pick(Kind::Files, "dolphin"),
            launcher: "rofi -show drun".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installed_apps_follow_path() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::test_support::TempDir::new("setup-apps");
        for name in ["foot", "thunar"] {
            let p = dir.path().join(name);
            std::fs::write(&p, "").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = dir.path().as_os_str();
        assert_eq!(installed(Kind::Terminal, path), [&app("Foot", "foot")]);
        assert_eq!(installed(Kind::Files, path), [&app("Thunar", "thunar")]);
        assert!(installed(Kind::Browser, path).is_empty());
        let c = Choices::detect(path);
        assert_eq!(
            (c.terminal.as_str(), c.browser.as_str(), c.files.as_str()),
            ("foot", "firefox", "thunar")
        );
    }
}
