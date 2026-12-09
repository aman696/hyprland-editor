//! Every word the setup window shows, kept here so a test can hold them to
//! plain language (no config terms on the guided path).

pub(crate) const WINDOW: &str = "Set Up Your Desktop";
pub(crate) const STEP: &str = "Step {n} of {total}";
pub(crate) const BACK: &str = "Back";
pub(crate) const NEXT: &str = "Next";

pub(crate) const LOOK: &str = "Pick a look";
pub(crate) const LOOK_HELP: &str =
    "Colours for your windows, bar, menus and lock screen. You can change it any time.";
pub(crate) const APPS: &str = "Your apps";
pub(crate) const APPS_HELP: &str =
    "Pick the apps you use. The setup makes the keyboard shortcuts that open them.";
pub(crate) const TERMINAL: &str = "Terminal";
pub(crate) const BROWSER: &str = "Web browser";
pub(crate) const FILES: &str = "File manager";
pub(crate) const NOT_INSTALLED: &str = "Not installed yet";
pub(crate) const SHORTCUTS: &str = "Shortcuts you will get";
pub(crate) const BAR: &str = "Pick a bar";
pub(crate) const BAR_HELP: &str = "The strip with your workspaces, clock and status icons.";
pub(crate) const WALLPAPER: &str = "Pick a wallpaper";
pub(crate) const WALLPAPER_HELP: &str =
    "Pictures from your Pictures folder, or any image you choose.";
pub(crate) const NO_PICTURES: &str =
    "No pictures in your Pictures folder yet. Choose an image below, or go on: your background will be a plain colour from your look.";
pub(crate) const NIXOS_NOTE: &str =
    "This installs them for your account. To keep them with your system, add them to environment.systemPackages in /etc/nixos/configuration.nix instead.";
pub(crate) const CONFLICTS: &str = "Programs that would get in the way";
pub(crate) const CONFLICTS_HELP: &str =
    "These do the same job as a part of your new desktop. With both running you would see two bars or two wallpapers, or notifications would go to the wrong program.";
pub(crate) const ROLE_BAR: &str = "Another bar";
pub(crate) const ROLE_NOTIFICATIONS: &str = "Another notification program";
pub(crate) const ROLE_WALLPAPER: &str = "Another wallpaper program";
pub(crate) const ROLE_IDLE: &str = "Another program that locks the screen when idle";
pub(crate) const TURNED_OFF: &str = "Turned off";
pub(crate) const ROLE_LAUNCHER: &str = "Another app launcher";
pub(crate) const ROLE_POWER_MENU: &str = "Another power menu";
pub(crate) const ROLE_LOCK: &str = "Another lock screen";
pub(crate) const CLEANUP: &str = "Clean up (optional)";
pub(crate) const CLEANUP_HELP: &str =
    "Your new desktop does not use these. Remove the ticked ones to keep things tidy, or leave them if another desktop you use needs them.";
pub(crate) const CLEANUP_BUTTON: &str = "Remove Ticked…";
pub(crate) const CLEANUP_ROW: &str = "Remove the ticked programs";
pub(crate) const CLEANUP_NONE: &str = "Tick the programs to remove first.";
pub(crate) const CLEANUP_BODY: &str =
    "A terminal opens and runs this command. Type your password there if it asks. Your new desktop keeps working; Undo cannot bring these back.";
pub(crate) const RUNNING_NOW: &str = "running now";
pub(crate) const TURN_OFF: &str = "Turn them off";
pub(crate) const TURN_OFF_HELP: &str =
    "When you apply, stop them and keep them from starting when you log in. They stay installed, and Undo turns them back on.";
pub(crate) const UNINSTALL: &str = "Uninstall them";
pub(crate) const UNINSTALL_BUTTON: &str = "Uninstall…";
pub(crate) const UNINSTALL_HELP: &str =
    "Removes them from this computer. Skip this if another desktop you use needs them.";
pub(crate) const UNINSTALL_NIXOS: &str =
    "Removes the ones installed for your account. Ones listed in /etc/nixos/configuration.nix stay until you remove them there.";
pub(crate) const UNINSTALL_TITLE: &str = "Uninstall these programs?";
pub(crate) const UNINSTALL_BODY: &str =
    "A terminal opens and runs this command. Type your password there if it asks. Undo cannot bring them back; you would install them again.";
pub(crate) const CHOOSE_IMAGE: &str = "Choose an Image…";
pub(crate) const LOCK: &str = "Lock screen";
pub(crate) const LOCK_HELP: &str =
    "What you see when your computer is locked, and when it locks by itself.";
pub(crate) const LOCK_AFTER: &str = "Lock after (minutes)";
pub(crate) const SCREEN_OFF_AFTER: &str = "Turn the screen off after (minutes)";
pub(crate) const INSTALL: &str = "Programs for your desktop";
pub(crate) const INSTALL_HELP: &str = "Your new desktop uses these programs. Install All opens a terminal that installs them; type your password there if it asks. Then press Check Again.";
pub(crate) const INSTALL_ALL: &str = "Install All";
pub(crate) const CHECK_AGAIN: &str = "Check Again";
pub(crate) const NO_PACKAGE: &str =
    "Your system does not offer this one; see its website to install it.";
pub(crate) const COPY_COMMAND: &str = "No terminal was found to run it. Copy this into one:";
pub(crate) const REVIEW: &str = "Check and apply";
pub(crate) const REVIEW_HELP: &str =
    "This is your new desktop. Nothing changes until you press the button below.";
pub(crate) const MAKE_MINE: &str = "Make This My Desktop";
pub(crate) const CONFIRM_TITLE: &str = "Make this your desktop?";
pub(crate) const CONFIRM_BODY: &str = "Your current Hyprland settings and shell setups move into a backup folder. Nothing is deleted, and you can bring them back with Undo.";
pub(crate) const DONE: &str = "Your new desktop is ready";
pub(crate) const DONE_HELP: &str = "Log out and back in to start everything fresh. Keep It when you are happy; the old files stay in a backup until you delete it from the home page.";
pub(crate) const KEEP: &str = "Keep It";
pub(crate) const UNDO: &str = "Undo";
pub(crate) const FAILED: &str = "Nothing was changed";

pub(crate) const OTHER_APP: &str = "Other…";
pub(crate) const OTHER_COMMAND: &str = "Type the command that opens it";
pub(crate) const LOOK_SHORT: &str = "Look";
pub(crate) const BAR_SHORT: &str = "Bar";
pub(crate) const WALLPAPER_SHORT: &str = "Wallpaper";
pub(crate) const ALL_INSTALLED: &str = "Everything is installed";
pub(crate) const THEME_COLOUR: &str = "A plain colour from your theme";
pub(crate) const LOCK_AFTER_SHORT: &str = "locks after";
pub(crate) const SOME_PARTS: &str = "Some parts could not be set up";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const UNDONE: &str = "Your old desktop is back";
pub(crate) const CLOSE: &str = "Close";

/// The shortcuts the setup's desktop has: (keys, what they do). They match
/// the generated file (Hyprland's own defaults plus browser, lock, power).
pub(crate) const SHORTCUT_LIST: &[(&str, &str)] = &[
    ("Super + Q", "Open your terminal"),
    ("Super + B", "Open your web browser"),
    ("Super + E", "Open your file manager"),
    ("Super + R", "Open the app launcher"),
    ("Super + C", "Close the window"),
    ("Super + V", "Let the window float freely"),
    ("Super + 1 … 0", "Go to workspace 1 … 10"),
    ("Super + Shift + 1 … 0", "Move the window to that workspace"),
    (
        "Super + left or right mouse button",
        "Drag to move or resize a window",
    ),
    ("Super + N", "Show your notifications"),
    ("Super + L", "Lock the screen"),
    (
        "Super + Escape",
        "Power menu: lock, log out, restart, shut down",
    ),
    ("Super + M", "Log out"),
];

/// Every string above, for the plain-language test.
#[cfg(test)]
pub(crate) const ALL: &[&str] = &[
    WINDOW,
    STEP,
    BACK,
    NEXT,
    LOOK,
    LOOK_HELP,
    APPS,
    APPS_HELP,
    TERMINAL,
    BROWSER,
    FILES,
    NOT_INSTALLED,
    SHORTCUTS,
    BAR,
    BAR_HELP,
    WALLPAPER,
    WALLPAPER_HELP,
    NO_PICTURES,
    NIXOS_NOTE,
    CONFLICTS,
    CONFLICTS_HELP,
    ROLE_BAR,
    ROLE_NOTIFICATIONS,
    ROLE_WALLPAPER,
    ROLE_IDLE,
    TURNED_OFF,
    ROLE_LAUNCHER,
    ROLE_POWER_MENU,
    ROLE_LOCK,
    CLEANUP,
    CLEANUP_HELP,
    CLEANUP_BUTTON,
    CLEANUP_ROW,
    CLEANUP_NONE,
    CLEANUP_BODY,
    RUNNING_NOW,
    TURN_OFF,
    TURN_OFF_HELP,
    UNINSTALL,
    UNINSTALL_BUTTON,
    UNINSTALL_HELP,
    UNINSTALL_NIXOS,
    UNINSTALL_TITLE,
    UNINSTALL_BODY,
    CHOOSE_IMAGE,
    LOCK,
    LOCK_HELP,
    LOCK_AFTER,
    SCREEN_OFF_AFTER,
    INSTALL,
    INSTALL_HELP,
    INSTALL_ALL,
    CHECK_AGAIN,
    NO_PACKAGE,
    COPY_COMMAND,
    REVIEW,
    REVIEW_HELP,
    MAKE_MINE,
    CONFIRM_TITLE,
    CONFIRM_BODY,
    DONE,
    DONE_HELP,
    KEEP,
    UNDO,
    FAILED,
    ALL_INSTALLED,
    THEME_COLOUR,
    LOCK_AFTER_SHORT,
    SOME_PARTS,
    CANCEL,
    UNDONE,
    CLOSE,
    LOOK_SHORT,
    BAR_SHORT,
    WALLPAPER_SHORT,
    OTHER_APP,
    OTHER_COMMAND,
];

/// Config terms a newcomer should never meet on the guided path.
#[cfg(test)]
pub(crate) const JARGON: &[&str] = &[
    "exec",
    "dispatcher",
    "lua",
    ".conf",
    "layer",
    "source",
    "keyword",
    "regex",
    "$",
    "bind",
    "hl.",
    "config",
    "draft",
    "import",
];

/// The jargon terms in `text`, if any (whole words, ignoring case; terms
/// with punctuation match anywhere).
#[cfg(test)]
pub(crate) fn jargon_in(text: &str) -> Vec<&'static str> {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '.' && c != '$')
        .map(|w| w.trim_matches('.'))
        .collect();
    JARGON
        .iter()
        .copied()
        .filter(|term| {
            if term.chars().all(char::is_alphanumeric) {
                words.contains(term)
            } else {
                lower.contains(term)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_config_words() {
        let pairs = SHORTCUT_LIST.iter().flat_map(|(k, d)| [*k, *d]);
        for s in ALL.iter().copied().chain(pairs) {
            assert!(jargon_in(s).is_empty(), "{s:?} has {:?}", jargon_in(s));
        }
        assert_eq!(jargon_in("Edit the Lua source"), ["lua", "source"]);
        assert_eq!(jargon_in("exec-once = x"), ["exec"]);
        assert!(jargon_in("Your Pictures folder").is_empty());
    }
}
