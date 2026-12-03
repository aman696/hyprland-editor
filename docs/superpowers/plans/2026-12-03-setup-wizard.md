# Set Up Your Desktop Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A step-by-step setup window, in plain words, that builds a complete Hyprland desktop and makes it the user's own (old files backed up).

**Architecture:** New module `crates/editor-app/src/setup/` with pure parts (apps, config text, install, words) and one window. The window writes the generated config into the scratch file and finishes through `scratch::make_mine`; desktop parts go through the existing design (`desktop::theme`) and their existing apply functions. Today's main window stays as Advanced.

**Tech Stack:** Rust, GTK 4, libadwaita (as the app).

**Spec:** `docs/superpowers/specs/2026-12-03-setup-wizard-design.md`

## Global Constraints

- No config jargon on the guided path: `exec-once`, `exec`, `dispatcher`, `Lua`, `.conf`, `layer`, `source`, `keyword`, `regex`, `$`, `bind`, `hl.`.
- Nothing is deleted except through the separate Delete Backup.
- The app never runs `sudo`; Install All opens a terminal.
- Lua when `~/.config/hypr/hyprland.lua` is in use, else `.conf` (`scratch::staging`).
- Base config: Hyprland's stock file embedded in `scratch.rs`.
- Checks before every push: `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --workspace`, the GUI test under Xvfb.

## Review Focus

- No terminal/browser/file manager installed: the step still lets Next work (fallback commands `kitty`, `firefox`, `dolphin` as in the stock file) and says it is not installed.
- An app command containing quotes or spaces (`flatpak run org.mozilla.firefox`): the generated config quotes it correctly in both languages.
- A distro with no package for a tool (Debian + Quickshell): Install All installs the rest and lists the missing one in plain words.
- No known terminal installed for Install All: show the command to copy instead.
- Make This My Desktop fails half-way (file in use, permissions): nothing changed (`make_mine` already rolls back) and the message is plain.

---

### Task 1: Installed apps (`setup/apps.rs`)

**Files:** Create `crates/editor-app/src/setup/apps.rs`, `crates/editor-app/src/setup.rs` (module root); modify `crates/editor-app/src/main.rs` (`mod setup;`).

**Interfaces — Produces:**
- `pub(crate) enum Kind { Terminal, Browser, Files }`
- `pub(crate) struct App { pub name: &'static str, pub command: &'static str }`
- `pub(crate) const KNOWN: fn(Kind) -> &'static [App]` as `pub(crate) fn known(kind: Kind) -> &'static [App]` — Terminal: kitty, foot, alacritty, wezterm, ghostty, gnome-terminal (`gnome-terminal`), konsole; Browser: firefox, chromium, google-chrome-stable, brave, zen-browser; Files: dolphin, nautilus, thunar, nemo, pcmanfm.
- `pub(crate) fn installed(kind: Kind, path: &OsStr) -> Vec<&'static App>` (binary = first word of `command`, looked up with `desktop::tools::installed_in`).
- `pub(crate) struct Choices { pub terminal: String, pub browser: String, pub files: String, pub launcher: String }` with `Default` = first installed or the stock names (`kitty`, `firefox`, `dolphin`), launcher `rofi -show drun`.

- [ ] Test `installed_apps_follow_path`: a temp dir with executables `foot` and `thunar` as PATH → `installed(Terminal)` is `[foot]`, `installed(Files)` is `[thunar]`, `installed(Browser)` empty.
- [ ] Implement; run `cargo test -p hyprland-editor --bin hyprland-editor setup::` → PASS.

### Task 2: The generated config (`setup/build.rs`)

**Interfaces — Produces:**
- `pub(crate) fn config_text(base: &str, lua: bool, c: &Choices, look: &Look, start: &[String]) -> String`
- `pub(crate) struct Look { pub active: String, pub inactive: String, pub gaps_in: u32, pub gaps_out: u32, pub border: u32, pub rounding: u32 }`, `Look::from_tokens(&desktop::theme::Tokens)`.

Approach: replace the stock locals/variables (`local terminal = …`, `local fileManager = …`, `local menu = …`; `$terminal = …`, `$fileManager = …`, `$menu = …`), then append: a browser shortcut (Super + B), lock (Super + L → `hyprlock`), power menu (Super + Escape → `wleave`), a look block (`hl.config({ general = …, decoration = { rounding = … } })` / `general { … }` + `decoration { rounding = … }`), and one start line per `start` command (`hl.on("hyprland.start", function() hl.exec_cmd("…") end)` / `exec-once = …`). Strings quoted with the existing Lua string quoting (`desktop::canvas` `lua_string` → move it to `pub(crate)`).

- [ ] Test `lua_config_uses_the_choices`: base = stock Lua; result contains `local terminal = "foot"`, `hl.exec_cmd("firefox")` bound to `SUPER + B`, `hl.exec_cmd("swaync")` in a start hook; parsing it with `hyprland_editor_core::lua::parse` (as `stock_configs.rs` does) gives no more diagnostics than the stock base.
- [ ] Test `conf_config_uses_the_choices`: base = stock conf; `$terminal = foot`, `bind = SUPER, B, exec, firefox`, `exec-once = swaync`; `legacy::Document::new` finds no more unresolved lines than the base.
- [ ] Test `quotes_survive`: terminal `sh -c "echo \"hi\""` round-trips in Lua as a valid string.
- [ ] Implement, run, commit.

### Task 3: Plain words (`setup/words.rs`)

**Interfaces — Produces:** `pub(crate)` consts for every title, help line and button of the window (one const per string), and `pub(crate) const ALL: &[&str]`.

- [ ] Test `no_config_words`: no string in `ALL` contains a Global Constraints jargon term (case-insensitive, word-ish match).
- [ ] Implement, run, commit with Task 4.

### Task 4: What to install (`setup/install.rs`)

**Interfaces — Produces:**
- `pub(crate) fn needed(c: &Choices) -> Vec<desktop::tools::Tool>` — Quickshell, rofi, swaync, awww (or swww if installed), hyprlock, hypridle, wleave; only the ones not installed.
- `pub(crate) fn command(tools: &[Tool], distro: Distro) -> (Option<String>, Vec<Tool>)` — one install line for the packaged ones, plus the ones with no package.
- `pub(crate) fn in_terminal(terminal: &str, script: &str) -> Vec<String>` — argv per known terminal: kitty `-e sh -c`, foot `sh -c`, alacritty `-e sh -c`, wezterm `start -- sh -c`, ghostty `-e sh -c`, gnome-terminal `-- sh -c`, konsole `-e sh -c`; script ends with `; echo; read -p "Press Enter to close" _`.

- [ ] Tests `one_line_for_packaged_tools` (Arch: `sudo pacman -S --needed quickshell rofi`), `unpackaged_are_listed` (Debian + Quickshell), `terminal_argv_per_terminal` (foot, kitty, unknown → `xterm -e sh -c`).
- [ ] Implement, run, commit.

### Task 5: The window (`setup/window.rs`)

**Interfaces — Consumes:** Tasks 1–4; `desktop::theme::{with, PALETTES, palette, presets}`, `theme_page::draw`, `lock_design::draw`, `wallpaper_page::Options`, `scratch::{config_dir, staging, backups_root, make_mine}`, `desktop::startup_commands`, the existing apply functions (`bar_page::apply_now`, `launcher_page`, `notifications_page`, `power_page`, lock/idle save).
**Produces:** `pub(crate) fn open(parent: &impl IsA<gtk::Window>)`.

Steps as in the spec: Look, Your apps, Bar, Wallpaper, Lock screen, Install what is missing (skipped when nothing is), Check and apply. A `gtk::Stack` with Back / Next and "Step N of M". Each choice is stored in the design file at once. Make This My Desktop: confirmation → apply desktop parts → write the scratch file with `config_text` → `scratch::make_mine` → reload Hyprland → a result page with Keep It / Undo (`scratch::restore`).

- [ ] GUI test `setup::window::test_window`: open, Next through every step with defaults, the review step lists the chosen terminal and bar; Make This My Desktop under a temp `XDG_CONFIG_HOME`/`XDG_DATA_HOME` writes `hypr/hyprland.conf` with `$terminal`, moves an old `hypr/old.conf` into the backup; Undo restores it.
- [ ] Add it to both GUI runs; capture each step (`setup-1-look.png` …) for ui-review.
- [ ] Commit.

### Task 6: Entry points

**Files:** `crates/editor-app/src/theme.rs` (home card), `crates/editor-app/src/main.rs` (action `win.setup`, first launch).

- [ ] Home: first card "Set Up Your Desktop" (button "Start", action `win.setup`), above "Start with your config".
- [ ] First launch (no design file at `desktop::theme::default_path()` and no import): open the window once.
- [ ] Extend `test_scratch_home` to find the card; commit; update `docs/agent-handoff.md`.
