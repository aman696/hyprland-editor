//! Animation Studio: every animation node in one place with a live, simulated preview,
//! quick profiles and an opt-in "Live on Hyprland" mode that evals the generated
//! animation Lua on the running compositor (reverted with a config reload).
use super::{summary, theme, Shared};
use crate::preview::{self, Anim, Motion, Scenario};
use adw::prelude::*;
use hyprland_editor_core::{
    animation::{self, Curve, CurveKind, Declaration, Draft, Node, Operation},
    Value,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
    time::Instant,
};

const GROUPS: &[(&str, &[&str])] = &[
    (
        "Windows",
        &["windows", "windowsIn", "windowsOut", "windowsMove"],
    ),
    (
        "Workspaces",
        &[
            "workspaces",
            "workspacesIn",
            "workspacesOut",
            "specialWorkspace",
            "specialWorkspaceIn",
            "specialWorkspaceOut",
        ],
    ),
    ("Panels and layers", &["layers", "layersIn", "layersOut"]),
    (
        "Fades",
        &[
            "fade",
            "fadeIn",
            "fadeOut",
            "fadeSwitch",
            "fadeShadow",
            "fadeGlow",
            "fadeDim",
            "fadeLayers",
            "fadeLayersIn",
            "fadeLayersOut",
            "fadePopups",
            "fadePopupsIn",
            "fadePopupsOut",
            "fadeDpms",
        ],
    ),
    (
        "Borders",
        &["border", "borderangle", "shadowangle", "glowangle"],
    ),
    ("Other", &["global", "zoomFactor", "monitorAdded"]),
];

fn describe(node: &str) -> &'static str {
    match node {
        "global" => "Root of every animation. Everything inherits from here unless overridden.",
        "windows" => "Parent of all window animations.",
        "windowsIn" => "A window opening.",
        "windowsOut" => "A window closing.",
        "windowsMove" => "Windows moving or resizing in the layout.",
        "workspaces" => "Parent of workspace switching.",
        "workspacesIn" => "The workspace you switch to.",
        "workspacesOut" => "The workspace you leave.",
        "specialWorkspace" => "The special (scratchpad) workspace.",
        "specialWorkspaceIn" => "Showing the special workspace.",
        "specialWorkspaceOut" => "Hiding the special workspace.",
        "layers" => "Bars, launchers and notifications (layer surfaces).",
        "layersIn" => "A layer surface appearing.",
        "layersOut" => "A layer surface disappearing.",
        "fade" => "Parent of all fades.",
        "fadeIn" => "Fade-in when a window opens.",
        "fadeOut" => "Fade-out when a window closes.",
        "fadeSwitch" => "Opacity change when focus moves.",
        "fadeShadow" => "Shadow change when focus moves.",
        "fadeGlow" => "Glow change when focus moves.",
        "fadeDim" => "Dimming of inactive windows.",
        "fadeLayers" => "Parent of layer fades.",
        "fadeLayersIn" => "Layer surface fade-in.",
        "fadeLayersOut" => "Layer surface fade-out.",
        "fadePopups" => "Parent of popup fades.",
        "fadePopupsIn" => "Popup menu fade-in.",
        "fadePopupsOut" => "Popup menu fade-out.",
        "fadeDpms" => "Screen fading off and on (DPMS).",
        "border" => "Border color transitions.",
        "borderangle" => "Rotating gradient border angle. Style: loop or once.",
        "shadowangle" => "Rotating shadow gradient angle.",
        "glowangle" => "Rotating glow gradient angle.",
        "zoomFactor" => "Cursor zoom changes.",
        "monitorAdded" => "A monitor being connected.",
        _ => "",
    }
}

fn styles(node: &str) -> &'static [&'static str] {
    if node.starts_with("window") {
        &[
            "",
            "slide",
            "slide left",
            "slide right",
            "slide top",
            "slide bottom",
            "popin 50%",
            "popin 80%",
            "popin 90%",
            "gnomed",
        ]
    } else if node.starts_with("workspaces") || node.starts_with("specialWorkspace") {
        &[
            "",
            "slide",
            "slidevert",
            "fade",
            "slidefade 10%",
            "slidefade 20%",
            "slidefadevert 20%",
        ]
    } else if node.starts_with("layers") {
        &["", "slide", "popin 80%", "fade"]
    } else if node.ends_with("angle") {
        &["", "loop", "once"]
    } else {
        &[]
    }
}

pub struct Preset {
    pub name: &'static str,
    pub curve: CurveKind,
}
fn f(v: f64) -> Value {
    Value::Float(v)
}
fn bez(a: f64, b: f64, c: f64, d: f64) -> CurveKind {
    CurveKind::Bezier {
        points: [[f(a), f(b)], [f(c), f(d)]],
    }
}
fn spring(k: f64, d: f64, m: f64) -> CurveKind {
    CurveKind::Spring {
        stiffness: f(k),
        damping: f(d),
        mass: f(m),
        dampening_alias: true,
    }
}
pub fn presets() -> Vec<Preset> {
    vec![
        Preset {
            name: "easeOutQuint",
            curve: bez(0.23, 1., 0.32, 1.),
        },
        Preset {
            name: "easeInOutCubic",
            curve: bez(0.65, 0.05, 0.36, 1.),
        },
        Preset {
            name: "overshot",
            curve: bez(0.05, 0.9, 0.1, 1.05),
        },
        Preset {
            name: "easeOutBack",
            curve: bez(0.34, 1.56, 0.64, 1.),
        },
        Preset {
            name: "snappy",
            curve: bez(0.4, 0., 0.2, 1.),
        },
        Preset {
            name: "almostLinear",
            curve: bez(0.5, 0.5, 0.75, 1.),
        },
        Preset {
            name: "springBouncy",
            curve: spring(220., 11., 1.),
        },
        Preset {
            name: "springGentle",
            curve: spring(120., 20., 1.),
        },
        Preset {
            name: "springSnappy",
            curve: spring(420., 36., 1.),
        },
    ]
}

/// Name of the curve reference as shown in the curve picker (springs prefixed).
fn curve_label(kind_spring: bool, name: &str) -> String {
    if kind_spring {
        format!("spring:{name}")
    } else {
        name.to_string()
    }
}

struct Curves {
    beziers: BTreeMap<String, ([f64; 2], [f64; 2])>,
    springs: BTreeMap<String, (f64, f64, f64)>,
}
fn curves(draft: &Draft) -> Curves {
    let mut c = Curves {
        beziers: BTreeMap::from([
            ("default".into(), ([0., 0.75], [0.15, 1.])),
            ("linear".into(), ([0., 0.], [1., 1.])),
        ]),
        springs: BTreeMap::from([("default".into(), (250., 25., 1.))]),
    };
    let n = |v: &Value| animation::number(v, true).unwrap_or(0.);
    for d in &draft.declarations {
        if let Operation::Curve(curve) = &d.operation {
            match &curve.shape {
                CurveKind::Bezier { points } => {
                    c.beziers.insert(
                        curve.name.clone(),
                        (
                            [n(&points[0][0]), n(&points[0][1])],
                            [n(&points[1][0]), n(&points[1][1])],
                        ),
                    );
                }
                CurveKind::Spring {
                    stiffness,
                    damping,
                    mass,
                    ..
                } => {
                    c.springs
                        .insert(curve.name.clone(), (n(stiffness), n(damping), n(mass)));
                }
            }
        }
    }
    c
}
fn motion(c: &Curves, effective: &animation::Effective) -> Motion {
    if !effective.enabled {
        return Motion::Instant;
    }
    if let Some(name) = effective.curve.strip_prefix("spring:") {
        let (k, d, m) = c.springs.get(name).copied().unwrap_or((250., 25., 1.));
        return Motion::spring(k, d, m);
    }
    let (p1, p2) = c
        .beziers
        .get(&effective.curve)
        .copied()
        .unwrap_or(([0., 0.75], [0.15, 1.]));
    Motion::Bezier {
        p1,
        p2,
        ms: effective.speed * 100.,
    }
}

fn unique_id(draft: &Draft, base: &str) -> String {
    let base: String = base
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(48)
        .collect();
    (0..)
        .map(|n| {
            if n == 0 {
                base.clone()
            } else {
                format!("{base}-{n}")
            }
        })
        .find(|id| draft.declarations.iter().all(|d| d.id != *id))
        .unwrap()
}

fn ensure_preset(draft: &mut Draft, preset: &Preset) {
    let spring = matches!(preset.curve, CurveKind::Spring { .. });
    let exists = draft.declarations.iter().any(|d| {
        matches!(&d.operation, Operation::Curve(c)
            if c.name == preset.name && matches!(c.shape, CurveKind::Spring{..}) == spring)
    });
    if !exists {
        let id = unique_id(draft, &format!("curve-{}", preset.name));
        draft.declarations.insert(
            0,
            Declaration {
                legacy: false,
                id,
                operation: Operation::Curve(Curve {
                    name: preset.name.into(),
                    shape: preset.curve.clone(),
                }),
            },
        );
    }
}

fn own_node<'a>(draft: &'a Draft, leaf: &str) -> Option<&'a Node> {
    draft
        .declarations
        .iter()
        .rev()
        .find_map(|d| match &d.operation {
            Operation::Node(n) if n.leaf == leaf => Some(n),
            _ => None,
        })
}

/// Edit the node's override, creating one seeded from the inherited values if needed.
fn edit_node(draft: &mut Draft, version: &str, leaf: &str, change: impl FnOnce(&mut Node)) {
    let index = draft
        .declarations
        .iter()
        .rposition(|d| matches!(&d.operation, Operation::Node(n) if n.leaf == leaf));
    let index = match index {
        Some(i) => i,
        None => {
            let mut node = Node::new(leaf);
            if let Ok(resolved) = draft.resolve(version) {
                if let Some(r) = resolved.get(leaf) {
                    let e = &r.value;
                    node.enabled = Value::Bool(e.enabled);
                    node.speed = Some(Value::Float(e.speed));
                    if let Some(name) = e.curve.strip_prefix("spring:") {
                        node.bezier = None;
                        node.spring = Some(name.into());
                    } else {
                        node.bezier = Some(e.curve.clone());
                    }
                    node.style = (!e.style.is_empty()).then(|| e.style.clone());
                }
            }
            let id = unique_id(draft, &format!("anim-{leaf}"));
            draft.declarations.push(Declaration {
                legacy: false,
                id,
                operation: Operation::Node(node),
            });
            draft.declarations.len() - 1
        }
    };
    if let Operation::Node(n) = &mut draft.declarations[index].operation {
        change(n);
        if n.speed.is_none() {
            n.speed = Some(Value::Float(8.));
        }
    }
}

/// Put every declaration in the draft's source mode. A native `hyprland.conf` draft has
/// no spring codec, so spring references become the `overshot` Bézier there.
pub fn to_mode(draft: &mut Draft, legacy: bool) {
    if legacy {
        let springs = draft.declarations.iter().any(|d| match &d.operation {
            Operation::Node(n) => n.spring.is_some(),
            Operation::Curve(c) => matches!(c.shape, CurveKind::Spring { .. }),
        });
        if springs {
            draft
                .declarations
                .retain(|d| !matches!(&d.operation, Operation::Curve(c) if matches!(c.shape, CurveKind::Spring { .. })));
            if let Some(p) = presets().into_iter().find(|p| p.name == "overshot") {
                ensure_preset(draft, &p);
            }
            for d in &mut draft.declarations {
                if let Operation::Node(n) = &mut d.operation {
                    if n.spring.take().is_some() {
                        n.bezier = Some("overshot".into());
                    }
                }
            }
        }
    }
    for d in &mut draft.declarations {
        d.legacy = legacy;
    }
}

/// Whole-tree animation profiles for a quick starting point.
pub fn profile(name: &str) -> Draft {
    let mut d = Draft::default();
    let all = presets();
    let p = |n: &str| all.iter().find(|p| p.name == n).unwrap();
    let set = |d: &mut Draft, leaf: &str, enabled: bool, speed: f64, curve: &str, style: &str| {
        let spring = curve.strip_prefix("spring:");
        let node = Node {
            leaf: leaf.into(),
            enabled: Value::Bool(enabled),
            speed: Some(Value::Float(speed)),
            bezier: if spring.is_some() {
                None
            } else {
                Some(curve.into())
            },
            spring: spring.map(Into::into),
            style: (!style.is_empty()).then(|| style.into()),
        };
        let id = unique_id(d, &format!("anim-{leaf}"));
        d.declarations.push(Declaration {
            legacy: false,
            id,
            operation: Operation::Node(node),
        });
    };
    match name {
        "Smooth" => {
            ensure_preset(&mut d, p("easeOutQuint"));
            ensure_preset(&mut d, p("easeInOutCubic"));
            set(&mut d, "global", true, 10., "default", "");
            set(&mut d, "windowsIn", true, 4.5, "easeOutQuint", "popin 87%");
            set(
                &mut d,
                "windowsOut",
                true,
                2.5,
                "easeInOutCubic",
                "popin 87%",
            );
            set(&mut d, "windowsMove", true, 4.8, "easeOutQuint", "");
            set(&mut d, "fade", true, 3., "easeOutQuint", "");
            set(&mut d, "layers", true, 3.8, "easeOutQuint", "");
            set(
                &mut d,
                "workspaces",
                true,
                4.5,
                "easeOutQuint",
                "slidefade 20%",
            );
            set(&mut d, "border", true, 5.4, "easeOutQuint", "");
        }
        "Snappy" => {
            ensure_preset(&mut d, p("snappy"));
            set(&mut d, "global", true, 4., "snappy", "");
            set(&mut d, "windows", true, 2.5, "snappy", "popin 90%");
            set(&mut d, "fade", true, 1.5, "snappy", "");
            set(&mut d, "layers", true, 2., "snappy", "fade");
            set(&mut d, "workspaces", true, 2.5, "snappy", "slide");
        }
        "Bouncy" => {
            ensure_preset(&mut d, p("overshot"));
            ensure_preset(&mut d, p("springBouncy"));
            set(&mut d, "global", true, 8., "default", "");
            set(
                &mut d,
                "windowsIn",
                true,
                6.,
                "spring:springBouncy",
                "popin 60%",
            );
            set(&mut d, "windowsOut", true, 4., "overshot", "popin 80%");
            set(&mut d, "windowsMove", true, 6., "spring:springBouncy", "");
            set(&mut d, "workspaces", true, 6., "overshot", "slide");
            set(&mut d, "layers", true, 5., "overshot", "slide");
        }
        "Slide" => {
            ensure_preset(&mut d, p("easeOutBack"));
            ensure_preset(&mut d, p("easeOutQuint"));
            set(&mut d, "windows", true, 5., "easeOutBack", "slide");
            set(&mut d, "workspaces", true, 5., "easeOutQuint", "slidevert");
            set(&mut d, "layers", true, 4., "easeOutQuint", "slide");
            set(&mut d, "borderangle", true, 80., "linear", "loop");
        }
        _ => {
            set(&mut d, "global", false, 1., "default", "");
        }
    }
    d
}
pub const PROFILES: [&str; 5] = ["Smooth", "Snappy", "Bouncy", "Slide", "Off"];

struct Studio {
    legacy: bool,
    draft: RefCell<Draft>,
    committed: RefCell<Draft>,
    version: String,
    node: RefCell<String>,
    anims: RefCell<Vec<Anim>>,
    scenario: Cell<Scenario>,
    start: Cell<Instant>,
    clock: Cell<f64>,
    last: Cell<Instant>,
    playing: Cell<bool>,
    slow: Cell<bool>,
    syncing: Cell<bool>,
    live: Cell<bool>,
    live_generation: Cell<u64>,
}
impl Studio {
    fn recompute(&self) {
        let scenario = Scenario::for_node(&self.node.borrow());
        let Some(anims) = scenario_anims(&self.draft.borrow(), &self.version, scenario) else {
            return;
        };
        self.scenario.set(scenario);
        *self.anims.borrow_mut() = anims;
        self.clock.set(0.);
    }
    fn tick(&self) -> f64 {
        let now = Instant::now();
        let dt = now.duration_since(self.last.get()).as_secs_f64() * 1000.;
        self.last.set(now);
        if self.playing.get() {
            let rate = if self.slow.get() { 0.25 } else { 1. };
            self.clock.set(self.clock.get() + dt.min(100.) * rate);
        }
        self.clock.get()
    }
}

fn row_summary(draft: &Draft, version: &str, leaf: &str) -> String {
    let Ok(resolved) = draft.resolve(version) else {
        return String::new();
    };
    let Some(r) = resolved.get(leaf) else {
        return String::new();
    };
    let e = &r.value;
    let mut text = if !e.enabled {
        "Off".to_string()
    } else if let Some(spring) = e.curve.strip_prefix("spring:") {
        format!("Spring {spring}")
    } else {
        format!("{} ms, {}", (e.speed * 100.).round(), e.curve)
    };
    if e.enabled && !e.style.is_empty() {
        text.push_str(&format!(", {}", e.style));
    }
    if r.origin != leaf {
        text.push_str(&format!(" (from {})", r.origin));
    }
    text
}

pub fn scenario_anims(draft: &Draft, version: &str, scenario: Scenario) -> Option<Vec<Anim>> {
    let c = curves(draft);
    let resolved = draft.resolve(version).ok()?;
    Some(
        scenario
            .nodes()
            .iter()
            .map(|n| {
                resolved.get(*n).map_or_else(Anim::instant, |r| Anim {
                    motion: motion(&c, &r.value),
                    style: r.value.style.clone(),
                })
            })
            .collect(),
    )
}

pub fn open(parent: &adw::ApplicationWindow, state: &Shared, status: &gtk::Label) -> adw::Window {
    let version = state.borrow().draft.version.clone();
    let legacy = state.borrow().legacy_sources.contains_key(&version);
    let initial = {
        let s = state.borrow();
        s.animations.get(&version).cloned().unwrap_or_default()
    };
    let studio = Rc::new(Studio {
        draft: RefCell::new(initial.clone()),
        committed: RefCell::new(initial),
        legacy,
        version: version.clone(),
        node: RefCell::new("windowsIn".into()),
        anims: RefCell::new(vec![]),
        scenario: Cell::new(Scenario::OpenClose),
        start: Cell::new(Instant::now()),
        clock: Cell::new(0.),
        last: Cell::new(Instant::now()),
        playing: Cell::new(true),
        slow: Cell::new(false),
        syncing: Cell::new(false),
        live: Cell::new(false),
        live_generation: Cell::new(0),
    });
    let _ = studio.start.get();
    studio.recompute();

    let win = adw::Window::builder()
        .title("Animation Studio")
        .transient_for(parent)
        .modal(true)
        .default_width(1240)
        .default_height(820)
        .build();
    win.set_size_request(360, 480);
    win.add_css_class("studio");
    let toasts = adw::ToastOverlay::new();

    // ---------- header ----------
    let header = adw::HeaderBar::new();
    let title = adw::WindowTitle::new("Animation Studio", "");
    header.set_title_widget(Some(&title));
    let profiles = gtk::MenuButton::builder()
        .label("Presets")
        .tooltip_text("Replace the animation draft with a preset")
        .build();
    let profile_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    profile_box.set_margin_top(6);
    profile_box.set_margin_bottom(6);
    profile_box.set_margin_start(6);
    profile_box.set_margin_end(6);
    let popover = gtk::Popover::builder().child(&profile_box).build();
    profiles.set_popover(Some(&popover));
    header.pack_start(&profiles);
    let live_switch = gtk::Switch::builder()
        .valign(gtk::Align::Center)
        .tooltip_text("Send every change to the running Hyprland instantly")
        .build();
    let live_label = gtk::Label::new(Some("Live on Hyprland"));
    let live_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    live_box.append(&live_label);
    live_box.append(&live_switch);
    live_box.add_css_class("live-toggle");
    let revert = gtk::Button::builder()
        .icon_name("edit-undo-symbolic")
        .tooltip_text("Revert Hyprland to your config on disk (hyprctl reload)")
        .build();
    let save = gtk::Button::with_label("Save to Draft");
    save.add_css_class("suggested-action");
    save.set_sensitive(false);
    header.pack_end(&save);
    header.pack_end(&revert);
    header.pack_end(&live_box);

    // ---------- sidebar ----------
    let list = gtk::ListBox::new();
    list.add_css_class("navigation-sidebar");
    let mut leaves: Vec<(&str, &str)> = vec![];
    let known: Vec<String> = animation::catalogue(&version)
        .into_iter()
        .filter(|n| !n.internal)
        .map(|n| n.name)
        .collect();
    let subtitles: Rc<RefCell<Vec<(String, gtk::Label, gtk::Box)>>> = Rc::default();
    for (group, names) in GROUPS {
        for name in names.iter().filter(|n| known.iter().any(|k| k == *n)) {
            leaves.push((group, name));
            let row = gtk::ListBoxRow::new();
            row.set_widget_name(name);
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            b.set_margin_top(6);
            b.set_margin_bottom(6);
            b.set_margin_start(4);
            b.set_margin_end(4);
            let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
            texts.set_hexpand(true);
            let t = gtk::Label::builder()
                .label(*name)
                .xalign(0.)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            let sub = gtk::Label::builder()
                .xalign(0.)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            sub.add_css_class("caption");
            sub.add_css_class("dim-label");
            texts.append(&t);
            texts.append(&sub);
            let dot = gtk::Box::builder()
                .valign(gtk::Align::Center)
                .tooltip_text("Changed in your draft")
                .build();
            dot.add_css_class("modified-dot");
            b.append(&texts);
            b.append(&dot);
            row.set_child(Some(&b));
            list.append(&row);
            subtitles.borrow_mut().push((name.to_string(), sub, dot));
        }
    }
    let group_of: Rc<Vec<(String, String)>> = Rc::new(
        leaves
            .iter()
            .map(|(g, n)| (g.to_string(), n.to_string()))
            .collect(),
    );
    {
        let group_of = group_of.clone();
        list.set_header_func(move |row, before| {
            let name = row.widget_name();
            let group = |n: &str| {
                group_of
                    .iter()
                    .find(|(_, l)| l == n)
                    .map(|(g, _)| g.clone())
            };
            let mine = group(&name);
            let prev = before.and_then(|b| group(&b.widget_name()));
            if mine != prev {
                let l = gtk::Label::builder()
                    .label(mine.unwrap_or_default())
                    .xalign(0.)
                    .build();
                l.add_css_class("group-heading");
                row.set_header(Some(&l));
            } else {
                row.set_header(None::<&gtk::Widget>);
            }
        });
    }
    let refresh_list: Rc<dyn Fn()> = Rc::new({
        let studio = studio.clone();
        let subtitles = subtitles.clone();
        move || {
            let draft = studio.draft.borrow();
            for (leaf, label, dot) in subtitles.borrow().iter() {
                label.set_text(&row_summary(&draft, &studio.version, leaf));
                dot.set_visible(own_node(&draft, leaf).is_some());
            }
        }
    });
    refresh_list();
    let sidebar_scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    sidebar.append(&sidebar_scroll);
    sidebar.set_size_request(250, -1);

    // ---------- stage ----------
    let stage = gtk::DrawingArea::builder()
        .hexpand(true)
        .vexpand(true)
        .content_height(320)
        .build();
    stage.set_widget_name("animation-stage");
    stage.add_css_class("stage");
    {
        let studio = studio.clone();
        stage.set_draw_func(move |_, cr, w, h| {
            let t = studio.tick();
            let anims = studio.anims.borrow();
            preview::draw(
                cr,
                w as f64,
                h as f64,
                &preview::Frame {
                    scenario: studio.scenario.get(),
                    anims: &anims,
                    t,
                },
            );
        });
    }
    stage.add_tick_callback(|area, _| {
        area.queue_draw();
        gtk::glib::ControlFlow::Continue
    });
    let scenario_label = gtk::Label::builder().xalign(0.).hexpand(true).build();
    scenario_label.add_css_class("heading");
    let animations_on = gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations());
    studio.playing.set(animations_on);
    let play = gtk::ToggleButton::builder()
        .icon_name(if animations_on {
            "media-playback-pause-symbolic"
        } else {
            "media-playback-start-symbolic"
        })
        .tooltip_text("Play or pause the preview")
        .active(animations_on)
        .build();
    let replay = gtk::Button::builder()
        .icon_name("media-skip-backward-symbolic")
        .tooltip_text("Replay from the start")
        .build();
    let slow = gtk::ToggleButton::builder()
        .label("¼×")
        .tooltip_text("Slow motion")
        .build();
    for b in [
        play.upcast_ref::<gtk::Widget>(),
        replay.upcast_ref(),
        slow.upcast_ref(),
    ] {
        b.add_css_class("flat");
        b.add_css_class("circular");
    }
    let transport = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    transport.add_css_class("transport");
    transport.append(&scenario_label);
    transport.append(&slow);
    transport.append(&replay);
    transport.append(&play);
    {
        let studio = studio.clone();
        play.connect_toggled(move |b| {
            studio.playing.set(b.is_active());
            b.set_icon_name(if b.is_active() {
                "media-playback-pause-symbolic"
            } else {
                "media-playback-start-symbolic"
            });
        });
    }
    {
        let studio = studio.clone();
        replay.connect_clicked(move |_| studio.clock.set(0.));
    }
    {
        let studio = studio.clone();
        slow.connect_toggled(move |b| studio.slow.set(b.is_active()));
    }
    let stage_card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    stage_card.add_css_class("stage-pane");
    stage_card.set_focusable(false);
    stage_card.append(&stage);
    stage_card.append(&transport);

    // ---------- inspector ----------
    let node_title = gtk::Label::builder().xalign(0.).build();
    node_title.add_css_class("title-2");
    let node_desc = gtk::Label::builder().xalign(0.).wrap(true).build();
    node_desc.add_css_class("dim-label");
    let group = adw::PreferencesGroup::new();
    let override_row = adw::SwitchRow::builder()
        .title("Custom for this animation")
        .subtitle("Off = inherit from the parent animation")
        .build();
    let enabled_row = adw::SwitchRow::builder().title("Enabled").build();
    let speed = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.5, 100., 0.5);
    speed.set_hexpand(true);
    speed.set_size_request(180, -1);
    speed.set_draw_value(false);
    let speed_value = gtk::Label::new(None);
    speed_value.add_css_class("numeric");
    speed_value.set_width_chars(8);
    let speed_row = adw::PreferencesRow::builder().activatable(false).build();
    let speed_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    speed_box.add_css_class("speed-row");
    let speed_head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let speed_title = gtk::Label::builder()
        .label("Duration")
        .xalign(0.)
        .hexpand(true)
        .build();
    speed_head.append(&speed_title);
    speed_head.append(&speed_value);
    speed_box.append(&speed_head);
    speed_box.append(&speed);
    let speed_hint = gtk::Label::builder()
        .label("Speed × 100 ms. Springs set their own timing.")
        .xalign(0.)
        .build();
    speed_hint.add_css_class("caption");
    speed_hint.add_css_class("dim-label");
    speed_box.append(&speed_hint);
    speed_row.set_child(Some(&speed_box));
    let curve_model = gtk::StringList::new(&[]);
    let curve_row = adw::ComboRow::builder()
        .title("Curve")
        .model(&curve_model)
        .build();
    let style_model = gtk::StringList::new(&[]);
    let style_row = adw::ComboRow::builder()
        .title("Style")
        .model(&style_model)
        .build();
    group.add(&override_row);
    group.add(&enabled_row);
    group.add(&speed_row);
    group.add(&curve_row);
    group.add(&style_row);
    let plot = gtk::DrawingArea::builder()
        .content_height(120)
        .hexpand(true)
        .build();
    {
        let studio = studio.clone();
        plot.set_draw_func(move |_, cr, w, h| {
            let anims = studio.anims.borrow();
            let leaf = studio.node.borrow().clone();
            let scenario = studio.scenario.get();
            let index = scenario
                .nodes()
                .iter()
                .position(|n| *n == leaf)
                .unwrap_or(0);
            if let Some(a) = anims.get(index) {
                let tl = preview::timeline(scenario, &anims);
                let (_, local) = tl.locate(studio.clock.get());
                let d = a.motion.duration_ms().max(1.);
                preview::draw_curve(cr, w as f64, h as f64, &a.motion, Some(local / d));
            }
        });
    }
    plot.add_tick_callback(|area, _| {
        area.queue_draw();
        gtk::glib::ControlFlow::Continue
    });
    let plot_caption = gtk::Label::builder()
        .label(
            "Progress over time. A curve above the top line overshoots, which reads as a bounce.",
        )
        .xalign(0.)
        .wrap(true)
        .build();
    plot_caption.add_css_class("caption");
    plot_caption.add_css_class("dim-label");
    let lua_view = gtk::TextView::builder()
        .editable(false)
        .monospace(true)
        .wrap_mode(gtk::WrapMode::WordChar)
        .top_margin(8)
        .bottom_margin(8)
        .left_margin(8)
        .right_margin(8)
        .build();
    lua_view.add_css_class("lua-view");
    let lua_expander = gtk::Expander::builder()
        .label(if legacy {
            "Generated config"
        } else {
            "Generated Lua"
        })
        .child(
            &gtk::ScrolledWindow::builder()
                .child(&lua_view)
                .min_content_height(140)
                .max_content_height(260)
                .propagate_natural_height(true)
                .build(),
        )
        .build();
    let feedback = gtk::Label::builder().xalign(0.).wrap(true).build();
    feedback.add_css_class("error");
    feedback.set_visible(false);
    let inspector = gtk::Box::new(gtk::Orientation::Vertical, 14);
    inspector.add_css_class("inspector");
    inspector.append(&node_title);
    inspector.append(&node_desc);
    inspector.append(&group);
    inspector.append(&plot);
    inspector.append(&plot_caption);
    inspector.append(&feedback);
    inspector.append(&lua_expander);
    let inspector_scroll = gtk::ScrolledWindow::builder()
        .child(&inspector)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_width(340)
        .build();

    let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
    paned.set_start_child(Some(&stage_card));
    paned.set_end_child(Some(&inspector_scroll));
    paned.set_resize_end_child(false);
    paned.set_shrink_end_child(false);
    paned.set_position(760);
    theme::pane(&sidebar, 6);
    sidebar.set_margin_end(0);
    theme::pane(&stage_card, 3);
    theme::pane(&inspector_scroll, 3);
    paned.set_margin_top(3);
    paned.set_margin_bottom(3);
    paned.set_margin_end(3);
    let main = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    main.set_vexpand(true);
    main.append(&sidebar);
    main.append(&paned);
    paned.set_hexpand(true);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&header);
    root.append(&main);
    toasts.set_child(Some(&root));
    win.set_content(Some(&toasts));

    // Narrow windows: stack the inspector under the stage and hide the sidebar list.
    let bp = adw::Breakpoint::new(adw::BreakpointCondition::parse("max-width: 900sp").unwrap());
    bp.add_setters(&[(
        &paned,
        "orientation",
        &gtk::Orientation::Vertical.to_value(),
    )]);
    bp.add_setters(&[(&live_label, "visible", &false.to_value())]);
    win.add_breakpoint(bp);
    let bp2 = adw::Breakpoint::new(adw::BreakpointCondition::parse("max-width: 640sp").unwrap());
    bp2.add_setters(&[(&sidebar, "visible", &false.to_value())]);
    bp2.add_setters(&[(
        &paned,
        "orientation",
        &gtk::Orientation::Vertical.to_value(),
    )]);
    win.add_breakpoint(bp2);

    // ---------- syncing widgets from the model ----------
    let curve_names: Rc<RefCell<Vec<String>>> = Rc::default();
    let sync: Rc<dyn Fn()> = Rc::new({
        let studio = studio.clone();
        let node_title = node_title.clone();
        let node_desc = node_desc.clone();
        let override_row = override_row.clone();
        let enabled_row = enabled_row.clone();
        let speed = speed.clone();
        let speed_value = speed_value.clone();
        let speed_row = speed_row.clone();
        let curve_row = curve_row.clone();
        let curve_model = curve_model.clone();
        let style_row = style_row.clone();
        let style_model = style_model.clone();
        let scenario_label = scenario_label.clone();
        let lua_view = lua_view.clone();
        let curve_names = curve_names.clone();
        let save = save.clone();
        let refresh_list = refresh_list.clone();
        let feedback = feedback.clone();
        move || {
            studio.syncing.set(true);
            let leaf = studio.node.borrow().clone();
            let draft = studio.draft.borrow().clone();
            node_title.set_text(&leaf);
            node_desc.set_text(describe(&leaf));
            let own = own_node(&draft, &leaf).cloned();
            let resolved = draft.resolve(&studio.version).ok();
            let eff = resolved
                .as_ref()
                .and_then(|r| r.get(&leaf))
                .map(|r| (r.value.clone(), r.origin.clone()));
            override_row.set_active(own.is_some());
            if let Some((_, origin)) = &eff {
                override_row.set_subtitle(&if own.is_some() {
                    "Changed in your draft. Turn off to inherit again.".to_string()
                } else {
                    format!("Inherited from {origin}. Changing anything below makes it custom.")
                });
            }
            let editable = true;
            let (e, _) = eff.unwrap_or((
                animation::Effective {
                    enabled: true,
                    speed: 8.,
                    curve: "default".into(),
                    style: String::new(),
                },
                String::new(),
            ));
            enabled_row.set_active(e.enabled);
            speed.set_value(e.speed);
            speed_value.set_text(&format!("{} ms", (e.speed * 100.).round()));
            let is_spring = e.curve.starts_with("spring:");
            for w in [
                enabled_row.upcast_ref::<gtk::Widget>(),
                speed_row.upcast_ref(),
                curve_row.upcast_ref(),
                style_row.upcast_ref(),
            ] {
                w.set_sensitive(editable);
            }
            speed_row.set_sensitive(editable && e.enabled && !is_spring);
            curve_row.set_sensitive(editable && e.enabled);
            // curve list: defined curves then presets not yet defined
            let c = curves(&draft);
            let mut names: Vec<String> = c.beziers.keys().cloned().collect();
            if !studio.legacy {
                names.extend(c.springs.keys().map(|n| curve_label(true, n)));
            }
            let defined = names.clone();
            for p in presets()
                .into_iter()
                .filter(|p| !(studio.legacy && matches!(p.curve, CurveKind::Spring { .. })))
            {
                let l = curve_label(matches!(p.curve, CurveKind::Spring { .. }), p.name);
                if !defined.contains(&l) {
                    names.push(l);
                }
            }
            let labels: Vec<String> = names
                .iter()
                .map(|n| {
                    if defined.contains(n) {
                        n.clone()
                    } else {
                        format!("{n}  (preset)")
                    }
                })
                .collect();
            curve_model.splice(
                0,
                curve_model.n_items(),
                &labels.iter().map(String::as_str).collect::<Vec<_>>(),
            );
            let selected = names.iter().position(|n| *n == e.curve).unwrap_or(0);
            curve_row.set_selected(selected as u32);
            *curve_names.borrow_mut() = names;
            // styles
            let options = styles(&leaf);
            style_row.set_visible(!options.is_empty());
            let mut style_options: Vec<String> = options
                .iter()
                .map(|s| {
                    if s.is_empty() {
                        "Default".into()
                    } else {
                        s.to_string()
                    }
                })
                .collect();
            let current_style = if e.style.is_empty() {
                "Default".to_string()
            } else {
                e.style.clone()
            };
            if !options.is_empty() && !style_options.contains(&current_style) {
                style_options.push(current_style.clone());
            }
            style_model.splice(
                0,
                style_model.n_items(),
                &style_options.iter().map(String::as_str).collect::<Vec<_>>(),
            );
            style_row.set_selected(
                style_options
                    .iter()
                    .position(|s| *s == current_style)
                    .unwrap_or(0) as u32,
            );
            style_row.set_sensitive(editable && e.enabled);
            scenario_label.set_text(Scenario::for_node(&leaf).title());
            let generated = if studio.legacy {
                hyprland_editor_core::legacy_animation::export(&draft)
            } else {
                draft.export_lua(&studio.version)
            };
            match generated {
                Ok(lua) => {
                    lua_view.buffer().set_text(if lua.is_empty() {
                        "No animation overrides yet. Hyprland defaults apply."
                    } else {
                        &lua
                    });
                    feedback.set_visible(false);
                }
                Err(e) => {
                    feedback.set_text(&e);
                    feedback.set_visible(true);
                }
            }
            save.set_sensitive(*studio.committed.borrow() != draft);
            refresh_list();
            studio.syncing.set(false);
        }
    });

    // Push the current animation Lua to Hyprland (debounced) when live mode is on.
    let push_live: Rc<dyn Fn()> = Rc::new({
        let studio = studio.clone();
        let toasts = toasts.clone();
        move || {
            if !studio.live.get() {
                return;
            }
            let generation = studio.live_generation.get() + 1;
            studio.live_generation.set(generation);
            let studio = studio.clone();
            let toasts = toasts.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
                if studio.live_generation.get() != generation {
                    return;
                }
                let legacy = studio.legacy;
                let text = if legacy {
                    hyprland_editor_core::legacy_animation::export(&studio.draft.borrow())
                } else {
                    studio.draft.borrow().export_lua(&studio.version)
                };
                let Ok(lua) = text else {
                    return;
                };
                if lua.is_empty() {
                    return;
                }
                let toasts = toasts.clone();
                gtk::glib::spawn_future_local(async move {
                    let result = gtk::gio::spawn_blocking(move || {
                        if legacy {
                            hyprland_editor_discovery::live_keywords(&lua)
                        } else {
                            hyprland_editor_discovery::live_eval(&lua)
                        }
                    })
                    .await
                    .unwrap_or_else(|_| Err("Live worker failed".into()));
                    match result {
                        Ok(reply) if hyprland_editor_discovery::live_accepted(&reply) => {
                            LIVE_TRIAL.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        Ok(reply) => toasts.add_toast(adw::Toast::new(&format!(
                            "Hyprland replied: {}",
                            reply.lines().next().unwrap_or_default()
                        ))),
                        Err(e) => toasts.add_toast(adw::Toast::new(&e)),
                    }
                });
            });
        }
    });

    let changed: Rc<dyn Fn()> = Rc::new({
        let studio = studio.clone();
        let sync = sync.clone();
        let push_live = push_live.clone();
        move || {
            to_mode(&mut studio.draft.borrow_mut(), studio.legacy);
            studio.recompute();
            sync();
            push_live();
        }
    });
    sync();

    // ---------- wiring ----------
    {
        let studio = studio.clone();
        let changed = changed.clone();
        list.connect_row_selected(move |_, row| {
            if let Some(row) = row {
                *studio.node.borrow_mut() = row.widget_name().to_string();
                changed();
            }
        });
    }
    if let Some(row) = (0..)
        .map_while(|i| list.row_at_index(i))
        .find(|r| r.widget_name() == "windowsIn")
    {
        list.select_row(Some(&row));
    }
    {
        let studio = studio.clone();
        let changed = changed.clone();
        override_row.connect_active_notify(move |row| {
            if studio.syncing.get() {
                return;
            }
            let leaf = studio.node.borrow().clone();
            {
                let mut d = studio.draft.borrow_mut();
                if row.is_active() {
                    edit_node(&mut d, &studio.version, &leaf, |_| {});
                } else {
                    d.declarations
                        .retain(|x| !matches!(&x.operation, Operation::Node(n) if n.leaf == leaf));
                }
            }
            changed();
        });
    }
    {
        let studio = studio.clone();
        let changed = changed.clone();
        enabled_row.connect_active_notify(move |row| {
            if studio.syncing.get() {
                return;
            }
            let leaf = studio.node.borrow().clone();
            let on = row.is_active();
            edit_node(
                &mut studio.draft.borrow_mut(),
                &studio.version,
                &leaf,
                |n| {
                    n.enabled = Value::Bool(on);
                    if n.bezier.is_none() && n.spring.is_none() {
                        n.bezier = Some("default".into());
                    }
                },
            );
            changed();
        });
    }
    {
        let studio = studio.clone();
        let changed = changed.clone();
        let speed_value = speed_value.clone();
        speed.connect_value_changed(move |s| {
            speed_value.set_text(&format!("{} ms", (s.value() * 100.).round()));
            if studio.syncing.get() {
                return;
            }
            let leaf = studio.node.borrow().clone();
            let v = (s.value() * 2.).round() / 2.;
            edit_node(
                &mut studio.draft.borrow_mut(),
                &studio.version,
                &leaf,
                |n| {
                    n.speed = Some(Value::Float(v));
                },
            );
            changed();
        });
    }
    {
        let studio = studio.clone();
        let changed = changed.clone();
        let curve_names = curve_names.clone();
        curve_row.connect_selected_notify(move |row| {
            if studio.syncing.get() {
                return;
            }
            let Some(name) = curve_names.borrow().get(row.selected() as usize).cloned() else {
                return;
            };
            let leaf = studio.node.borrow().clone();
            {
                let mut d = studio.draft.borrow_mut();
                let spring = name.strip_prefix("spring:").map(str::to_string);
                let bare = spring.clone().unwrap_or_else(|| name.clone());
                if let Some(p) = presets().into_iter().find(|p| {
                    p.name == bare
                        && matches!(p.curve, CurveKind::Spring { .. }) == spring.is_some()
                }) {
                    ensure_preset(&mut d, &p);
                }
                edit_node(&mut d, &studio.version, &leaf, |n| {
                    if let Some(s) = spring {
                        n.bezier = None;
                        n.spring = Some(s);
                    } else {
                        n.spring = None;
                        n.bezier = Some(bare);
                    }
                });
            }
            changed();
        });
    }
    {
        let studio = studio.clone();
        let changed = changed.clone();
        style_row.connect_selected_notify(move |row| {
            if studio.syncing.get() {
                return;
            }
            let Some(item) = row.selected_item().and_downcast::<gtk::StringObject>() else {
                return;
            };
            let style = item.string().to_string();
            let leaf = studio.node.borrow().clone();
            edit_node(
                &mut studio.draft.borrow_mut(),
                &studio.version,
                &leaf,
                |n| {
                    n.style = (style != "Default").then_some(style);
                },
            );
            changed();
        });
    }
    for name in PROFILES {
        let b = gtk::Button::with_label(name);
        b.add_css_class("flat");
        let studio = studio.clone();
        let changed = changed.clone();
        let popover = popover.clone();
        let toasts = toasts.clone();
        b.connect_clicked(move |_| {
            *studio.draft.borrow_mut() = profile(name);
            popover.popdown();
            changed();
            toasts.add_toast(adw::Toast::new(&format!("Loaded the {name} preset")));
        });
        profile_box.append(&b);
    }
    {
        let studio = studio.clone();
        let push_live = push_live.clone();
        let toasts = toasts.clone();
        live_switch.connect_active_notify(move |s| {
            studio.live.set(s.is_active());
            if s.is_active() {
                if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
                    toasts.add_toast(adw::Toast::new(
                        "No running Hyprland session found — the built-in preview still works",
                    ));
                } else {
                    toasts.add_toast(adw::Toast::new(
                        "Live: changes are sent to Hyprland. Your config files are untouched.",
                    ));
                }
                push_live();
            }
        });
    }
    {
        let toasts = toasts.clone();
        revert.connect_clicked(move |_| {
            revert_live(&toasts);
        });
    }
    let commit: Rc<dyn Fn() -> Result<bool, String>> = Rc::new({
        let studio = studio.clone();
        let state = state.clone();
        let status = status.clone();
        let sync = sync.clone();
        move || {
            let draft = studio.draft.borrow().clone();
            if *studio.committed.borrow() == draft {
                return Ok(false);
            }
            if state.borrow().draft.version != studio.version {
                return Err(
                    "The Hyprland version changed while the studio was open; reopen it to save"
                        .into(),
                );
            }
            state.borrow_mut().replace_animations(draft.clone())?;
            *studio.committed.borrow_mut() = draft;
            summary(&state, &status);
            sync();
            Ok(true)
        }
    });
    {
        let commit = commit.clone();
        let toasts = toasts.clone();
        save.connect_clicked(move |_| match commit() {
            Ok(_) => toasts.add_toast(adw::Toast::new("Saved to your draft")),
            Err(e) => toasts.add_toast(adw::Toast::new(&e)),
        });
    }
    {
        let commit = commit.clone();
        win.connect_close_request(move |_| {
            let _ = commit();
            // Live trials only change the running compositor; leaving the studio
            // returns Hyprland to the config on disk.
            revert_on_close();
            gtk::glib::Propagation::Proceed
        });
    }
    win.present();
    win
}

/// Whether a live trial is in effect on the running compositor.
pub(super) static LIVE_TRIAL: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Reload Hyprland's config from disk if a live trial is still in effect.
pub(super) fn revert_on_close() {
    // Synchronous (one short IPC call) so it also completes when the app exits.
    if LIVE_TRIAL.swap(false, std::sync::atomic::Ordering::Relaxed) {
        let _ = hyprland_editor_discovery::live_reload();
    }
}

/// Ask Hyprland to reread its config after a file was written. Hyprland
/// normally notices the change itself, so only a failure is reported, and only
/// when the app runs inside Hyprland (otherwise it applies at next login).
pub(crate) fn reload_after_write(anchor: &impl IsA<gtk::Widget>) {
    let anchor = anchor.upcast_ref::<gtk::Widget>().downgrade();
    gtk::glib::spawn_future_local(async move {
        let result = gtk::gio::spawn_blocking(hyprland_editor_discovery::live_reload)
            .await
            .unwrap_or_else(|_| Err("Live worker failed".into()));
        let Err(error) = result else { return };
        eprintln!("hyprland-editor: reload failed: {error}");
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
            return;
        }
        let toasts = anchor
            .upgrade()
            .and_then(|w| w.root())
            .and_then(|r| r.downcast::<gtk::Window>().ok())
            .and_then(|w| w.child())
            .and_then(|c| c.downcast::<adw::ToastOverlay>().ok());
        if let Some(toasts) = toasts {
            let toast = adw::Toast::new(
                "Saved, but Hyprland did not reload it. Log out and back in to see the change.",
            );
            toast.set_timeout(8);
            toasts.add_toast(toast);
        }
    });
}

/// Reload Hyprland's on-disk configuration, discarding live trials, and report it.
pub(super) fn revert_live(toasts: &adw::ToastOverlay) {
    let toasts = toasts.clone();
    gtk::glib::spawn_future_local(async move {
        let result = gtk::gio::spawn_blocking(hyprland_editor_discovery::live_reload)
            .await
            .unwrap_or_else(|_| Err("Live worker failed".into()));
        if result.is_ok() {
            LIVE_TRIAL.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        toasts.add_toast(adw::Toast::new(&match result {
            Ok(_) => "Hyprland reloaded your config from disk".into(),
            Err(e) => format!("Revert failed: {e}"),
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyprland_editor_core::{AUDITED_MAIN, BASELINE};
    #[test]
    fn legacy_mode_converts_springs_and_exports_native_lines() {
        let mut d = profile("Bouncy");
        to_mode(&mut d, true);
        assert!(d.declarations.iter().all(|x| x.legacy));
        d.validate(BASELINE).unwrap();
        let text = hyprland_editor_core::legacy_animation::export(&d).unwrap();
        assert!(text.contains("bezier = overshot"));
        assert!(text.contains("animation = windowsIn,1,6,overshot,popin 60%"));
        assert!(!text.contains("spring"));
        d.resolve(BASELINE).unwrap();
    }
    #[test]
    fn profiles_validate_on_both_snapshots() {
        for version in [BASELINE, AUDITED_MAIN] {
            for name in PROFILES {
                let d = profile(name);
                d.validate(version)
                    .unwrap_or_else(|e| panic!("{name} on {version}: {e}"));
                d.resolve(version).unwrap();
            }
        }
    }
    #[test]
    fn editing_a_node_seeds_from_inherited_values_and_presets_validate() {
        let mut d = Draft::default();
        let p = presets()
            .into_iter()
            .find(|p| p.name == "overshot")
            .unwrap();
        ensure_preset(&mut d, &p);
        edit_node(&mut d, BASELINE, "windowsIn", |n| {
            n.bezier = Some("overshot".into());
            n.style = Some("popin 80%".into());
        });
        d.validate(BASELINE).unwrap();
        let lua = d.export_lua(BASELINE).unwrap();
        assert!(lua.contains("overshot") && lua.contains("popin 80%"));
        let r = d.resolve(BASELINE).unwrap();
        assert_eq!(r["windowsIn"].value.curve, "overshot");
    }
}
