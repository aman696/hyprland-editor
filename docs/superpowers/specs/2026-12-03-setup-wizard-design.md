# Set Up Your Desktop: a guided setup in plain language

Status: proposed 2026-12-03, waiting for the owner's approval.

## Why

The app works, but it reads like a GUI for Hyprland's files: "dispatcher and
argument", "Lua form", "layer", "source copy", "exec-once", "Included Files".
The owner will publish it, so it is for two kinds of people:

- **Newcomers**: Hyprland is installed, the config has never been opened, they
  only know what they want their desktop to do and look like.
- **Experienced users** (like the owner): they know Hyprland and want the
  details without the file chores.

The owner's words: it should feel "more like an installer than just an
editor", while keeping the advanced part.

## Goals

1. A guided setup that takes someone from a bare Hyprland to a finished,
   working desktop in about ten minutes, in plain words only.
2. Steps, in this order (agreed with the owner):
   1. **Look**: pick a theme from pictures.
   2. **Your apps**: terminal, browser, file manager, picked from what is
      installed; the shortcuts that open them are made for you.
   3. **Bar**: pick a bar style from pictures.
   4. **Wallpaper**: pick an image.
   5. **Lock screen**: pick a style, and after how many minutes it locks.
   6. **Check and apply**: see the whole result; one button makes it your
      desktop, with the old files backed up.
3. Missing programs are found for the choices made and installed in one go:
   **Install All** opens a terminal that runs the install command, so the user
   watches it and types their password there (owner chose "do what you think
   is right"; this is that call).
4. The result is a desktop that works after a re-login: shortcuts for the
   chosen apps, the launcher, close/switch workspace, and every chosen part
   started with Hyprland.
5. Old configs are moved into a backup (never deleted) and can be restored;
   the user deletes the backup once the new desktop fits (the owner's
   "see if it fits, then remove the old backups").
6. Everything the app does today stays, behind **Advanced**.

## Non-goals

- The app does not run the package manager itself or handle passwords.
- Monitors, window rules, detailed animations, gestures, input devices and
  the full settings list are not in the guided setup (Advanced). Hyprland's
  automatic monitor setup is used.
- Rewording every Advanced screen. Only the guided path must be jargon-free.
- New programs beyond the ones the app already designs for (Quickshell,
  rofi, swaync, awww/swww, hyprlock, hypridle, wleave).

## Anti-goals (a failure even if it technically works)

- A newcomer meets a config term on the guided path (`exec-once`,
  dispatcher, Lua, `.conf`, layer, source, keyword, regex, `$variable`).
- Anything is deleted without the user's explicit, separate "Delete Backup".
- The applied desktop has no way to open a terminal or launcher, or nothing
  starts at login.
- The user's files change before the final confirmation.

## Constraints

- Rust, GTK 4 and libadwaita, as the rest of the app; reuse the existing
  generators (theme tokens and palettes, bar presets, lock designs, rofi and
  swaync designs, wallpaper, `scratch.rs`, Apply Whole Desktop,
  `desktop::startup_commands`).
- Hyprland 0.56.2 baseline. The config written is Lua when a `hyprland.lua`
  is in use, else `.conf` (as `scratch.rs` decides now).
- Package names and install commands come from `desktop/tools.rs` (Arch,
  Debian/Ubuntu, Fedora, openSUSE, Nix). Some programs are AUR-only or not
  packaged on a distro; the install screen says so in plain words.
- Nothing can be tried against a real Hyprland in the cloud container; the
  owner reviews the UI through the CI `ui-review` screenshots.
- Owner's usage cap: stop at 70 % weekly utilization.

## Approaches considered

1. **A setup window over today's app (chosen).** A separate, step-by-step
   window (libadwaita navigation with Back/Next and a step indicator) whose
   screens are new and plain, but which writes through the code that exists.
   Today's main window becomes "Advanced". Newcomers never see the old
   screens; nothing that works today is rewritten.
2. **Reword today's screens and add a Simple/Advanced switch.** Less new
   UI, but every screen would need two modes, and the structure itself (one
   editor per config family) is what feels like a file editor. Rejected.
3. **A separate installer program.** Clean for newcomers, but two apps to
   ship and keep in step, and experienced users would switch between them.
   Rejected.

The owner handed over the how ("do it depending on what you think is
right"); approach 1 is the builder's call on that basis.

## The design

### Entry

- First launch (no design file and no imported config): the setup window
  opens by itself.
- The home page's first card becomes **Set Up Your Desktop** for everyone,
  above "Start with your config" (import, for experienced users).
- The main window keeps everything; its header gets an **Advanced** label so
  it is clear where the detail lives. (Exact wording is the builder's.)

### The steps

Each step: a title in plain words, one sentence of help, picture cards or a
short list, and Back / Next. Every step has a sensible default so Next always
works.

1. **Look.** The six built-in palettes as cards, each drawn as a small mock
   desktop (reuse `settings_preview`'s drawing). Choosing one sets the theme
   tokens and Hyprland's borders, gaps and rounding from them (the existing
   "Use theme"). Default: the first palette.
2. **Your apps.** Three rows: Terminal, Web browser, File manager. Each lists
   the installed ones (from `.desktop` files and `PATH`, a known list per
   kind) plus "Something else…" (pick a program). Below, the shortcuts the
   setup will make, written as "Super + Enter — Open Kitty", with a small
   "Change keys" per row. The fixed set: open terminal, browser, files,
   launcher (Super + Space), close window (Super + Q), workspaces 1–9 (Super +
   number), move window to workspace (Super + Shift + number), move/resize
   with Super + mouse, lock screen (Super + L), log out / power menu.
3. **Bar.** The existing Quickshell bar presets as drawn cards (Full width,
   Floating, Pills, Island, Vertical). Default: Floating.
4. **Wallpaper.** Images from `~/Pictures` (and its `Wallpapers` folder) as
   thumbnails, plus "Choose an image…". Default: a solid colour from the
   theme when there are none.
5. **Lock screen.** The existing lock designs as cards; "Lock after" and
   "Turn the screen off after" in minutes (hypridle). Defaults: 5 and 10.
6. **Install what is missing.** Shown only when something is missing for the
   choices. A plain list ("Bar program — Quickshell — not installed").
   **Install All** opens the user's chosen terminal running the distro's
   command, ending with "Press Enter to close"; **Check Again** re-detects.
   Programs with no package on this distro say where to get them. The user
   may continue without them; the review step then says what will not work.
7. **Check and apply.** A summary in plain words (theme, apps and shortcuts,
   bar, wallpaper, lock after N minutes) and a large mock desktop. One button,
   **Make This My Desktop**, with one confirmation that lists, in plain words,
   what happens: "Your current Hyprland settings and Quickshell setups move
   into a backup folder; nothing is deleted. You can bring them back." Then:
   the scratch config is built (Hyprland's default + the choices above), the
   desktop parts are applied, start lines are added, the scratch file becomes
   the main config (`scratch::make_mine`), Hyprland reloads.
   Afterwards: **Keep It** / **Undo** (restore), and a note that the backup
   can be deleted from the home page once the new desktop fits.

### Building the config

- Base: Hyprland's stock config (already embedded in `scratch.rs`), with its
  example binds replaced by the shortcut set above (the user's apps), and
  its look values from the chosen theme. Start lines for every chosen part
  (`desktop::startup_commands`).
- All of it through the existing draft, so the result can be opened in
  Advanced afterwards like any config.

### Guarding the plain language

- The setup window's strings live in one module; a unit test fails if any
  contains a term from a jargon list (the anti-goals' list).
- CI `ui-review` captures every step (light and dark) for the owner.

## Left to the builder

- Widget structure, exact wording (within the jargon rule), card drawing.
- The known-apps lists per kind and how "Something else…" is stored.
- Order of commits; each step can land on its own with the review step last.

## Calls made without the owner (check these)

- Install All opens a terminal; the app never runs `sudo` itself.
- The setup opens by itself only on first launch.
- Monitors are left to Hyprland's automatic setup in the guided path.
- Default shortcut set as listed in step 2 (Super + Space for the launcher,
  Super + L to lock).
