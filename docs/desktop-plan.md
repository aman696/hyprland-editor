# Desktop plan: one app for the whole Hyprland desktop

Owner request (2026-11-29 ~13:00 UTC): Hyprland itself is only the compositor; the bar, launcher, notifications, wallpaper, lock/idle and power menu are separate programs. The app should cover them too: pick a major tool for each part, see an in-app preview whether or not it is installed, try/apply it on the real desktop when it is installed (otherwise say which package to install), and offer a "design your own" option where visual edits turn into config/code. Nothing Caelestia-specific (the owner will remove Caelestia).

## Navigation

The header ViewSwitcher can't hold 11+ entries. Replaced by a Hyprland | Desktop switch with section chips under the header (a sidebar was tried and rejected by the owner), grouped:

- **Hyprland:** Overview · Appearance · Animations · Layout · Input
- **Desktop:** Bar · Launcher · Notifications · Wallpaper · Lock & Idle · Power Menu

Keep the existing `adw::ViewStack` as the content (review.rs and tests switch it by child name). Search (All Settings), Live and Apply stay in the header. Lock Screen moves under Lock & Idle.

## Every Desktop section

1. **Tool picker:** the major tools for that part, each marked *Installed* / *Not installed* (binary in `PATH`). Missing → install command per distro (pacman, apt, dnf, zypper, nix; detect via `/etc/os-release`). Preview still works.
2. **Designer:** the tool's options as rows (same row style as `pages.rs`), plus a visual editor where it fits (Bar: drag modules between left / centre / right zones).
3. **In-app preview:** a drawn mock (cairo, like `settings_preview.rs`) that follows the form. Works without the tool. Label it "Preview".
4. **Try** (installed only): run the real program with a temporary config (in `$XDG_RUNTIME_DIR`); Stop, leaving the section or closing the app kills it and restarts the user's own instance if one was running.
5. **Apply** (installed only): write the tool's real config through `replace::Target` (backup, Undo toast), restart the tool, optionally add `exec-once` autostart to the Hyprland draft.

Shared code: `desktop/tools.rs` (detection, install hints), `desktop/run.rs` (Try/Apply/restart), one module per section.

## Status

- Phase 0 done. Navigation (owner 2026-11-29 ~13:20 UTC: the sidebar looked hideous; follow general UI rules, not GNOME's): a row under the header with a Hyprland | Desktop switch and that group's sections as chips (`main::navigation`, `select_section`, `Nav` remembers each group's last section). Own dark theme in `theme.rs` (redefined libadwaita colours, cards with shadows, chip and switch styles; GTK4 toggle buttons are `button` CSS nodes). Header Live/Apply are hidden on Desktop sections and Live/title when narrow. `desktop.rs` (`SECTIONS`, `tools_group`, `show`), `desktop/tools.rs` (PATH detection, `/etc/os-release` → install command), `desktop/run.rs` (trials in `$XDG_RUNTIME_DIR/hyprland-editor/<tool>/`, pause/restore the user's instance by `/proc/*/comm` incl. Nix `.x-wrapped`, `stop_all` on window destroy, `restart`, `write_config` with backup; lockscreen saves through it).
- Phase 1 done (first cut): `desktop/waybar.rs` (JSONC reader keeping unknown keys, `Style` → `style.css` with its values in a first-line marker, cairo preview) and `desktop/bar_page.rs` (Programs, Preview, Try toggle that follows edits via SIGUSR2, Apply writing config + style.css with backups, Undo toast, reload; Bar, Look, Left/Centre/Right module rows with arrows/remove/Add Module, Module Options formats). Not done: drag and drop between zones, `exec-once = waybar` autostart in the Hyprland draft, custom modules (phase 6), multiple bars (only the first bar of an array is edited; the others are written back unchanged).
- Next: phase 2 (wallpaper, hypridle).

## Phases

0. **Groundwork:** sidebar navigation, tool detection, install hints, shared Try/Apply/backup/restart.
1. **Bar (Waybar):** module layout zones, position (top/bottom/left/right), height, margins, colours, font, rounding, per-module options (clock format, workspaces, battery, network, audio, tray). Generates `~/.config/waybar/config.jsonc` + `style.css`. Import an existing Waybar config when it is plain JSON(C).
2. **Wallpaper (hyprpaper, swww) and Idle (hypridle):** hyprlang like hyprlock; reuse `hyprlock.rs`'s block reader.
3. **Launcher (fuzzel, rofi, wofi):** preview of the open launcher (search box + list).
4. **Notifications (mako, swaync):** preview popup, "Send test notification" (`notify-send`).
5. **Power menu (wlogout):** button grid preview, layout + style.
6. **Design your own:** custom Waybar modules (script + format + interval) first. A free-form designer generating eww/ags code is a much larger project: judge after Waybar.

Verify each phase like the rest of the app (fmt, clippy, tests, GUI smoke test under Xvfb) and add each section to the ui-review tour in `review.rs`.
