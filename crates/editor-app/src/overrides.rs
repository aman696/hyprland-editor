//! Overrides mode for configs built by code (such as Caelestia's): edits go to
//! one file this app owns, loaded last by a single line in the main config,
//! so the generated or shared files are never rewritten.
use std::{
    fs::OpenOptions,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

/// The module name the hook loads; the file is `<config dir>/hyprland-editor.lua`.
pub(super) const MODULE: &str = "hyprland-editor";
const HEADER: &str = "-- Managed by Hyprland Editor. Loaded last by your hyprland.lua, so these\n-- settings override the rest of your config. Remove the require line there to\n-- turn them off.\n";

/// The overrides file beside a main Lua config.
pub(super) fn path_for(root: &Path) -> Option<PathBuf> {
    (root.extension()? == "lua").then(|| root.with_file_name(format!("{MODULE}.lua")))
}

/// Whether the main config already loads the overrides file.
pub(super) fn has_hook(content: &str) -> bool {
    content.lines().any(|line| {
        let code = line.split("--").next().unwrap_or("").replace(' ', "");
        code.contains(&format!("require(\"{MODULE}\")"))
            || code.contains(&format!("require('{MODULE}')"))
    })
}

/// The main config with the hook appended as its last statement.
pub(super) fn with_hook(content: &str) -> String {
    let mut out = content.to_owned();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&format!(
        "\n-- Hyprland Editor overrides: loaded last so they win\nrequire(\"{MODULE}\")\n"
    ));
    out
}

/// Create the overrides file if missing; an existing one is left as it is.
pub(super) fn ensure_file(path: &Path) -> Result<(), String> {
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
    {
        Ok(mut file) => file
            .write_all(HEADER.as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(|e| format!("Cannot write {}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
            if meta.is_file() {
                Ok(())
            } else {
                Err(format!(
                    "{} exists but is not a regular file.",
                    path.display()
                ))
            }
        }
        Err(e) => Err(format!("Cannot create {}: {e}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hook_detection_insertion_and_file_creation() {
        assert_eq!(
            path_for(Path::new("/h/.config/hypr/hyprland.lua")).unwrap(),
            Path::new("/h/.config/hypr/hyprland-editor.lua")
        );
        assert!(path_for(Path::new("/h/hyprland.conf")).is_none());
        let caelestia = "require(\"hyprland.keybinds\")\n-- HyprMod managed settings\nrequire(\"hyprland-gui\")";
        assert!(!has_hook(caelestia));
        assert!(!has_hook("-- require(\"hyprland-editor\")\n"));
        let hooked = with_hook(caelestia);
        assert!(
            hooked.starts_with(caelestia) && hooked.ends_with("require(\"hyprland-editor\")\n")
        );
        assert!(has_hook(&hooked));
        assert!(has_hook("require 'x'\nrequire( 'hyprland-editor' )\n"));
        // The hook parses as Lua and does not disturb a static import.
        let parsed = hyprland_editor_core::lua::parse(
            &with_hook("hl.config({general={border_size=2}})"),
            hyprland_editor_core::BASELINE,
            &hyprland_editor_core::catalogue(),
        )
        .unwrap();
        assert_eq!(parsed.draft.values.len(), 1);

        let dir = std::env::temp_dir().join(format!("hye-overrides-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("hyprland-editor.lua");
        ensure_file(&file).unwrap();
        let first = std::fs::read_to_string(&file).unwrap();
        assert!(first.starts_with("-- Managed by Hyprland Editor"));
        // A fresh overrides file imports cleanly with nothing in it.
        let parsed = hyprland_editor_core::lua::parse(
            &first,
            hyprland_editor_core::BASELINE,
            &hyprland_editor_core::catalogue(),
        )
        .unwrap();
        assert!(parsed.diagnostics.is_empty() && !parsed.opaque_effects);
        std::fs::write(&file, "hl.config({})\n").unwrap();
        ensure_file(&file).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "hl.config({})\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
