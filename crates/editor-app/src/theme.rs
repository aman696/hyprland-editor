//! Visual style: the app's own dark theme over native GTK widgets, plus the
//! home page and a few layout helpers.
use adw::prelude::*;

const CSS: &str = r#"
/* The app's own dark theme: libadwaita's named colours redefined, plus cards,
   chips and a stronger type hierarchy. Widgets underneath stay native GTK. */
@define-color accent_color #7aa2f7;
@define-color accent_bg_color #5a7fd6;
@define-color accent_fg_color #ffffff;
@define-color window_bg_color #14141b;
@define-color window_fg_color #e2e4ef;
@define-color view_bg_color #1a1a23;
@define-color view_fg_color #e2e4ef;
@define-color headerbar_bg_color #101016;
@define-color headerbar_fg_color #e2e4ef;
@define-color headerbar_border_color #262633;
@define-color headerbar_shade_color rgba(0, 0, 0, 0.4);
@define-color card_bg_color #1f1f2b;
@define-color card_fg_color #e2e4ef;
@define-color card_shade_color rgba(0, 0, 0, 0.45);
@define-color popover_bg_color #22222f;
@define-color popover_fg_color #e2e4ef;
@define-color dialog_bg_color #1a1a23;
@define-color dialog_fg_color #e2e4ef;
@define-color sidebar_bg_color #101016;
@define-color success_color #9ece6a;
@define-color warning_color #e0af68;
@define-color error_color #f7768e;
@define-color destructive_bg_color #c0465a;

window, .background { background-color: @window_bg_color; }
headerbar { box-shadow: inset 0 -1px @headerbar_border_color; }

/* Cards: rounded, lifted surfaces for every boxed list. */
.boxed-list, list.boxed-list, .card {
  background-color: @card_bg_color;
  border-radius: 12px;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.35), 0 6px 18px rgba(0, 0, 0, 0.25);
  border: 1px solid rgba(255, 255, 255, 0.05);
}
preferencesgroup > box > box.header .title,
preferencesgroup .header > .title { font-size: 1.15em; font-weight: 700; }
preferencesgroup .header > .description { opacity: 0.65; }
preferencespage > scrolledwindow > viewport > clamp > box { margin-top: 12px; }
button.suggested-action { border-radius: 8px; font-weight: 700; }

/* Group switch (Hyprland | Desktop). */
.segmented { background-color: rgba(255, 255, 255, 0.06); border-radius: 10px; padding: 3px; }
.segmented > button {
  border-radius: 8px; padding: 4px 18px; font-weight: 700;
  background: none; box-shadow: none; color: alpha(@window_fg_color, 0.7);
}
.segmented > button:checked { background-color: @accent_bg_color; color: @accent_fg_color; }

/* Section chips under the header. */
.chip-bar { background-color: @headerbar_bg_color; padding: 6px 16px 8px 16px;
  box-shadow: inset 0 -1px @headerbar_border_color; }
button.chip {
  border-radius: 999px; padding: 4px 14px; min-height: 0;
  background-color: rgba(255, 255, 255, 0.06); box-shadow: none;
  color: alpha(@window_fg_color, 0.8); font-weight: 600;
}
button.chip:hover { background-color: rgba(255, 255, 255, 0.11); }
button.chip:checked { background-color: alpha(@accent_color, 0.22); color: @accent_color; }

.numeric, .duration { font-feature-settings: "tnum"; }
.page-title { font-size: 1.8em; font-weight: 800; }
.page-lede { opacity: 0.7; }
.modified-dot {
  min-width: 7px; min-height: 7px; border-radius: 7px;
  background-color: @accent_bg_color;
  margin: 0 6px;
}
.group-heading { font-weight: 700; font-size: 0.86em; opacity: 0.7; margin: 14px 14px 4px 14px; }
.stage-pane { background-color: #0d0d12; border-radius: 12px; }
.transport { padding: 6px 14px 12px 14px; }
.inspector { padding: 18px; }
.speed-row { padding: 12px 12px 10px 12px; }
.lua-view, .lua-view text { border-radius: 6px; }
.status-bar { padding: 8px 18px; }
"#;

pub fn install() {
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            // Above the user's ~/.config/gtk-4.0/gtk.css (what matugen, pywal
            // and similar tools write), which would otherwise recolour the app.
            gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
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
    /// The newest backup of old configs (from Make It My Config), if any.
    pub backup: Option<String>,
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

    // Start: the guided setup, import, or where the draft stands.
    let start = adw::PreferencesGroup::new();
    let setup = row(
        "Set Up Your Desktop",
        "Pick a look, your apps, a bar, a wallpaper and a lock screen in a few steps. Your current files are backed up first.",
        "applications-system-symbolic",
    );
    setup.set_widget_name("home-setup");
    let go = gtk::Button::with_label("Start");
    go.set_valign(gtk::Align::Center);
    go.set_action_name(Some("win.setup"));
    if overview.source.is_none() {
        go.add_css_class("suggested-action");
    }
    setup.add_suffix(&go);
    setup.set_activatable_widget(Some(&go));
    start.add(&setup);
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
        Some(path) if crate::scratch::is_staging(path) => {
            let r = row(
                "Designing from scratch",
                &format!(
                    "{}. Hyprland still runs your old config. When this one is ready, Apply, then Make It My Config: your old files move into a backup and this becomes your config.",
                    match overview.changes {
                        0 => "Nothing to apply".to_string(),
                        1 => "1 change to apply".to_string(),
                        n => format!("{n} changes to apply"),
                    }
                ),
                "document-new-symbolic",
            );
            (r, "Make It My Config…", "win.make-mine")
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
    if overview.modules {
        go.add_css_class("suggested-action");
    }
    status.add_suffix(&go);
    status.set_activatable_widget(Some(&go));
    start.add(&status);
    if overview
        .source
        .as_deref()
        .is_none_or(|p| !crate::scratch::is_staging(p))
    {
        let r = row(
            "Design from scratch",
            "Start from Hyprland's own default config and build your desktop from there. Nothing changes until you make it your config.",
            "document-new-symbolic",
        );
        r.set_widget_name("home-start-scratch");
        let go = gtk::Button::with_label("Start From Scratch…");
        go.set_valign(gtk::Align::Center);
        go.set_action_name(Some("win.start-scratch"));
        r.add_suffix(&go);
        r.set_activatable_widget(Some(&go));
        start.add(&r);
    }
    if let Some(backup) = &overview.backup {
        let r = row(
            "Your old configs are in a backup",
            &format!("{backup}. Delete it once your new config works the way you want."),
            "folder-symbolic",
        );
        r.set_widget_name("home-old-backup");
        for (label, action, destructive) in [
            ("Restore…", "win.restore-old", false),
            ("Delete Backup…", "win.delete-old", true),
        ] {
            let b = gtk::Button::with_label(label);
            b.set_valign(gtk::Align::Center);
            b.set_action_name(Some(action));
            if destructive {
                b.add_css_class("destructive-action");
            }
            r.add_suffix(&b);
        }
        start.add(&r);
    }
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
