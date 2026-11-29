# Desktop plan: design a whole Hyprland desktop

Owner direction (2026-11-29): Hyprland is only the compositor. The bar, launcher, notifications, wallpaper, lock/idle and power menu are separate programs, and writing their dotfiles is the easy part. The point of this app is **designing**: see a change, try it on the real desktop, undo it, keep it. Revised ~13:40 UTC: build it around **one shared theme** so the whole desktop matches by default, while each part can still have **its own design** (a different layout or style, or its own colours where wanted). Nothing Caelestia-specific. UI follows general UI rules and the app's own dark theme, not GNOME's HIG.

## The model: Theme → Designs → Overrides

1. **Theme** (shared, one per desktop design): the tokens every part reads.
   - Colours: background, surface, text, muted text, accent, accent text, urgent, success, border.
   - Shape: corner radius, border width, gaps/padding scale, opacity/blur.
   - Type: font family, base size, weight.
   - Starting points: built-in palettes (dark/light variants) and "from wallpaper" (extract colours from an image; later).
2. **Design per part** (chosen per section): a named layout/style preset that *uses* the theme tokens. Examples:
   - Bar: *Full width*, *Floating* (margins + rounded), *Pills* (each module its own rounded chip), *Island* (centre-only), *Vertical*.
   - Launcher: *Centred box*, *Full-height side panel*, *Minimal line*.
   - Notifications: *Card*, *Compact*, *Edge strip*.
   - Lock screen: *Clock centre*, *Split*, *Minimal*.
   - Power menu: *Grid*, *Row*, *Full-screen*.
   - Hyprland: borders, gaps, rounding and shadows follow the theme too (border = accent, etc.).
   A design is data (which modules/elements, where, sizes), not hard-coded per tool, so one design can be written for different programs where it makes sense.
3. **Overrides per part**: any token can be overridden for one part only ("the bar uses a darker background"; "the lock screen uses a different font"). The UI shows inherited values as "From theme" with a reset button, and overridden ones as changed.

Resolution order for a value in a part: part override → design default → theme token.

### Desktop design file

The whole thing saves as one file (`*.hyedesign`, JSON): theme tokens, the chosen design and overrides per part, and which program each part uses. Save, open, duplicate, and switch between saved designs (A/B compare). Sharing a design = sharing this file. Applying it writes each program's real config (with backups, Undo) and reloads them.

## Navigation

Under the header: **Hyprland | Desktop** switch with that group's sections as chips (done). Add a **Theme** chip at the front of the Desktop group: the shared tokens with a whole-desktop preview (bar + windows + a notification + launcher drawn together).

- **Hyprland:** Overview · Appearance · Animations · Layout · Input
- **Desktop:** Theme · Bar · Launcher · Notifications · Wallpaper · Lock & Idle · Power Menu

## Every Desktop section

1. **Program:** one primary tool per section first (Waybar, fuzzel, mako, hyprpaper + hypridle, hyprlock, wlogout); others (rofi, wofi, swaync, swww) later. Installed / not installed, install command per distro (done).
2. **Design picker:** cards with a small drawn thumbnail per design preset, in the current theme.
3. **Details:** the design's options, plus the theme tokens it uses with "From theme" / override.
4. **Preview:** drawn in-app (cairo), follows the form, works without the program.
5. **Try:** the real program with a temporary config; follows edits; Stop/leave/close restores the user's own instance (done in `desktop/run.rs`).
6. **Apply:** writes the real config with backup and Undo, restarts the program (done for Waybar).

## Status

- Phase 0 done. Navigation (owner 2026-11-29 ~13:20 UTC: the sidebar looked hideous; follow general UI rules, not GNOME's): a row under the header with a Hyprland | Desktop switch and that group's sections as chips (`main::navigation`, `select_section`, `Nav` remembers each group's last section). Own dark theme in `theme.rs` (redefined libadwaita colours, cards with shadows, chip and switch styles; GTK4 toggle buttons are `button` CSS nodes; loaded above user priority so a user's `gtk-4.0/gtk.css` can't recolour the app). Header Live/Apply are hidden on Desktop sections and Live/title when narrow. `desktop.rs` (`SECTIONS`, `tools_group`, `show`), `desktop/tools.rs` (PATH detection, `/etc/os-release` → install command), `desktop/run.rs` (trials in `$XDG_RUNTIME_DIR/hyprland-editor/<tool>/`, pause/restore the user's instance by `/proc/*/comm` incl. Nix `.x-wrapped`, `stop_all` on window destroy, `restart`, `write_config` with backup; lockscreen saves through it).
- Phase 1 first cut done: `desktop/waybar.rs` (JSONC reader keeping unknown keys and extra bars, `Style` → `style.css` with its values in a first-line marker, cairo preview) and `desktop/bar_page.rs` (Programs, Preview, Try toggle that follows edits via SIGUSR2, Apply writing config + style.css with backups, Undo toast, reload; Bar, Look, Left/Centre/Right module rows, Module Options). Its own `Style` colours become theme tokens + bar overrides in phase A.
- Nothing has run against a real Hyprland/Waybar yet; the owner's first run decides fixes.

## Phases (new order)

- **A. Theme core:** `desktop/theme.rs` (tokens, built-in palettes, resolution theme → design → override, `.hyedesign` load/save), Theme chip with whole-desktop preview. Move the Bar's `Style` onto tokens + overrides. Hyprland Appearance can "Use theme" (border colours, rounding, gaps from tokens into the draft).
- **B. Bar designs:** design presets (Full width, Floating, Pills, Island, Vertical) as thumbnails; CSS generated per design from tokens. Drag and drop modules; custom modules (script + format + interval); optional `exec-once = waybar`.
- **C. Lock & Idle:** hyprlock designs from tokens (reuses `hyprlock.rs`), hypridle timeouts.
- **D. Launcher (fuzzel):** designs, INI from tokens, preview of the open launcher.
- **E. Notifications (mako):** designs, config from tokens, "Send test notification".
- **F. Wallpaper (hyprpaper):** per-monitor image, "theme from wallpaper" colour extraction.
- **G. Power menu (wlogout):** designs, layout + CSS from tokens.
- **H. Saved designs:** switch/compare/duplicate designs, apply a whole design at once.
- Later: second tools (rofi, swaync, swww), free-form eww/ags designer (a separate, much larger project).

Verify each phase like the rest of the app (fmt, clippy, tests, GUI smoke test under Xvfb) and add each section to the ui-review tour in `review.rs`.
