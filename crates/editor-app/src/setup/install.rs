//! What the choices need that is not installed, the one command that
//! installs it, and how to run that command in a terminal the user watches.
use super::apps::{self, Choices};
use crate::desktop::tools::{self, Distro, Tool};

/// The programs the setup's desktop uses: bar, launcher, notifications,
/// wallpaper, lock screen, idle, power menu.
fn used() -> Vec<Tool> {
    let wallpaper = if tools::installed(&tools::SWWW) && !tools::installed(&tools::AWWW) {
        tools::SWWW
    } else {
        tools::AWWW
    };
    vec![
        tools::QUICKSHELL,
        tools::ROFI,
        tools::SWAYNC,
        wallpaper,
        tools::HYPRLOCK,
        tools::HYPRIDLE,
        tools::WLEAVE,
    ]
}

/// The programs the desktop needs, and the chosen apps, that are not
/// installed. An app typed in by hand is not listed: its package is unknown.
pub(crate) fn needed(choices: &Choices) -> Vec<Tool> {
    let apps = [&choices.terminal, &choices.browser, &choices.files]
        .into_iter()
        .filter_map(|command| apps::find(command))
        .map(|a| Tool {
            id: a.command,
            name: a.name,
            binary: a.command,
            summary: "",
            packages: a.packages,
        });
    apps.chain(used())
        .filter(|t| !tools::installed(t))
        .collect()
}

/// One install line for the packaged ones (`None` when there are none) and
/// the tools this distribution has no package for.
pub(crate) fn command(missing: &[Tool], distro: Distro) -> (Option<String>, Vec<Tool>) {
    let mut names = vec![];
    let mut unpackaged = vec![];
    for t in missing {
        let p = &t.packages;
        let name = match distro {
            Distro::Arch => p.pacman,
            Distro::Debian => p.apt,
            Distro::Fedora => p.dnf,
            Distro::Suse => p.zypper,
            Distro::NixOs => p.nix,
            Distro::Unknown => None,
        };
        match name {
            Some(n) => names.push(n),
            None => unpackaged.push(*t),
        }
    }
    let line = (!names.is_empty()).then(|| {
        let names = names.join(" ");
        match distro {
            Distro::Arch => format!("sudo pacman -S --needed {names}"),
            Distro::Debian => format!("sudo apt install {names}"),
            Distro::Fedora => format!("sudo dnf install {names}"),
            Distro::Suse => format!("sudo zypper install {names}"),
            // NixOS names its default channel `nixos`; Nix elsewhere, `nixpkgs`.
            Distro::NixOs | Distro::Unknown => format!(
                "nix-env -iA {}",
                names
                    .split(' ')
                    .map(|n| {
                        let channel = if distro == Distro::NixOs {
                            "nixos"
                        } else {
                            "nixpkgs"
                        };
                        format!("{channel}.{n}")
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
        }
    });
    (line, unpackaged)
}

/// The command line that runs `script` in `terminal` and waits for Enter.
pub(crate) fn in_terminal(terminal: &str, script: &str) -> Vec<String> {
    let script = format!("{script}; echo; read -p 'Press Enter to close' _");
    let binary = terminal.split_whitespace().next().unwrap_or(terminal);
    let lead: &[&str] = match binary {
        "foot" => &["foot"],
        "wezterm" => &["wezterm", "start", "--"],
        "gnome-terminal" => &["gnome-terminal", "--"],
        "kitty" | "alacritty" | "ghostty" | "konsole" => &[binary, "-e"],
        _ => &["xterm", "-e"],
    };
    lead.iter()
        .map(|s| s.to_string())
        .chain(["sh".into(), "-c".into(), script])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_line_for_packaged_tools() {
        let (line, none) = command(&[tools::QUICKSHELL, tools::ROFI], Distro::Arch);
        assert_eq!(
            line.as_deref(),
            Some("sudo pacman -S --needed quickshell rofi")
        );
        assert!(none.is_empty());
    }
    #[test]
    fn unpackaged_are_listed() {
        let (line, none) = command(&[tools::QUICKSHELL, tools::ROFI], Distro::Debian);
        assert_eq!(line.as_deref(), Some("sudo apt install rofi"));
        assert_eq!(none.len(), 1);
        assert_eq!(none[0].id, "quickshell");
        assert_eq!(command(&[], Distro::Arch).0, None);
    }
    #[test]
    fn a_chosen_app_that_is_missing_is_installed_too() {
        let choices = Choices {
            terminal: "hye-no-such-terminal".into(),
            browser: "firefox".into(),
            files: "thunar".into(),
            launcher: "rofi".into(),
        };
        let path = std::env::var_os("PATH").unwrap_or_default();
        let firefox_present = tools::installed_in("firefox", &path);
        let missing = needed(&choices);
        assert_eq!(
            missing.iter().any(|t| t.id == "firefox"),
            !firefox_present,
            "a missing chosen browser is listed"
        );
        // A command typed by hand has no known package and is not listed.
        assert!(!missing.iter().any(|t| t.id == "hye-no-such-terminal"));
        let firefox = Tool {
            id: "firefox",
            name: "Firefox",
            binary: "firefox",
            summary: "",
            packages: apps::find("firefox").unwrap().packages,
        };
        assert_eq!(
            command(&[firefox], Distro::Suse).0.as_deref(),
            Some("sudo zypper install MozillaFirefox")
        );
        let thunar = Tool {
            packages: apps::find("thunar").unwrap().packages,
            ..firefox
        };
        assert_eq!(
            command(&[thunar], Distro::NixOs).0.as_deref(),
            Some("nix-env -iA nixos.xfce.thunar")
        );
    }
    #[test]
    fn terminal_argv_per_terminal() {
        assert_eq!(in_terminal("foot", "x")[..3], ["foot", "sh", "-c"]);
        assert_eq!(in_terminal("kitty", "x")[..4], ["kitty", "-e", "sh", "-c"]);
        assert_eq!(in_terminal("nope", "x")[..2], ["xterm", "-e"]);
        assert!(in_terminal("foot", "x")[3].starts_with("x; echo; read"));
    }
}
