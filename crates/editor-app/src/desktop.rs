//! Desktop sections: the programs around Hyprland (bar, launcher,
//! notifications, wallpaper, lock and idle, power menu). Each section lists the
//! major tools for its part, says which are installed and how to install the
//! rest, and hosts that part's designer.
pub(crate) mod bar_page;
pub(crate) mod canvas;
mod custom_page;
pub(crate) mod idle;
mod launcher_page;
pub(crate) mod lock_design;
mod notifications_page;
mod power_page;
pub(crate) mod quickshell;
pub(crate) mod rofi;
pub(crate) mod run;
pub(crate) mod swaync;
pub(crate) mod theme;
pub(crate) mod theme_page;
mod token_rows;
pub(crate) mod tools;
pub(crate) mod wallpaper_page;
pub(crate) mod waybar;
pub(crate) mod wleave;

use adw::prelude::*;
use tools::Tool;

pub(super) struct Section {
    pub name: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    pub description: &'static str,
    pub tools: &'static [Tool],
}

/// Sidebar order. `lockscreen` is built by `lockscreen.rs`, the rest here.
pub(super) const SECTIONS: [Section; 8] = [
    Section {
        name: "theme",
        title: "Theme",
        icon: "applications-graphics-symbolic",
        description: "The colours, shapes and fonts every part of the desktop shares.",
        tools: &[],
    },
    Section {
        name: "bar",
        title: "Bar",
        icon: "view-continuous-symbolic",
        description:
            "The panel along a screen edge: workspaces, clock, tray, battery, network and audio.",
        tools: &[tools::QUICKSHELL, tools::WAYBAR],
    },
    Section {
        name: "launcher",
        title: "Launcher",
        icon: "system-search-symbolic",
        description: "The app launcher you open with a shortcut to start programs by name.",
        tools: &[tools::ROFI, tools::FUZZEL, tools::WOFI],
    },
    Section {
        name: "notifications",
        title: "Notifications",
        icon: "preferences-system-notifications-symbolic",
        description: "The daemon that shows notification popups from apps.",
        tools: &[tools::SWAYNC, tools::MAKO],
    },
    Section {
        name: "wallpaper",
        title: "Wallpaper",
        icon: "preferences-desktop-wallpaper-symbolic",
        description: "The program that draws the desktop background on each monitor.",
        tools: &[tools::AWWW, tools::SWWW, tools::MATUGEN, tools::HYPRPAPER],
    },
    Section {
        name: "lockscreen",
        title: "Lock & Idle",
        icon: "system-lock-screen-symbolic",
        description: "The lock screen, and what happens when you leave the computer idle.",
        tools: &[tools::HYPRLOCK, tools::HYPRIDLE],
    },
    Section {
        name: "power",
        title: "Power Menu",
        icon: "system-shutdown-symbolic",
        description: "The menu for locking, logging out, suspending, rebooting and shutting down.",
        tools: &[tools::WLEAVE, tools::WLOGOUT],
    },
    Section {
        name: "custom",
        title: "Custom",
        icon: "applications-engineering-symbolic",
        description: "Bars, panels and desktop widgets you design yourself, run by Quickshell.",
        tools: &[tools::QUICKSHELL],
    },
];

pub(super) fn section(name: &str) -> Option<&'static Section> {
    SECTIONS.iter().find(|s| s.name == name)
}

/// The "Programs" group: each tool, whether it is installed (and running), and
/// the install command for this distribution when it is missing.
pub(super) fn tools_group(section: &Section) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Programs")
        .description(section.description)
        .build();
    let distro = tools::distro();
    for tool in section.tools {
        let status = if !tools::installed(tool) {
            "Not installed"
        } else if run::is_running(tool.binary) {
            "Installed · running"
        } else {
            "Installed"
        };
        let badge = gtk::Label::new(Some(status));
        badge.add_css_class("caption");
        badge.add_css_class(if tools::installed(tool) {
            "success"
        } else {
            "dim-label"
        });
        badge.set_valign(gtk::Align::Center);
        if tools::installed(tool) {
            let row = adw::ActionRow::builder()
                .title(tool.name)
                .subtitle(tool.summary)
                .build();
            row.set_widget_name(&format!("tool-{}", tool.id));
            row.add_suffix(&badge);
            group.add(&row);
            continue;
        }
        let row = adw::ExpanderRow::builder()
            .title(tool.name)
            .subtitle(tool.summary)
            .build();
        row.set_widget_name(&format!("tool-{}", tool.id));
        row.add_suffix(&badge);
        let command = tools::install_command(tool, distro);
        let how = adw::ActionRow::builder()
            .title(
                command
                    .as_deref()
                    .unwrap_or("Install it with your distribution's package manager"),
            )
            .subtitle("The preview here works without it; trying and applying need it installed.")
            .build();
        how.add_css_class("monospace");
        if let Some(command) = command {
            let copy = gtk::Button::builder()
                .icon_name("edit-copy-symbolic")
                .tooltip_text("Copy the install command")
                .valign(gtk::Align::Center)
                .build();
            copy.add_css_class("flat");
            copy.connect_clicked(move |b| b.clipboard().set_text(&command));
            how.add_suffix(&copy);
        }
        row.add_row(&how);
        group.add(&row);
    }
    group
}

/// Adds a command to the Hyprland draft's startup entries (set by the main window).
type StartHook = std::rc::Rc<dyn Fn(&str) -> Result<(), String>>;
thread_local! {
    static START_HOOK: std::cell::RefCell<Option<StartHook>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn set_start_hook(hook: StartHook) {
    START_HOOK.with(|h| *h.borrow_mut() = Some(hook));
}

/// Add `command` to run when Hyprland starts, in the Hyprland draft.
/// Start commands for the applied desktop parts, as (part, command).
pub(crate) fn startup_commands() -> Vec<(&'static str, String)> {
    theme_page::startup_commands()
}

pub(crate) fn add_start_command(command: &str) -> Result<(), String> {
    let hook = START_HOOK.with(|h| h.borrow().clone());
    match hook {
        Some(hook) => hook(command),
        None => Err("The Hyprland draft is not open".into()),
    }
}

/// Show `text` in the window's toast overlay.
pub(super) fn toast(widget: &impl IsA<gtk::Widget>, text: &str) -> Option<adw::Toast> {
    let overlay = widget
        .ancestor(adw::ToastOverlay::static_type())
        .and_downcast::<adw::ToastOverlay>()?;
    let toast = adw::Toast::new(text);
    overlay.add_toast(toast.clone());
    Some(toast)
}

/// The Bar designer's config text (tests).
#[cfg(test)]
pub(super) fn bar_text() -> Option<String> {
    bar_page::config_text()
}
#[cfg(test)]
pub(super) fn forget_bar() {
    bar_page::forget();
}

#[cfg(test)]
pub(super) fn test_custom(window: &adw::ApplicationWindow) {
    custom_page::test_page(window);
    custom_page::test_live_quickshell(window);
}

/// Fill `host` with a desktop section's page.
pub(super) fn show(host: &gtk::Box, section: &Section) {
    while let Some(child) = host.first_child() {
        host.remove(&child);
    }
    match section.name {
        "theme" => return theme_page::show(host),
        "bar" => return bar_page::show(host),
        "launcher" => return launcher_page::show(host),
        "notifications" => return notifications_page::show(host),
        "wallpaper" => return wallpaper_page::show(host),
        "power" => return power_page::show(host),
        "custom" => return custom_page::show(host),
        _ => {}
    }
    let page = page(section);
    page.set_vexpand(true);
    host.append(&page);
}

/// A desktop section's page. Sections without a designer yet say so.
fn page(section: &Section) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    page.set_widget_name(&format!("desktop-{}", section.name));
    page.add(&tools_group(section));
    let next = adw::PreferencesGroup::builder()
        .title("Designer")
        .description(
            "A designer with a live preview for this part is planned. For now this page shows which programs you have.",
        )
        .build();
    page.add(&next);
    page.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_section_lists_tools_with_unique_ids() {
        let mut ids = std::collections::BTreeSet::new();
        // Custom designs run on the Bar's Quickshell, so they list it again.
        for s in SECTIONS
            .iter()
            .filter(|s| !["theme", "custom"].contains(&s.name))
        {
            assert!(!s.tools.is_empty(), "{}", s.name);
            for t in s.tools {
                assert!(ids.insert(t.id), "{} listed twice", t.id);
            }
        }
        assert!(section("lockscreen").is_some());
        assert!(section("custom")
            .unwrap()
            .tools
            .iter()
            .all(|t| ids.contains(t.id)));
    }
}
