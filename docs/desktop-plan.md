# Desktop plan: design a whole Hyprland desktop

Owner direction (2026-11-29): Hyprland is only the compositor. The bar, launcher, notifications, wallpaper, lock/idle and power menu are separate programs, and writing their dotfiles is the easy part. The point of this app is **designing**: see a change, try it on the real desktop, undo it, keep it. Revised ~13:40 UTC: build it around **one shared theme** so the whole desktop matches by default, while each part can still have **its own design** (a different layout or style, or its own colours where wanted). Nothing Caelestia-specific. UI follows general UI rules and the app's own dark theme, not GNOME's HIG.

## Program choices (owner, 2026-11-29 ~14:00 UTC)

The owner picked these for their own desktop; other programs come later.

| Part | Program | Notes |
|---|---|---|
| Bar, panels, widgets, custom designs | **Quickshell** (QML, Qt 6) | Most capable; presets and the custom canvas generate QML. The Waybar designer already built stays as a secondary target. |
| Launcher | **rofi** (Wayland upstream since 2.0) | `.rasi` themes allow real layout variety (centred, side panel, grid, minimal line). |
| Notifications | **SwayNotificationCenter** (swaync) | JSON config + GTK CSS; popups and the control-centre panel both designed. |
| Wallpaper | **swww / awww** | Transitions; check the current name/status (swww was reportedly renamed or forked to awww) before building, support both binaries. |
| Lock | **hyprlock** | Already started (`lockscreen.rs`). |
| Idle | **hypridle** | hyprlang like hyprlock. |
| Power menu | **wleave** | GTK4 fork of wlogout, same CSS/layout model. |
| Colours from wallpaper | matugen | Feeds the shared theme. |

Later: Waybar (built), ironbar, eww, fuzzel, mako, dunst, hyprpaper, wlogout.

**RAM (clarified by the owner):** "lightweight" means **this editor app** must stay light (no daemon, nothing left running after closing, previews only while visible, no big caches). The desktop the user designs may be as rich as they want; the app then shows an **approximate RAM figure** for each part and for the whole design, including the cost of effects (blur, shadows, animations). Installed programs: measured from the running trial (`/proc/<pid>/status` VmRSS). Not installed: an estimate from a table of baseline + per-effect costs that is calibrated against real measurements on the owner's machine and shown as "about N MB".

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
   A design is data (which modules/elements, where, sizes), not hard-coded per tool, so one design can be written for different programs where it makes sense. Besides presets, the user can build a custom design (see below).
3. **Overrides per part**: any token can be overridden for one part only ("the bar uses a darker background"; "the lock screen uses a different font"). The UI shows inherited values as "From theme" with a reset button, and overridden ones as changed.

Resolution order for a value in a part: part override → design default → theme token.

### Desktop design file

The whole thing saves as one file (`*.hyedesign`, JSON): theme tokens, the chosen design and overrides per part, and which program each part uses. Save, open, duplicate, and switch between saved designs (A/B compare). Sharing a design = sharing this file. Applying it writes each program's real config (with backups, Undo) and reloads them.

## Navigation

Under the header: **Hyprland | Desktop** switch with that group's sections as chips (done). Add a **Theme** chip at the front of the Desktop group: the shared tokens with a whole-desktop preview (bar + windows + a notification + launcher drawn together).

- **Hyprland:** Overview · Appearance · Animations · Layout · Input
- **Desktop:** Theme · Bar · Launcher · Notifications · Wallpaper · Lock & Idle · Power Menu

## Every Desktop section

1. **Program:** the owner's picks first (Quickshell, rofi, swaync, swww/awww, hyprlock + hypridle, wleave); others later. Installed / not installed, install command per distro (done).
2. **Design picker:** cards with a small drawn thumbnail per design preset, in the current theme.
3. **Details:** the design's options, plus the theme tokens it uses with "From theme" / override.
4. **Preview:** drawn in-app (cairo), follows the form, works without the program.
5. **Try:** the real program with a temporary config; follows edits; Stop/leave/close restores the user's own instance (done in `desktop/run.rs`).
6. **Apply:** writes the real config with backup and Undo, restarts the program (done for Waybar).

## Custom designs (design your own)

Owner request (2026-11-29): besides picking presets, the user can **design their own** parts visually, and the app turns the design into config/code. The **editor app** must stay lightweight; generated designs show their approximate RAM (see Program choices).

- **Canvas:** a surface (bar, side panel, corner widget, overlay such as a dashboard or OSD) where the user places elements: text, clock, workspaces, buttons, icons/images, progress bars/sliders, shapes, groups (row/column). Drag to place, handles to size, snapping, the theme's tokens by default with per-element overrides (same Theme → Design → Override model).
- **Data:** each element binds to a source: time, battery, volume, brightness, network, workspaces/active window (Hyprland socket events), or a user command with an interval. Clicks/scroll bind to actions (dispatchers, commands).
- **Output:** **Quickshell** (QML) for bars, panels, dashboards, OSDs and widgets: one Quickshell process for the whole design. Waybar stays available for simple bars (already built).
- **Lightweight rules for generated code:** event-driven over polling (`deflisten` on Hyprland's event socket instead of running `hyprctl` every second); polling intervals no shorter than needed (clock 1 s only when it shows seconds, otherwise 30–60 s; battery/network 10–30 s); no shell spawned per tick where a file read works (`/sys/class/power_supply`, `/proc`); one daemon for all custom widgets, never one process per widget; images resized to their shown size; blur/shadows optional and off by default on low-end machines.
- **RAM shown, not hidden:** Try shows the trial's memory and CPU (from `/proc/<pid>/status` VmRSS and `/proc/<pid>/stat`), compared with what it replaces; without the program installed, an approximate figure from the calibrated estimate table. Each effect toggle shows its approximate cost. The design file records the last measurement.
- **The app itself:** it is not a daemon. Nothing of it keeps running after closing (trials are stopped, `run::stop_all`); previews are drawn only while visible; the GUI keeps no image caches beyond the visible page.

## Status

- Phase 0 done. Navigation (owner 2026-11-29 ~13:20 UTC: the sidebar looked hideous; follow general UI rules, not GNOME's): a row under the header with a Hyprland | Desktop switch and that group's sections as chips (`main::navigation`, `select_section`, `Nav` remembers each group's last section). Own dark theme in `theme.rs` (redefined libadwaita colours, cards with shadows, chip and switch styles; GTK4 toggle buttons are `button` CSS nodes; loaded above user priority so a user's `gtk-4.0/gtk.css` can't recolour the app). Header Live/Apply are hidden on Desktop sections and Live/title when narrow. `desktop.rs` (`SECTIONS`, `tools_group`, `show`), `desktop/tools.rs` (PATH detection, `/etc/os-release` → install command), `desktop/run.rs` (trials in `$XDG_RUNTIME_DIR/hyprland-editor/<tool>/`, pause/restore the user's instance by `/proc/*/comm` incl. Nix `.x-wrapped`, `stop_all` on window destroy, `restart`, `write_config` with backup; lockscreen saves through it).
- Phase 1 first cut done: `desktop/waybar.rs` (JSONC reader keeping unknown keys and extra bars, `Style` → `style.css` with its values in a first-line marker, cairo preview) and `desktop/bar_page.rs` (Programs, Preview, Try toggle that follows edits via SIGUSR2, Apply writing config + style.css with backups, Undo toast, reload; Bar, Look, Left/Centre/Right module rows, Module Options). Its own `Style` colours become theme tokens + bar overrides in phase A.
- Phase A first cut done (2026-11-29 ~17:50 UTC): `desktop/theme.rs` (Tokens: 9 colours, radius, border width, gap, padding, opacity, blur, font, size, weight; six original palettes Night/Ember/Forest/Slate dark, Paper/Sand light; bar presets as token defaults; `Design` with per-part `program`/`design`/`overrides`/`options`; `resolve` = override → design → theme; `.hyedesign` JSON format 1, atomic save, refuses newer formats). The current design lives in `$XDG_CONFIG_HOME/hyprland-editor/desktop.hyedesign`, saved 600 ms after edits and on window close; an unreadable file is never overwritten. `desktop/token_rows.rs`: one row per token; part rows say "From theme" / "Changed for this part" with a reset button. `desktop/theme_page.rs`: Theme chip (first in Desktop): name, file (Open…/Save As…), whole-desktop preview (bar, two tiled windows with Hyprland borders/gaps, a notification, the launcher), palette cards, token groups. Bar: its Look rows are now `bar` overrides; `Style::from_tokens` builds style.css; a style.css written by the old designer is adopted as bar overrides once (only when the design has no bar part yet). Hyprland Appearance has "Match the Desktop Theme" → Use Theme (active/inactive border, border size, gaps in = gap/2, gaps out = gap, rounding into the draft). Tests: `desktop::theme::tests`, `theme_page::tests`, `waybar::tests`, `pages::tests::the_desktop_theme_…`, GUI `test_desktop` (palette, theme token, bar override + reset). Tour: `01f0-theme.png`.
- Still open in A: "from wallpaper" palettes (phase F, matugen).
- Phase B first cut done (2026-11-29 ~18:00 UTC): `desktop/quickshell.rs` generates one `shell.qml` (Quickshell 0.3.0 API, checked in its source: `PanelWindow` per screen via `Variants`, `Hyprland.workspaces`/`activeToplevel`, `SystemClock` (minute precision unless the format has seconds), `UPower.displayDevice`, `Pipewire.defaultAudioSink` + `PwObjectTracker`, `Networking.devices`, `SystemTray.items` + `IconImage`). It uses the same layout model as Waybar (`waybar::Bar`: position, size, margins, left/centre/right modules); unsupported modules (cpu, memory, temperature, backlight, idle inhibitor, submap, custom) are left out and listed on the page. Verified: qmllint 6.11 clean except its known PanelWindow/margins false positives, and Quickshell 0.3.0 under headless sway reports "Configuration Loaded" for full, pills, island and vertical (see the handoff for how). Bar page: "Draw the Bar With" Quickshell (default) or Waybar; Design cards (Full Width, Floating, Pills, Island, Vertical) drawn with the current bar and theme; picking one sets `parts.bar.design` and its layout (Island moves every module to the centre; switching vertical swaps height/width). The Quickshell layout is stored in the design file (`parts.bar.options.layout`). Try runs `quickshell -p <trial dir>` (Quickshell reloads on file change); Apply writes `~/.config/quickshell/hyprland-editor/shell.qml` (backup, Undo) and restarts only instances whose command line names that directory. Waybar CSS and preview also render Pills and Island. Trials now restore the user's own instances with their original command lines (`/proc/<pid>/cmdline`), and `qs` counts as Quickshell. Try shows the trial's measured memory (VmRSS, every 2 s while shown).
- B, second cut: Quickshell CPU, memory and temperature modules (`FileView` on `/proc/stat`, `/proc/meminfo`, `/sys/class/thermal/thermal_zone<N>/temp`, one 5 s `Timer`, no processes); "Start With Hyprland" shows the `exec-once` and Lua `hl.on("hyprland.start", …)` lines with copy buttons (paths quoted when needed). Loaded under headless sway without errors.
- Still open in B: drag-and-drop module placement (arrows today), backlight and custom-command modules for Quickshell, adding the start line to the Hyprland draft directly, RAM estimates when the program is not installed (needs calibration on the owner's machine).
- Phase C first cut done (2026-11-29 ~18:25 UTC): `desktop/lock_design.rs`: Clock Centre, Split and Minimal hyprlock.conf designs from the `lock` part's tokens (screenshot background only when the theme's blur is on, else a solid colour; date label via `cmd[update:60000] date`, once a minute), and Match Theme (recolours background, every input field and label, sets the font, rounding and outline; positions and texts stay). Lock & Idle page: Design cards (drawn thumbnails) and Match Theme; both only change the in-memory config, Save writes it with a backup. `desktop/idle.rs`: When Idle group (dim, lock, screen off, suspend in minutes, 0 = off), each a `listener` found by its command and edited in place (other listeners and comments stay); missing file → hypridle's example steps (150/300/330/1800 s); screen off uses `hyprctl eval 'hl.dispatch(hl.dsp.dpms({ action = "off" }))'` when `hypr/hyprland.lua` exists, else `hyprctl dispatch dpms off`. Save writes hypridle.conf (backup) and restarts hypridle. Options checked against hyprlock 0.9.7 and hypridle 0.1.7 source. The idle group also shows under the lock screen's start screen when there is no hyprlock.conf yet. Not yet verified: the Lua dpms form is from the repo's Lua dispatcher data, not tried on a live Lua Hyprland.
- Phase D first cut done (2026-11-29 ~18:10 UTC): `desktop/rofi.rs` generates `.rasi` themes from the `launcher` part's tokens: Centred Box, Side Panel (full height, left), Grid (5×3, 48 px icons), Minimal Line (top, search and results side by side); `select_theme` replaces or adds the `@theme` line of `config.rasi`. `desktop/launcher_page.rs`: rofi first in Programs, design cards, preview, Try (`rofi -show drun -theme <trial>`), Apply (writes `~/.config/rofi/hyprland-editor.rasi` and selects it in `config.rasi`, both backed up, Undo), Look rows as launcher overrides. All four themes parse in rofi 2.0.0 (`rofi -theme <file> -dump-theme` under Xvfb; a broken file warns, so the check works). Sample dump: `HYE_RASI_OUT=<dir> cargo test -p hyprland-editor --bin hyprland-editor dump_rasi -- --ignored`.
- Phase E first cut done (2026-11-29 ~18:25 UTC): `desktop/swaync.rs`: Card, Compact and Banner designs; `style.css` from the `notifications` part's tokens using swaync 0.12.6's selectors (`.notification-row .notification-background .notification`, `.summary`, `.body`, `.time`, `.notification-action`, `.close-button`, `.control-center`; user CSS sits over swaync's own, so only these are written); `config.json` gets `positionX`, `positionY`, `notification-window-width` merged in, every other key kept (comments are dropped). `desktop/notifications_page.rs`: swaync first, design cards, preview, Try (temporary `swaync -c -s` with the trial files, the user's paused, a `notify-send` test after 0.8 s; edits rewrite the trial files and run `swaync-client -R` and `-rs`), a test-notification button, Apply (both files backed up, Undo, reload), Look rows as overrides. Not run against a real swaync.
- Phase F first cut done (2026-11-29 ~18:30 UTC): swww is now **awww** (0.12.1, codeberg.org/LGFae/awww; nixpkgs' `swww` is an alias for it): binaries `awww` / `awww-daemon`; the old `swww` binary is still used when it is the one installed. `desktop/wallpaper_page.rs`: image (file chooser; decoded once at 960×540 for the preview), Size (`--resize` crop/fit/stretch/no), Transition (`--transition-type`, all 14 names), Transition Time, Fill Colour (`--fill-color rrggbbff`), drawn preview, Set Wallpaper (starts the daemon if needed, then `awww img …`); options stored in `parts.wallpaper.options`. The daemon restores the last image itself, so the page tells the user to add `exec-once = awww-daemon`. Not yet: per-monitor images (`--outputs`), "theme from wallpaper" (matugen), Arch package name `awww` unverified.
- Phase G first cut done (2026-11-29 ~18:35 UTC): `desktop/wleave.rs` (wleave 0.7.0: `layout.json` kebab-case keys `buttons-per-row`, `margin`, `margin-top/bottom`, `column-spacing`, `row-spacing`, `close-on-lost-focus`, `buttons[{label, action, text, keybind, icon?}]`; GTK4 CSS `window`, `button`, `button label.action-name`, `button label.keybind`, `button#<label>`): Grid, Row and Full Screen designs; buttons lock (`loginctl lock-session`), log out (`hyprctl dispatch exit`, or `hyprctl eval 'hl.dispatch(hl.dsp.exit())'` with a Lua config), suspend, hibernate, restart, shut down; icons only when wleave's installed icon folder is found. `desktop/power_page.rs`: wleave first, design cards, button switches (`parts.power.options.buttons`, wleave's order), preview, Try (`wleave -l <trial> -C <trial css>`), Apply (`~/.config/wleave/layout.json` + `style.css`, backups, Undo; shared `notifications_page::apply_pair`), Look rows. Not run against a real wleave.
- Phase H started: the Theme page lists the `.hyedesign` files beside the default design (`~/.config/hyprland-editor/`) as Saved Designs with Switch (the current design is saved first); Save As starts in that folder, so Save As then Switch is duplicate-and-compare. Still open in H: Apply Whole Desktop (every part with a program at once), total approximate RAM.
- Nothing has run against a real Hyprland/Waybar yet; the owner's first run decides fixes.

## Phases (new order)

- **A. Theme core:** `desktop/theme.rs` (tokens, built-in palettes, resolution theme → design → override, `.hyedesign` load/save), Theme chip with whole-desktop preview. Move the Bar's `Style` onto tokens + overrides. Hyprland Appearance can "Use theme" (border colours, rounding, gaps from tokens into the draft).
- **B. Bar designs (Quickshell):** detect Quickshell (`qs`/`quickshell`), Try runs `qs -p <trial dir>`; presets (Full width, Floating, Pills, Island, Vertical) generated as QML from tokens; modules (workspaces via Quickshell's Hyprland service, clock, audio, network, battery, tray) placed by drag and drop; approximate RAM per design; optional `exec-once = qs` in the Hyprland draft. Check the QML API against the installed Quickshell version before generating.
- **C. Lock & Idle:** hyprlock designs from tokens (reuses `hyprlock.rs`), hypridle timeouts (lock, dim, screen off, suspend).
- **D. Launcher (rofi):** designs as `.rasi` themes from tokens (centred, side panel, grid, minimal line), preview of the open launcher, Try opens rofi with the trial theme.
- **E. Notifications (swaync):** popup and control-centre designs, `config.json` + `style.css` from tokens, "Send test notification" (`notify-send`), reload with `swaync-client -rs`.
- **F. Wallpaper (swww/awww):** per-monitor image, transition type/duration, "theme from wallpaper" via matugen.
- **G. Power menu (wleave):** layout + CSS from tokens, button set (lock, logout, suspend, hibernate, reboot, shutdown).
- **H. Saved designs:** switch/compare/duplicate designs, apply a whole design at once, total approximate RAM.
- **I. Custom designs:** the canvas generating Quickshell QML (bars, panels, dashboards, OSDs, widgets), with the RAM/CPU readout in Try.
- Later: Waybar (secondary, built), ironbar, eww, fuzzel, mako, dunst, hyprpaper, wlogout.

Verify each phase like the rest of the app (fmt, clippy, tests, GUI smoke test under Xvfb) and add each section to the ui-review tour in `review.rs`.
