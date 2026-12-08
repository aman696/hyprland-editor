//! The programs that make up a Hyprland desktop besides the compositor, whether
//! each is installed, and how to install a missing one on this distribution.
use std::path::Path;

/// Package names per package manager; `None` where the tool isn't packaged.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Packages {
    pub pacman: Option<&'static str>,
    pub apt: Option<&'static str>,
    pub dnf: Option<&'static str>,
    pub zypper: Option<&'static str>,
    pub nix: Option<&'static str>,
}

const fn everywhere(name: &'static str) -> Packages {
    Packages::same(name)
}

impl Packages {
    /// The same package name on every distribution.
    pub(crate) const fn same(name: &'static str) -> Packages {
        Packages {
            pacman: Some(name),
            apt: Some(name),
            dnf: Some(name),
            zypper: Some(name),
            nix: Some(name),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    /// The executable looked up in `PATH`, also the process name of a running instance.
    pub binary: &'static str,
    pub summary: &'static str,
    pub packages: Packages,
}

pub(crate) const WAYBAR: Tool = Tool {
    id: "waybar",
    name: "Waybar",
    binary: "waybar",
    summary: "The most widely used Wayland bar: JSON config, CSS styling, many built-in modules",
    packages: everywhere("waybar"),
};
pub(crate) const QUICKSHELL: Tool = Tool {
    id: "quickshell",
    name: "Quickshell",
    binary: "quickshell",
    summary: "QML shell toolkit: bars, panels and widgets, all drawn by one process",
    packages: Packages {
        pacman: Some("quickshell"),
        apt: None,
        dnf: None,
        zypper: None,
        nix: Some("quickshell"),
    },
};
pub(crate) const FUZZEL: Tool = Tool {
    id: "fuzzel",
    name: "fuzzel",
    binary: "fuzzel",
    summary: "Fast application launcher with an INI config",
    packages: everywhere("fuzzel"),
};
pub(crate) const ROFI: Tool = Tool {
    id: "rofi",
    name: "rofi",
    binary: "rofi",
    summary: "Launcher and menu with themes (Wayland support since rofi 2.0)",
    packages: Packages {
        // Arch merged rofi-wayland back into rofi with 2.0.
        pacman: Some("rofi"),
        apt: Some("rofi"),
        dnf: Some("rofi-wayland"),
        zypper: Some("rofi-wayland"),
        nix: Some("rofi-wayland"),
    },
};
pub(crate) const WOFI: Tool = Tool {
    id: "wofi",
    name: "wofi",
    binary: "wofi",
    summary: "GTK launcher styled with CSS",
    packages: everywhere("wofi"),
};
pub(crate) const MAKO: Tool = Tool {
    id: "mako",
    name: "mako",
    binary: "mako",
    summary: "Lightweight notification daemon with a plain-text config",
    packages: Packages {
        pacman: Some("mako"),
        apt: Some("mako-notifier"),
        dnf: Some("mako"),
        zypper: Some("mako"),
        nix: Some("mako"),
    },
};
pub(crate) const SWAYNC: Tool = Tool {
    id: "swaync",
    name: "SwayNotificationCenter",
    binary: "swaync",
    summary: "Notifications with a control-center panel, JSON config and CSS",
    packages: Packages {
        pacman: Some("swaync"),
        apt: Some("sway-notification-center"),
        dnf: Some("SwayNotificationCenter"),
        zypper: Some("SwayNotificationCenter"),
        nix: Some("swaynotificationcenter"),
    },
};
pub(crate) const HYPRPAPER: Tool = Tool {
    id: "hyprpaper",
    name: "hyprpaper",
    binary: "hyprpaper",
    summary: "Hyprland's own wallpaper utility (hyprlang config)",
    packages: everywhere("hyprpaper"),
};
pub(crate) const AWWW: Tool = Tool {
    id: "awww",
    name: "awww",
    binary: "awww",
    summary: "Wallpaper daemon with animated transitions (swww's new name since 0.12)",
    packages: Packages {
        pacman: Some("awww"),
        apt: None,
        dnf: None,
        zypper: None,
        nix: Some("awww"),
    },
};
pub(crate) const WLEAVE: Tool = Tool {
    id: "wleave",
    name: "wleave",
    binary: "wleave",
    summary: "Power menu (GTK4 fork of wlogout): a JSON layout and CSS",
    packages: Packages {
        // Not in Arch's repositories: the AUR (checked 2026-11-29).
        pacman: None,
        apt: None,
        dnf: None,
        zypper: None,
        nix: Some("wleave"),
    },
};
pub(crate) const MATUGEN: Tool = Tool {
    id: "matugen",
    name: "matugen",
    binary: "matugen",
    summary: "Takes a colour scheme from an image (for Theme From Wallpaper)",
    packages: Packages {
        pacman: Some("matugen"),
        apt: None,
        dnf: None,
        zypper: None,
        nix: Some("matugen"),
    },
};
pub(crate) const SWWW: Tool = Tool {
    id: "swww",
    name: "swww",
    binary: "swww",
    summary: "The same wallpaper daemon under its old name (before 0.12)",
    packages: Packages {
        // Arch's awww replaces swww.
        pacman: Some("awww"),
        ..everywhere("swww")
    },
};
pub(crate) const HYPRLOCK: Tool = Tool {
    id: "hyprlock",
    name: "hyprlock",
    binary: "hyprlock",
    summary: "Hyprland's own lock screen",
    packages: everywhere("hyprlock"),
};
pub(crate) const HYPRIDLE: Tool = Tool {
    id: "hypridle",
    name: "hypridle",
    binary: "hypridle",
    summary: "Hyprland's own idle daemon: lock, dim or suspend after a timeout",
    packages: everywhere("hypridle"),
};
pub(crate) const WLOGOUT: Tool = Tool {
    id: "wlogout",
    name: "wlogout",
    binary: "wlogout",
    summary: "Full-screen power menu: lock, log out, suspend, reboot, shut down",
    packages: Packages {
        pacman: None,
        apt: Some("wlogout"),
        dnf: Some("wlogout"),
        zypper: Some("wlogout"),
        nix: Some("wlogout"),
    },
};

/// Whether `binary` is an executable file in one of `path`'s directories.
pub(crate) fn installed_in(binary: &str, path: &std::ffi::OsStr) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::env::split_paths(path).any(|dir| {
        std::fs::metadata(dir.join(binary))
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    })
}

pub(crate) fn installed(tool: &Tool) -> bool {
    std::env::var_os("PATH").is_some_and(|p| installed_in(tool.binary, &p))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Distro {
    Arch,
    Debian,
    Fedora,
    Suse,
    NixOs,
    Unknown,
}

/// The distribution family from the text of `/etc/os-release` (`ID`, then `ID_LIKE`).
pub(crate) fn distro_from(os_release: &str) -> Distro {
    let field = |key: &str| {
        os_release
            .lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .map(|v| v.trim().trim_matches('"').to_ascii_lowercase())
            .unwrap_or_default()
    };
    let (id, like) = (field("ID"), field("ID_LIKE"));
    for word in std::iter::once(id.as_str()).chain(like.split_whitespace()) {
        let found = match word {
            "arch" | "endeavouros" | "manjaro" | "cachyos" | "garuda" => Distro::Arch,
            "debian" | "ubuntu" | "linuxmint" | "pop" => Distro::Debian,
            "fedora" | "rhel" | "nobara" => Distro::Fedora,
            "opensuse" | "suse" | "opensuse-tumbleweed" => Distro::Suse,
            "nixos" => Distro::NixOs,
            _ => continue,
        };
        return found;
    }
    Distro::Unknown
}

pub(crate) fn distro() -> Distro {
    std::fs::read_to_string(Path::new("/etc/os-release"))
        .map(|t| distro_from(&t))
        .unwrap_or(Distro::Unknown)
}

/// The command that installs `tool` here, when its package is known.
pub(crate) fn install_command(tool: &Tool, distro: Distro) -> Option<String> {
    let p = &tool.packages;
    Some(match distro {
        Distro::Arch => match p.pacman {
            Some(name) => format!("sudo pacman -S {name}"),
            None => format!("yay -S {}  # from the AUR", tool.binary),
        },
        Distro::Debian => format!("sudo apt install {}", p.apt?),
        Distro::Fedora => format!("sudo dnf install {}", p.dnf?),
        Distro::Suse => format!("sudo zypper install {}", p.zypper?),
        Distro::NixOs => format!(
            "add pkgs.{} to environment.systemPackages (or nix profile install nixpkgs#{0})",
            p.nix?
        ),
        Distro::Unknown => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distributions_are_read_from_id_then_id_like() {
        assert_eq!(distro_from("NAME=\"Arch Linux\"\nID=arch\n"), Distro::Arch);
        assert_eq!(
            distro_from("ID=pop\nID_LIKE=\"ubuntu debian\"\n"),
            Distro::Debian
        );
        assert_eq!(
            distro_from("ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n"),
            Distro::Suse
        );
        assert_eq!(distro_from("ID=weird\nID_LIKE=fedora\n"), Distro::Fedora);
        assert_eq!(distro_from("ID=nixos\n"), Distro::NixOs);
        assert_eq!(distro_from("ID=gentoo\n"), Distro::Unknown);
    }
    #[test]
    fn install_commands_use_each_managers_package_name() {
        assert_eq!(
            install_command(&MAKO, Distro::Debian).unwrap(),
            "sudo apt install mako-notifier"
        );
        assert_eq!(
            install_command(&WLOGOUT, Distro::Arch).unwrap(),
            "yay -S wlogout  # from the AUR"
        );
        // Checked against archlinux.org and the AUR on 2026-11-29.
        assert_eq!(
            install_command(&WLEAVE, Distro::Arch).unwrap(),
            "yay -S wleave  # from the AUR"
        );
        assert_eq!(
            install_command(&ROFI, Distro::Arch).unwrap(),
            "sudo pacman -S rofi"
        );
        assert_eq!(
            install_command(&AWWW, Distro::Arch).unwrap(),
            "sudo pacman -S awww"
        );
        assert_eq!(
            install_command(&MATUGEN, Distro::Arch).unwrap(),
            "sudo pacman -S matugen"
        );
        assert!(install_command(&WAYBAR, Distro::Unknown).is_none());
    }
    #[test]
    fn installed_means_an_executable_file_on_the_path() {
        let dir = std::env::temp_dir().join(format!("hye-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("waybar");
        std::fs::write(&bin, "#!/bin/sh\n").unwrap();
        let path = std::ffi::OsString::from(format!("/nonexistent:{}", dir.display()));
        assert!(!installed_in("waybar", &path));
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(installed_in("waybar", &path));
        assert!(!installed_in("mako", &path));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
