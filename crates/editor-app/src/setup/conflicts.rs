//! Programs that do the same job as a part of the new desktop: another bar,
//! notification program, wallpaper program or idle program. Running both
//! shows two bars, lets the wrong program answer notifications, or locks the
//! screen twice. They can be turned off (stopped, and kept from starting at
//! login, undone with Undo) or uninstalled with the package manager.
use crate::desktop::run;
use crate::desktop::tools::{self, Distro, Packages, Tool};

/// What a conflicting program does, in the words the setup shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Bar,
    Notifications,
    Wallpaper,
    Idle,
    Launcher,
    PowerMenu,
    Lock,
}

const fn tool(id: &'static str, name: &'static str, packages: Packages) -> Tool {
    Tool {
        id,
        name,
        binary: id,
        summary: "",
        packages,
    }
}

const DUNST: Tool = tool("dunst", "dunst", Packages::same("dunst"));
const SWAYBG: Tool = tool("swaybg", "swaybg", Packages::same("swaybg"));
const SWAYIDLE: Tool = tool("swayidle", "swayidle", Packages::same("swayidle"));
const SWAYLOCK: Tool = tool("swaylock", "swaylock", Packages::same("swaylock"));

/// Programs that do not clash with the new desktop but that it does not use:
/// other launchers, power menus and lock screens, and the old swww.
const UNUSED: [(Tool, Role); 5] = [
    (tools::FUZZEL, Role::Launcher),
    (tools::WOFI, Role::Launcher),
    (tools::WLOGOUT, Role::PowerMenu),
    (SWAYLOCK, Role::Lock),
    (tools::SWWW, Role::Wallpaper),
];

/// After setup: the desktop programs installed here that the new desktop
/// does not use, clashing or not, to offer for removal. Apps (terminals,
/// browsers, file managers) are never listed: people use several.
pub(crate) fn leftovers() -> Vec<Conflict> {
    let used: Vec<&str> = super::install::used().iter().map(|t| t.binary).collect();
    KNOWN
        .iter()
        .chain(UNUSED.iter())
        .filter(|(t, _)| !used.contains(&t.binary) && tools::installed(t))
        .map(|&(tool, role)| Conflict {
            tool,
            role,
            running: run::is_running(tool.binary),
        })
        .collect()
}

/// Every program the setup knows to conflict, with its role.
const KNOWN: [(Tool, Role); 6] = [
    (tools::WAYBAR, Role::Bar),
    (tools::MAKO, Role::Notifications),
    (DUNST, Role::Notifications),
    (tools::HYPRPAPER, Role::Wallpaper),
    (SWAYBG, Role::Wallpaper),
    (SWAYIDLE, Role::Idle),
];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Conflict {
    pub tool: Tool,
    pub role: Role,
    pub running: bool,
}

/// The conflicting programs installed on this computer.
pub(crate) fn found() -> Vec<Conflict> {
    KNOWN
        .iter()
        .filter(|(t, _)| tools::installed(t))
        .map(|&(tool, role)| Conflict {
            tool,
            role,
            running: run::is_running(tool.binary),
        })
        .collect()
}

/// One remove command for the packaged ones (`None` when there are none),
/// and the ones this distribution has no package for.
pub(crate) fn remove_command(tools: &[Tool], distro: Distro) -> (Option<String>, Vec<Tool>) {
    let mut names = vec![];
    let mut unpackaged = vec![];
    for t in tools {
        let p = &t.packages;
        match match distro {
            Distro::Arch => p.pacman,
            Distro::Debian => p.apt,
            Distro::Fedora => p.dnf,
            Distro::Suse => p.zypper,
            Distro::NixOs | Distro::Unknown => p.nix,
        } {
            Some(n) => names.push(n),
            None => unpackaged.push(*t),
        }
    }
    let line = (!names.is_empty()).then(|| {
        let names = names.join(" ");
        match distro {
            // -s also removes what only they needed; pacman refuses if
            // another package still depends on them.
            Distro::Arch => format!("sudo pacman -Rs {names}"),
            Distro::Debian => format!("sudo apt remove {names}"),
            Distro::Fedora => format!("sudo dnf remove {names}"),
            Distro::Suse => format!("sudo zypper remove {names}"),
            // Only what was installed with nix-env; configuration.nix
            // packages are removed there.
            Distro::NixOs | Distro::Unknown => format!("nix-env -e {names}"),
        }
    });
    (line, unpackaged)
}

/// The systemd user unit that starts `binary` at login, if it has one.
fn unit(binary: &str) -> String {
    format!("{binary}.service")
}

fn systemctl_output(args: &[&str]) -> Option<std::process::Output> {
    std::process::Command::new("systemctl")
        .arg("--user")
        .args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
}

/// `systemctl --user is-enabled`'s answer ("enabled", "masked", "not-found",
/// ...); empty when systemd cannot be asked.
fn unit_state(unit: &str) -> String {
    systemctl_output(&["is-enabled", unit])
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// Run `systemctl --user args`; whether it succeeded.
fn systemctl(args: &[&str]) -> bool {
    systemctl_output(args).is_some_and(|o| o.status.success())
}

/// What turning a program off changed, so Undo can change it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// Its login service was enabled and is now disabled.
    Disabled(String),
    /// Its service is now masked, so D-Bus cannot start it for a notification.
    Masked(String),
    /// It was running and was stopped.
    Stopped(&'static str),
}

/// Stop `conflicts` and keep them from starting at login.
pub(crate) fn turn_off(conflicts: &[Conflict]) -> Vec<Change> {
    let mut changes = vec![];
    for c in conflicts {
        let unit = unit(c.tool.binary);
        let state = unit_state(&unit);
        // `systemctl --user is-enabled` says "not-found" for no such unit.
        let exists = !state.is_empty() && state != "not-found";
        if c.role == Role::Notifications && exists && state != "masked" {
            // A notification program is started by D-Bus when a notification
            // arrives and none is running: only masking its service prevents
            // that. A unit file in the user's own folder cannot be masked;
            // disabling it is the next best.
            if systemctl(&["mask", "--now", &unit]) {
                changes.push(Change::Masked(unit));
            } else if state.starts_with("enabled") && systemctl(&["disable", "--now", &unit]) {
                changes.push(Change::Disabled(unit));
            }
        } else if exists && state.starts_with("enabled") && systemctl(&["disable", "--now", &unit])
        {
            changes.push(Change::Disabled(unit));
        }
        if run::is_running(c.tool.binary) {
            run::stop_running(c.tool.binary);
            changes.push(Change::Stopped(c.tool.binary));
        }
    }
    changes
}

/// Undo [`turn_off`]: services come back; stopped programs start again.
pub(crate) fn turn_back_on(changes: &[Change]) {
    for c in changes {
        match c {
            Change::Disabled(unit) => {
                systemctl(&["enable", "--now", unit]);
            }
            Change::Masked(unit) => {
                systemctl(&["unmask", unit]);
            }
            Change::Stopped(binary) => {
                let _ = run::spawn_program(binary, &[]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remove_commands_use_each_managers_names() {
        let tools = [tools::WAYBAR, tools::MAKO];
        assert_eq!(
            remove_command(&tools, Distro::Debian).0.as_deref(),
            Some("sudo apt remove waybar mako-notifier")
        );
        assert_eq!(
            remove_command(&tools, Distro::Arch).0.as_deref(),
            Some("sudo pacman -Rs waybar mako")
        );
        assert_eq!(
            remove_command(&tools, Distro::NixOs).0.as_deref(),
            Some("nix-env -e waybar mako")
        );
        assert_eq!(remove_command(&[], Distro::Arch).0, None);
    }
    #[test]
    fn turning_off_stops_a_running_conflict() {
        // A stand-in named like swaybg: `sleep` copied under that name.
        let dir = std::env::temp_dir().join(format!("hye-conflict-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("swaybg");
        std::fs::copy("/bin/sleep", &fake).unwrap();
        let mut child = std::process::Command::new(&fake).arg("30").spawn().unwrap();
        let mut seen = false;
        for _ in 0..50 {
            if run::is_running("swaybg") {
                seen = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(seen, "the stand-in runs");
        let conflict = Conflict {
            tool: SWAYBG,
            role: Role::Wallpaper,
            running: true,
        };
        let changes = turn_off(&[conflict]);
        assert!(changes.contains(&Change::Stopped("swaybg")), "{changes:?}");
        let _ = child.wait();
        assert!(!run::is_running("swaybg"));
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn leftovers_never_include_what_the_new_desktop_uses() {
        let used: Vec<&str> = super::super::install::used()
            .iter()
            .map(|t| t.binary)
            .collect();
        for c in leftovers() {
            assert!(!used.contains(&c.tool.binary), "{}", c.tool.binary);
        }
        for (t, _) in UNUSED {
            for app in ["kitty", "foot", "firefox", "thunar", "dolphin"] {
                assert_ne!(t.binary, app, "apps are never offered for removal");
            }
        }
    }
    #[test]
    fn every_role_has_a_known_conflict_and_none_is_part_of_the_setup() {
        for role in [Role::Bar, Role::Notifications, Role::Wallpaper, Role::Idle] {
            assert!(KNOWN.iter().any(|(_, r)| *r == role), "{role:?}");
        }
        for (t, _) in KNOWN {
            for used in [
                "quickshell",
                "swaync",
                "awww",
                "swww",
                "hypridle",
                "hyprlock",
            ] {
                assert_ne!(t.binary, used);
            }
        }
    }
}
