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
pub(crate) const CHOOSE_IMAGE: &str = "Choose an Image…";
pub(crate) const LOCK: &str = "Lock screen";
pub(crate) const LOCK_HELP: &str =
    "What you see when your computer is locked, and when it locks by itself.";
pub(crate) const LOCK_AFTER: &str = "Lock after (minutes)";
pub(crate) const SCREEN_OFF_AFTER: &str = "Turn the screen off after (minutes)";
pub(crate) const INSTALL: &str = "Install what is missing";
pub(crate) const INSTALL_HELP: &str = "These programs draw your bar, menus, notifications, wallpaper and lock screen. Install All opens a terminal; type your password there when asked.";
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

/// Every string above, for the plain-language test.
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
];

/// Config terms a newcomer should never meet on the guided path.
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
        for s in ALL {
            assert!(jargon_in(s).is_empty(), "{s:?} has {:?}", jargon_in(s));
        }
        assert_eq!(jargon_in("Edit the Lua source"), ["lua", "source"]);
        assert_eq!(jargon_in("exec-once = x"), ["exec"]);
        assert!(jargon_in("Your Pictures folder").is_empty());
    }
}
