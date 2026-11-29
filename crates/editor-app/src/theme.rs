//! Visual identity. The app borrows Hyprland's own vocabulary: panes are tiled windows
//! separated by gaps on a wallpaper, with the stock inactive border (#595959) and the
//! stock active-border gradient (#33ccff → #00ff99, 45°) on the pane holding focus.
use adw::prelude::*;
use std::cell::RefCell;

const CSS: &str = r#"
@define-color wall #15171b;
@define-color pane #1e2126;
@define-color raised #262a30;
@define-color ink #e6e8eb;
@define-color muted #9aa1ab;
@define-color hypr_cyan #33ccff;
@define-color hypr_green #00ff99;
@define-color hypr_inactive #595959;

@define-color window_bg_color @wall;
@define-color window_fg_color @ink;
@define-color view_bg_color @pane;
@define-color sidebar_bg_color @pane;
@define-color card_bg_color @raised;
@define-color popover_bg_color @raised;
@define-color dialog_bg_color @pane;
@define-color headerbar_bg_color @pane;
@define-color accent_bg_color #33ccff;
@define-color accent_fg_color #04202a;
@define-color accent_color #6fdcff;

window.background { background-color: @wall; }

/* Panes are tiled windows. */
.pane {
  background-color: @pane;
  border: 2px solid alpha(@hypr_inactive, 0.67);
  border-radius: 10px;
}
.pane:focus-within {
  border-color: transparent;
  background-color: transparent;
  background-image: linear-gradient(@pane, @pane),
                    linear-gradient(45deg, @hypr_cyan, @hypr_green);
  background-origin: border-box;
  background-clip: padding-box, border-box;
}
.pane headerbar, .pane .sidebar-pane, .pane .navigation-sidebar,
.sidebar-pane, .content-pane {
  background-color: transparent;
  box-shadow: none;
}
.pane headerbar { border-top-left-radius: 8px; border-top-right-radius: 8px; }

.navigation-sidebar > row { border-radius: 6px; margin: 1px 6px; }
.navigation-sidebar > row:selected { background-color: alpha(@hypr_cyan, 0.14); }

.group-heading {
  font-weight: 700;
  font-size: 0.86em;
  color: @muted;
  margin: 14px 14px 4px 14px;
}
.modified-dot {
  min-width: 7px; min-height: 7px; border-radius: 7px;
  background-color: @hypr_cyan;
  margin: 0 6px;
}
.numeric, .duration { font-feature-settings: "tnum"; }

.page-title { font-size: 1.6em; font-weight: 800; }
.page-lede { color: @muted; }
row.editor-row image.editor-icon { color: @hypr_cyan; }

.stage-pane { background-color: #101216; }
.stage-pane:focus-within { background-image: linear-gradient(#101216, #101216),
                    linear-gradient(45deg, @hypr_cyan, @hypr_green); }
.transport { padding: 6px 14px 12px 14px; }
.inspector { padding: 18px; }
.speed-row { padding: 12px 12px 10px 12px; }
.lua-view, .lua-view text { background-color: #121418; color: @ink; border-radius: 6px; }
.status-bar { padding: 8px 18px; }
"#;

pub fn install() {
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::PreferDark);
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

/// Turn a widget into a tiled pane with Hyprland-style gaps around it.
pub fn pane(widget: &impl IsA<gtk::Widget>, gap: i32) {
    let w = widget.upcast_ref::<gtk::Widget>();
    w.add_css_class("pane");
    w.set_margin_top(gap);
    w.set_margin_bottom(gap);
    w.set_margin_start(gap);
    w.set_margin_end(gap);
    w.set_overflow(gtk::Overflow::Hidden);
}

thread_local! {
    static CATEGORIES: RefCell<Vec<(String, usize)>> = const { RefCell::new(vec![]) };
}
/// Category names (in filter order) with the number of settings each holds.
pub fn set_categories(names: Vec<(String, usize)>) {
    CATEGORIES.with(|c| *c.borrow_mut() = names);
}

/// Home page sections: (section, [(name, subtitle, icon, action, family)]).
type Editor = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);
const SECTIONS: &[(&str, &[Editor])] = &[
    (
        "Look and feel",
        &[
            (
                "Animation Studio",
                "Watch every animation play, then change its curve, speed and style",
                "media-playback-start-symbolic",
                "win.animation-studio",
                "",
            ),
            (
                "Animation curves",
                "Edit Bézier and spring curves and animation lines by hand",
                "document-edit-symbolic",
                "win.animations",
                "animations",
            ),
        ],
    ),
    (
        "Keyboard, mouse and touch",
        &[
            (
                "Keybindings",
                "Shortcuts and what they do",
                "input-keyboard-symbolic",
                "win.bindings",
                "binds",
            ),
            (
                "Input devices",
                "Per-device keyboard layouts, touchpads and tablets",
                "input-mouse-symbolic",
                "win.devices",
                "devices",
            ),
            (
                "Gestures",
                "Touchpad swipes and their actions",
                "input-touchpad-symbolic",
                "win.gestures",
                "gestures",
            ),
        ],
    ),
    (
        "Windows and screens",
        &[
            (
                "Window rules",
                "Float, size, opacity and more for matching windows",
                "view-paged-symbolic",
                "win.rules",
                "rules",
            ),
            (
                "Workspaces",
                "Layout, gaps and monitor for each workspace",
                "view-grid-symbolic",
                "win.workspaces",
                "workspaces",
            ),
            (
                "Monitors",
                "Resolution, scale, position and HDR",
                "video-display-symbolic",
                "win.monitors",
                "monitors",
            ),
        ],
    ),
    (
        "Startup",
        &[(
            "Environment and startup",
            "Environment variables, autostart commands and permissions",
            "system-run-symbolic",
            "win.session",
            "session",
        )],
    ),
];

/// What the home page shows about the current draft.
#[derive(Default)]
pub struct Overview {
    /// The imported config's path, if any.
    pub source: Option<String>,
    /// Draft entries per family (keys as in `SECTIONS`).
    pub counts: std::collections::BTreeMap<&'static str, usize>,
    /// Number of differences from the import, for the summary row.
    pub changes: usize,
    /// The imported Lua file loads other files with `require` that were not read.
    pub modules: bool,
}

fn row(title: &str, subtitle: &str, icon: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .subtitle(subtitle)
        .activatable(true)
        .build();
    row.add_css_class("editor-row");
    let img = gtk::Image::from_icon_name(icon);
    img.add_css_class("editor-icon");
    row.add_prefix(&img);
    row
}

/// Landing page shown when no setting is selected: where the draft comes
/// from, the editors in a few groups, and all settings behind one expander.
pub fn home(panel: &gtk::Box, overview: &Overview) {
    while let Some(w) = panel.first_child() {
        panel.remove(&w);
    }
    let title = gtk::Label::builder()
        .label("What do you want to change?")
        .xalign(0.)
        .wrap(true)
        .build();
    title.add_css_class("page-title");
    panel.append(&title);

    // Start: import first, or where the draft stands.
    let start = adw::PreferencesGroup::new();
    let (status, button, action) = match &overview.source {
        None => {
            let r = row(
                "Start with your config",
                "Import your hyprland.lua or hyprland.conf so the editors show what you already have.",
                "document-open-symbolic",
            );
            (r, "Import…", "win.import")
        }
        Some(path) if overview.modules => {
            let r = row(
                &format!("{path} is built by code"),
                "It loads other files the editor cannot read safely. Keep your edits in hyprland-editor.lua, loaded last, and start from the values Hyprland runs now.",
                "dialog-warning-symbolic",
            );
            (r, "Use Overrides File…", "win.use-overrides")
        }
        Some(path) if path.ends_with("/hyprland-editor.lua") => {
            let r = row(
                "Editing your overrides (hyprland-editor.lua)",
                &format!(
                    "{}. The counts below are what your overrides add; your other files keep everything else. Settings start from the values Hyprland runs now.",
                    match overview.changes {
                        0 => "No changes yet".to_string(),
                        1 => "1 change".to_string(),
                        n => format!("{n} changes"),
                    }
                ),
                "document-edit-symbolic",
            );
            (r, "What Changes…", "win.what-changes")
        }
        Some(path) => {
            let r = row(
                &format!("Editing {path}"),
                &match overview.changes {
                    0 => "No changes yet. Try them on Hyprland any time; files change only when you replace or export.".into(),
                    1 => "1 change in the draft".into(),
                    n => format!("{n} changes in the draft"),
                },
                "document-edit-symbolic",
            );
            (r, "What Changes…", "win.what-changes")
        }
    };
    let go = gtk::Button::with_label(button);
    go.set_valign(gtk::Align::Center);
    go.set_action_name(Some(action));
    if overview.source.is_none() || overview.modules {
        go.add_css_class("suggested-action");
    }
    status.add_suffix(&go);
    status.set_activatable_widget(Some(&go));
    start.add(&status);
    panel.append(&start);

    for (section, editors) in SECTIONS {
        let group = adw::PreferencesGroup::builder().title(*section).build();
        for (name, subtitle, icon, action, family) in editors.iter() {
            let row = row(name, subtitle, icon);
            let count = overview.counts.get(family).copied();
            if let Some(n) = count {
                let label = gtk::Label::new(Some(&n.to_string()));
                label.add_css_class("dim-label");
                label.add_css_class("numeric");
                row.add_suffix(&label);
            }
            row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
            let empty = count == Some(0) && overview.source.is_none();
            // Overrides mode: the config's own shortcuts come from Hyprland.
            let overrides = overview
                .source
                .as_deref()
                .is_some_and(|p| p.ends_with("/hyprland-editor.lua"));
            let action = if *family == "binds" && overrides {
                "win.shortcuts"
            } else {
                action
            };
            let (action, name) = (action.to_string(), name.to_string());
            row.connect_activated(move |row| {
                if empty {
                    ask_import(row, &name, &action);
                } else {
                    row.activate_action(&action, None).ok();
                }
            });
            group.add(&row);
        }
        panel.append(&group);
    }

    // Every scalar setting, folded away until wanted.
    let browse = adw::PreferencesGroup::builder()
        .title("All settings")
        .build();
    let total: usize = CATEGORIES.with(|c| c.borrow().iter().map(|(_, n)| n).sum());
    let expander = adw::ExpanderRow::builder()
        .title("Browse every setting by section")
        .subtitle(format!("{total} settings; or search in the sidebar"))
        .build();
    CATEGORIES.with(|c| {
        for (i, (name, count)) in c.borrow().iter().enumerate() {
            let row = adw::ActionRow::builder()
                .title(name)
                .activatable(true)
                .action_name("win.category")
                .action_target(&((i as u32 + 1).to_variant()))
                .build();
            let n = gtk::Label::new(Some(&count.to_string()));
            n.add_css_class("dim-label");
            n.add_css_class("numeric");
            row.add_suffix(&n);
            expander.add_row(&row);
        }
    });
    browse.add(&expander);
    panel.append(&browse);
}

/// An editor with nothing in it yet: offer to import first.
fn ask_import(row: &adw::ActionRow, name: &str, action: &str) {
    let Some(window) = row.root().and_downcast::<gtk::Window>() else {
        row.activate_action(action, None).ok();
        return;
    };
    let dialog = adw::MessageDialog::new(
        Some(&window),
        Some(&format!("{name}: nothing here yet")),
        Some("Import your Hyprland config to edit what you already have, or start from an empty list."),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("empty", "Start Empty");
    dialog.add_response("import", "Import Config…");
    dialog.set_response_appearance("import", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("import"));
    dialog.set_close_response("cancel");
    let (window, action) = (window.downgrade(), action.to_string());
    dialog.connect_response(None, move |_, response| {
        if response == "cancel" {
            return;
        }
        if let Some(window) = window.upgrade() {
            let action = if response == "import" {
                "win.import"
            } else {
                action.as_str()
            };
            window.activate_action(action, None).ok();
        }
    });
    dialog.present();
}
