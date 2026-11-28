//! Visual identity (dark, Hyprland-like teal → violet accent) and the home dashboard.
use adw::prelude::*;
use std::cell::RefCell;

const CSS: &str = r#"
@define-color accent_bg_color #3fb8e0;
@define-color accent_color #5fd0f5;
@define-color accent_fg_color #06121a;
@define-color hy_violet #9e73fa;
@define-color hy_teal #54cdf5;

window.background, .studio { background-color: #11131a; }
headerbar { background-color: #151821; box-shadow: none; border-bottom: 1px solid alpha(white, 0.06); }
.navigation-sidebar, .studio-sidebar { background-color: #141720; }
.navigation-sidebar > row { border-radius: 10px; margin: 1px 6px; }
.navigation-sidebar > row:selected {
  background-image: linear-gradient(90deg, alpha(@hy_teal, 0.22), alpha(@hy_violet, 0.16));
}
.sidebar-heading {
  font-size: 0.78em; font-weight: 800; letter-spacing: 0.08em; text-transform: uppercase;
  color: alpha(@hy_teal, 0.85); margin: 14px 14px 4px 14px;
}
.override-dot { color: @hy_teal; }

button.suggested-action, button.pill.suggested-action {
  background-image: linear-gradient(120deg, @hy_teal, @hy_violet);
  color: #0b0d14; font-weight: 700;
}
button.suggested-action:disabled { background-image: none; }

.card, .boxed-list, list.boxed-list { background-color: #1a1e29; border: 1px solid alpha(white, 0.05); }

.hero {
  border-radius: 18px; padding: 26px 28px;
  background-image: linear-gradient(125deg, alpha(@hy_teal, 0.20), alpha(@hy_violet, 0.22));
  border: 1px solid alpha(white, 0.07);
}
.hero-title { font-size: 1.9em; font-weight: 800; }
.section-title { font-weight: 800; font-size: 1.05em; margin-top: 6px; }

.tile {
  border-radius: 14px; padding: 14px 16px;
  background-color: #1a1e29; border: 1px solid alpha(white, 0.06);
  transition: all 160ms ease-out;
}
.tile:hover { background-color: #20263a; border-color: alpha(@hy_teal, 0.45); }
.tile .tile-icon { color: @hy_teal; }
.tile.featured {
  background-image: linear-gradient(135deg, alpha(@hy_teal, 0.28), alpha(@hy_violet, 0.30));
  border-color: alpha(@hy_teal, 0.5);
}
.tile.featured .tile-icon { color: white; }
.tile-title { font-weight: 700; }
.chip {
  border-radius: 999px; padding: 6px 14px; background-color: #1d2230;
  border: 1px solid alpha(white, 0.06);
}
.chip:hover { border-color: alpha(@hy_violet, 0.6); background-color: #252b3d; }

.stage-card { background-color: #0c0d12; }
.stage { margin: 14px; }
.transport { padding: 8px 16px 14px 16px; }
.inspector { padding: 18px; }
.lua-view, .lua-view text { background-color: #0e1016; color: #cfe8ff; border-radius: 8px; }
.speed-row { padding: 12px 12px 10px 12px; }
.live-toggle { padding: 0 8px; }
.status-bar { padding: 8px 24px; border-top: 1px solid alpha(white, 0.05); background-color: #131620; }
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

thread_local! {
    static CATEGORIES: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
}
pub fn set_categories(names: Vec<String>) {
    CATEGORIES.with(|c| *c.borrow_mut() = names);
}

const STUDIOS: &[(&str, &str, &str, &str)] = &[
    (
        "Animation Studio",
        "Preview every animation live, pick curves and styles, try them on Hyprland",
        "media-playback-start-symbolic",
        "win.animation-studio",
    ),
    (
        "Keybindings",
        "Record shortcuts and pick dispatchers from forms",
        "input-keyboard-symbolic",
        "win.bindings",
    ),
    (
        "Window Rules",
        "Match windows and layers, then set effects",
        "view-paged-symbolic",
        "win.rules",
    ),
    (
        "Workspaces",
        "Per-workspace layouts, gaps and monitors",
        "view-grid-symbolic",
        "win.workspaces",
    ),
    (
        "Monitors",
        "Arrange outputs, resolution, scale and HDR",
        "video-display-symbolic",
        "win.monitors",
    ),
    (
        "Input Devices",
        "Keyboard layouts, touchpads, tablets",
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
        "Curve Editor",
        "Fine-grained Bézier and spring declarations",
        "document-edit-symbolic",
        "win.animations",
    ),
];

fn tile(title: &str, subtitle: &str, icon: &str, action: &str, featured: bool) -> gtk::Button {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let img = gtk::Image::from_icon_name(icon);
    img.set_pixel_size(24);
    img.set_halign(gtk::Align::Start);
    img.add_css_class("tile-icon");
    let t = gtk::Label::builder().label(title).xalign(0.).build();
    t.add_css_class("tile-title");
    let s = gtk::Label::builder()
        .label(subtitle)
        .xalign(0.)
        .wrap(true)
        .max_width_chars(28)
        .build();
    s.add_css_class("caption");
    s.add_css_class("dim-label");
    b.append(&img);
    b.append(&t);
    b.append(&s);
    let button = gtk::Button::builder()
        .child(&b)
        .action_name(action)
        .tooltip_text(subtitle)
        .build();
    button.add_css_class("tile");
    button.add_css_class("flat");
    if featured {
        button.add_css_class("featured");
    }
    button.update_property(&[gtk::accessible::Property::Label(title)]);
    button
}

/// Landing page shown when no setting is selected.
pub fn home(panel: &gtk::Box) {
    while let Some(w) = panel.first_child() {
        panel.remove(&w);
    }
    let hero = gtk::Box::new(gtk::Orientation::Vertical, 8);
    hero.add_css_class("hero");
    let title = gtk::Label::builder()
        .label("Make Hyprland yours")
        .xalign(0.)
        .wrap(true)
        .build();
    title.add_css_class("hero-title");
    let body = gtk::Label::builder()
        .label("Every option, graphically. Pick a studio below, or search any setting on the left. Changes go into a draft — try them live, then export Lua when you’re happy.")
        .xalign(0.)
        .wrap(true)
        .build();
    body.add_css_class("dim-label");
    let cta = gtk::Button::builder()
        .label("Open Animation Studio")
        .action_name("win.animation-studio")
        .halign(gtk::Align::Start)
        .margin_top(8)
        .build();
    cta.add_css_class("pill");
    cta.add_css_class("suggested-action");
    hero.append(&title);
    hero.append(&body);
    hero.append(&cta);
    panel.append(&hero);

    let studios = gtk::Label::builder().label("Studios").xalign(0.).build();
    studios.add_css_class("section-title");
    panel.append(&studios);
    let grid = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(3)
        .column_spacing(10)
        .row_spacing(10)
        .build();
    for (i, (t, s, icon, action)) in STUDIOS.iter().enumerate() {
        grid.append(&tile(t, s, icon, action, i == 0));
    }
    panel.append(&grid);

    let cats = gtk::Label::builder()
        .label("Browse settings")
        .xalign(0.)
        .build();
    cats.add_css_class("section-title");
    panel.append(&cats);
    let chips = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .column_spacing(6)
        .row_spacing(6)
        .max_children_per_line(8)
        .build();
    CATEGORIES.with(|c| {
        for (i, name) in c.borrow().iter().enumerate() {
            let b = gtk::Button::builder()
                .label(name)
                .action_name("win.category")
                .action_target(&((i as u32 + 1).to_variant()))
                .build();
            b.add_css_class("chip");
            b.add_css_class("flat");
            chips.append(&b);
        }
    });
    panel.append(&chips);
}
