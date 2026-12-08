//! Design Hyprland from scratch: a staging file Hyprland does not read,
//! seeded from Hyprland's own default config, then "Make It My Config":
//! the old files under `~/.config/hypr` and `~/.config/quickshell` move into
//! one dated backup folder (with a list of what moved, so Restore can put
//! them back) and the staging file becomes the main config. Nothing is
//! deleted until the user deletes the backup.
use std::path::{Path, PathBuf};

/// The staging file's name without extension.
pub(crate) const STAGING: &str = "hyprland-editor-scratch";
/// The list of moved paths (relative to the config folder) in a backup.
const MANIFEST: &str = "moved.txt";

/// Hyprland's default configs (BSD-3-Clause, see THIRD_PARTY_NOTICES.md).
const STOCK_LUA: &str = include_str!("../../editor-core/tests/fixtures/stock/hyprland-0.55.4.lua");
const STOCK_CONF: &str =
    include_str!("../../editor-core/tests/fixtures/stock/hyprland-0.52.2.conf");

/// Lines of the 0.52.2 `.conf` example that Hyprland 0.53+ rejects, and
/// their current form (checked with `Hyprland --verify-config`, 0.55.4).
const CONF_UPDATES: [(&str, &str); 4] = [
    (
        "    pseudotile = true # Master switch for pseudotiling. Enabling is bound to mainMod + P in the keybinds section below\n",
        "",
    ),
    (
        "bind = $mainMod, J, togglesplit, # dwindle",
        "bind = $mainMod, J, layoutmsg, togglesplit # dwindle",
    ),
    (
        "windowrule = suppressevent maximize, class:.*",
        "windowrule = match:class .*, suppress_event maximize",
    ),
    (
        "windowrule = nofocus,class:^$,title:^$,xwayland:1,floating:1,fullscreen:0,pinned:0",
        "windowrule = match:class ^$, match:title ^$, match:xwayland true, match:float true, match:fullscreen false, match:pin false, no_focus on",
    ),
];

/// Hyprland's default config, Lua or `.conf` (the latter with its pre-0.53
/// lines in their current form, so Hyprland reports no errors).
pub(crate) fn stock(lua: bool) -> String {
    if lua {
        return STOCK_LUA.to_string();
    }
    let mut text = STOCK_CONF.to_string();
    for (old, new) in CONF_UPDATES {
        debug_assert!(text.contains(old), "{old}");
        text = text.replacen(old, new, 1);
    }
    text
}

/// Files the app manages itself: Make It My Config leaves them in place.
const KEEP_IN_HYPR: [&str; 2] = ["hyprlock.conf", "hypridle.conf"];

/// `$XDG_CONFIG_HOME` (or `~/.config`).
pub(crate) fn config_dir() -> Option<PathBuf> {
    crate::desktop::run::config_path("")
}

/// Where backups go: `$XDG_DATA_HOME/hyprland-editor/old-configs`.
pub(crate) fn backups_root() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("hyprland-editor/old-configs"))
}

/// The staging file in `config/hypr`: Lua when a `hyprland.lua` is there.
pub(crate) fn staging(config: &Path) -> PathBuf {
    let hypr = config.join("hypr");
    let lua = hypr.join("hyprland.lua").exists() || hypr.join(format!("{STAGING}.lua")).exists();
    hypr.join(format!("{STAGING}.{}", if lua { "lua" } else { "conf" }))
}

/// Whether `path` is a staging file.
pub(crate) fn is_staging(path: &str) -> bool {
    Path::new(path).file_stem().is_some_and(|s| s == STAGING)
}

/// Make the staging file (Hyprland's default config) unless it exists;
/// return its path.
pub(crate) fn create_staging(config: &Path) -> Result<PathBuf, String> {
    let path = staging(config);
    if path.exists() {
        return Ok(path);
    }
    let text = stock(path.extension().is_some_and(|e| e == "lua"));
    std::fs::create_dir_all(path.parent().unwrap_or(config)).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
    Ok(path)
}

/// What Make It My Config moves aside, relative to `config`: everything in
/// `hypr/` but the staging file and the files the app manages, and every
/// Quickshell config but the ones this app writes.
pub(crate) fn candidates(config: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let list = |dir: &str| -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(config.join(dir))
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    };
    for name in list("hypr") {
        if !is_staging(&name) && !KEEP_IN_HYPR.contains(&name.as_str()) {
            out.push(Path::new("hypr").join(name));
        }
    }
    for name in list("quickshell") {
        if !name.starts_with("hyprland-editor") {
            out.push(Path::new("quickshell").join(name));
        }
    }
    out
}

/// A new, empty backup folder under `root` named after `stamp`.
fn new_backup(root: &Path, stamp: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    for n in 0..100 {
        let dir = if n == 0 {
            root.join(stamp)
        } else {
            root.join(format!("{stamp}-{n}"))
        };
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("Too many backups with the same time stamp".into())
}

/// Move `from` to `to`, making `to`'s folder.
fn shift(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::rename(from, to)
        .map_err(|e| format!("Cannot move {} to {}: {e}", from.display(), to.display()))
}

/// Move the old configs into a new backup under `root` and make `staging`
/// the main config (`hypr/hyprland.lua` or `.conf`). On any failure, what
/// already moved is put back. Returns the backup folder.
pub(crate) fn make_mine(
    config: &Path,
    staging: &Path,
    root: &Path,
    stamp: &str,
) -> Result<PathBuf, String> {
    if !staging.exists() {
        return Err(format!("{} is missing", staging.display()));
    }
    let main = config.join("hypr").join(format!(
        "hyprland.{}",
        staging
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("conf")
    ));
    let backup = new_backup(root, stamp)?;
    let mut moved: Vec<PathBuf> = vec![];
    let undo = |moved: &[PathBuf]| {
        for rel in moved.iter().rev() {
            let _ = std::fs::rename(backup.join(rel), config.join(rel));
        }
    };
    for rel in candidates(config) {
        if let Err(e) = shift(&config.join(&rel), &backup.join(&rel)) {
            undo(&moved);
            let _ = std::fs::remove_dir_all(&backup);
            return Err(e);
        }
        moved.push(rel);
    }
    let manifest: String = moved.iter().map(|p| format!("{}\n", p.display())).collect();
    let finish = std::fs::write(backup.join(MANIFEST), manifest)
        .map_err(|e| e.to_string())
        .and_then(|()| shift(staging, &main));
    if let Err(e) = finish {
        undo(&moved);
        let _ = std::fs::remove_dir_all(&backup);
        return Err(e);
    }
    Ok(backup)
}

/// The newest backup under `root`, if any.
pub(crate) fn latest_backup(root: &Path) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join(MANIFEST).exists())
        .collect();
    dirs.sort();
    dirs.pop()
}

/// Put a backup's files back and turn the main config made from scratch
/// into the staging file again (to keep designing). Refuses, moving
/// nothing, when a file would be overwritten. Returns the staging path.
pub(crate) fn restore(config: &Path, backup: &Path) -> Result<PathBuf, String> {
    let manifest = std::fs::read_to_string(backup.join(MANIFEST))
        .map_err(|e| format!("Not a backup made by this app: {e}"))?;
    let moved: Vec<PathBuf> = manifest
        .lines()
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .collect();
    // The main config made from scratch (the old ones are in the backup).
    let hypr = config.join("hypr");
    let made = ["lua", "conf"]
        .into_iter()
        .map(|ext| {
            (
                hypr.join(format!("hyprland.{ext}")),
                hypr.join(format!("{STAGING}.{ext}")),
            )
        })
        .find(|(main, _)| main.exists());
    if let Some((_, s)) = &made {
        if s.exists() {
            return Err(format!("{} exists; move it away first", s.display()));
        }
    }
    let freed = made.as_ref().map(|(main, _)| main.clone());
    if let Some(rel) = moved
        .iter()
        .find(|rel| config.join(rel).exists() && Some(config.join(rel)) != freed)
    {
        return Err(format!(
            "{} exists; move it away first",
            config.join(rel).display()
        ));
    }
    if let Some((main, s)) = &made {
        shift(main, s)?;
    }
    for rel in &moved {
        shift(&backup.join(rel), &config.join(rel))?;
    }
    std::fs::remove_dir_all(backup).map_err(|e| e.to_string())?;
    Ok(made.map_or_else(|| staging(config), |(_, s)| s))
}

/// Delete a backup folder for good (only one under `root`).
pub(crate) fn delete_backup(root: &Path, backup: &Path) -> Result<(), String> {
    if backup.parent() != Some(root) || !backup.join(MANIFEST).exists() {
        return Err("Not a backup made by this app".into());
    }
    std::fs::remove_dir_all(backup).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tree(root: &Path, files: &[&str]) {
        for f in files {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, f).unwrap();
        }
    }
    #[test]
    fn the_conf_base_has_no_old_lines() {
        let text = stock(false);
        for (old, _) in CONF_UPDATES {
            assert!(!text.contains(old), "{old}");
        }
        assert!(text.contains("layoutmsg, togglesplit"));
        assert!(!text.contains("pseudotile = true"));
        assert_eq!(stock(true), STOCK_LUA);
    }
    #[test]
    fn staging_follows_the_config_language() {
        let dir = crate::test_support::TempDir::new("scratch-lang");
        let config = dir.path();
        assert!(staging(config).ends_with("hypr/hyprland-editor-scratch.conf"));
        tree(config, &["hypr/hyprland.lua"]);
        let made = create_staging(config).unwrap();
        assert!(made.ends_with("hypr/hyprland-editor-scratch.lua"));
        assert!(std::fs::read_to_string(&made).unwrap().contains("hl."));
        // A second start keeps what was designed.
        std::fs::write(&made, "-- mine").unwrap();
        assert_eq!(create_staging(config).unwrap(), made);
        assert_eq!(std::fs::read_to_string(&made).unwrap(), "-- mine");
        assert!(is_staging(&made.display().to_string()));
    }
    #[test]
    fn make_mine_moves_old_configs_aside_and_restore_puts_them_back() {
        let dir = crate::test_support::TempDir::new("scratch-mine");
        let config = dir.path().join("config");
        let root = dir.path().join("backups");
        tree(
            &config,
            &[
                "hypr/hyprland.lua",
                "hypr/scheme/current.conf",
                "hypr/hyprlock.conf",
                "quickshell/caelestia/shell.qml",
                "quickshell/hyprland-editor/shell.qml",
                "waybar/config",
            ],
        );
        let staging = create_staging(&config).unwrap();
        std::fs::write(&staging, "-- new").unwrap();
        assert_eq!(
            candidates(&config),
            ["hypr/hyprland.lua", "hypr/scheme", "quickshell/caelestia"].map(PathBuf::from)
        );
        let backup = make_mine(&config, &staging, &root, "2026-12-03-1200").unwrap();
        assert_eq!(
            std::fs::read_to_string(config.join("hypr/hyprland.lua")).unwrap(),
            "-- new"
        );
        assert!(!staging.exists() && !config.join("hypr/scheme").exists());
        assert!(
            config.join("hypr/hyprlock.conf").exists(),
            "managed by the app"
        );
        assert!(config.join("quickshell/hyprland-editor/shell.qml").exists());
        assert!(
            config.join("waybar/config").exists(),
            "outside hypr and quickshell"
        );
        assert_eq!(
            std::fs::read_to_string(backup.join("hypr/hyprland.lua")).unwrap(),
            "hypr/hyprland.lua"
        );
        assert!(backup.join("quickshell/caelestia/shell.qml").exists());
        assert_eq!(latest_backup(&root), Some(backup.clone()));
        // Restore: the old files return; the new config becomes the staging file.
        let back = restore(&config, &backup).unwrap();
        assert_eq!(back, staging);
        assert_eq!(std::fs::read_to_string(&staging).unwrap(), "-- new");
        assert_eq!(
            std::fs::read_to_string(config.join("hypr/hyprland.lua")).unwrap(),
            "hypr/hyprland.lua"
        );
        assert!(config.join("hypr/scheme/current.conf").exists());
        assert!(config.join("quickshell/caelestia/shell.qml").exists());
        assert_eq!(latest_backup(&root), None);
        // Again, then delete the backup for good.
        let backup = make_mine(&config, &staging, &root, "2026-12-03-1200").unwrap();
        assert!(delete_backup(&root, &config).is_err(), "only backups");
        delete_backup(&root, &backup).unwrap();
        assert!(!backup.exists() && config.join("hypr/hyprland.lua").exists());
    }
    #[test]
    fn restore_refuses_to_overwrite() {
        let dir = crate::test_support::TempDir::new("scratch-refuse");
        let config = dir.path().join("config");
        let root = dir.path().join("backups");
        tree(&config, &["hypr/hyprland.conf", "hypr/extra.conf"]);
        let staging = create_staging(&config).unwrap();
        let backup = make_mine(&config, &staging, &root, "s").unwrap();
        std::fs::write(config.join("hypr/extra.conf"), "new").unwrap();
        assert!(restore(&config, &backup)
            .unwrap_err()
            .contains("extra.conf"));
        assert!(config.join("hypr/hyprland.conf").exists(), "nothing moved");
        assert!(backup.join("hypr/hyprland.conf").exists());
    }
}
