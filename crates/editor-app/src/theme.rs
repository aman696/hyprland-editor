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

const EDITORS: &[(&str, &str, &str, &str)] = &[
    (
        "Animation Studio",
        "Watch every animation play, then change its curve, speed and style",
        "media-playback-start-symbolic",
        "win.animation-studio",
    ),
    (
        "Keybindings",
        "Record shortcuts and choose what they do",
        "input-keyboard-symbolic",
        "win.bindings",
    ),
    (
        "Window rules",
        "Match windows or layers and change how they behave",
        "view-paged-symbolic",
        "win.rules",
    ),
    (
        "Workspaces",
        "Layout, gaps and monitor for each workspace",
        "view-grid-symbolic",
        "win.workspaces",
    ),
    (
        "Monitors",
        "Resolution, scale, position and HDR",
        "video-display-symbolic",
        "win.monitors",
    ),
    (
        "Input devices",
        "Keyboard layouts, touchpads and tablets",
        "input-mouse-symbolic",
        "win.devices",
    ),
    (
        "Gestures",
        "Touchpad swipes and their actions",
        "input-touchpad-symbolic",
        "win.gestures",
    ),
    (
        "Curves and declarations",
        "Edit Bézier and spring curves by hand",
        "document-edit-symbolic",
        "win.animations",
    ),
];

/// Landing page shown when no setting is selected.
pub fn home(panel: &gtk::Box) {
    while let Some(w) = panel.first_child() {
        panel.remove(&w);
    }
    let title = gtk::Label::builder()
        .label("What do you want to change?")
        .xalign(0.)
        .wrap(true)
        .build();
    title.add_css_class("page-title");
    let lede = gtk::Label::builder()
        .label("Edits collect in a draft. Try the draft on your running Hyprland whenever you like; your config files stay as they are until you export.")
        .xalign(0.)
        .wrap(true)
        .max_width_chars(72)
        .build();
    lede.add_css_class("page-lede");
    panel.append(&title);
    panel.append(&lede);

    let editors = adw::PreferencesGroup::builder()
        .title("Open an editor")
        .build();
    for (name, subtitle, icon, action) in EDITORS {
        let row = adw::ActionRow::builder()
            .title(*name)
            .subtitle(*subtitle)
            .activatable(true)
            .action_name(*action)
            .build();
        row.add_css_class("editor-row");
        let img = gtk::Image::from_icon_name(icon);
        img.add_css_class("editor-icon");
        row.add_prefix(&img);
        row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        editors.add(&row);
    }
    panel.append(&editors);

    let browse = adw::PreferencesGroup::builder()
        .title("Browse settings")
        .description("Every option Hyprland has, grouped the way its config is.")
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
            row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
            browse.add(&row);
        }
    });
    panel.append(&browse);
}
