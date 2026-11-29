//! Visual style: stock libadwaita (system accent, standard boxed lists and
//! header bars), plus the home page and a few layout helpers.
use adw::prelude::*;

const CSS: &str = r#"
/* Stock Adwaita look; only layout helpers and the studio stage are styled. */
.numeric, .duration { font-feature-settings: "tnum"; }
.page-title { font-size: 1.6em; font-weight: 800; }
.page-lede { opacity: 0.7; }
.modified-dot {
  min-width: 7px; min-height: 7px; border-radius: 7px;
  background-color: @accent_bg_color;
  margin: 0 6px;
}
.group-heading { font-weight: 700; font-size: 0.86em; opacity: 0.7; margin: 14px 14px 4px 14px; }
.stage-pane { background-color: #101216; border-radius: 12px; }
.transport { padding: 6px 14px 12px 14px; }
.inspector { padding: 18px; }
.speed-row { padding: 12px 12px 10px 12px; }
.lua-view, .lua-view text { border-radius: 6px; }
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

/// Space a widget away from its neighbours.
pub fn pane(widget: &impl IsA<gtk::Widget>, gap: i32) {
    let w = widget.upcast_ref::<gtk::Widget>();
    w.set_margin_top(gap);
    w.set_margin_bottom(gap);
    w.set_margin_start(gap);
    w.set_margin_end(gap);
    w.set_overflow(gtk::Overflow::Hidden);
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
