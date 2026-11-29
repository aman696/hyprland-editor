//! Selected animation forms and inert control-point diagrams; no compositor connection.
use super::{label, monitors::compact, Shared};
use adw::prelude::*;
use hyprland_editor_core::{
    animation::{self, Curve, CurveKind, Declaration, Draft, Node, Operation},
    Value,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
type Getter = Rc<dyn Fn() -> Result<(), String>>;
fn current(state: &Shared) -> Draft {
    let s = state.borrow();
    s.animations
        .get(&s.draft.version)
        .cloned()
        .unwrap_or_default()
}
fn unique(draft: &Draft) -> String {
    (0..)
        .map(|n| format!("animation-{n}"))
        .find(|id| draft.declarations.iter().all(|d| d.id != *id))
        .unwrap()
}
fn curve_name(draft: &Draft) -> String {
    (1..)
        .map(|n| format!("curve-{n}"))
        .find(|name| {
            draft
                .declarations
                .iter()
                .all(|d| !matches!(&d.operation, Operation::Curve(c) if c.name == *name))
        })
        .unwrap()
}
fn entry(panel: &gtk::Box, title: &str, initial: &str, name: &str) -> gtk::Entry {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let text = label(title);
    text.set_width_chars(12);
    row.append(&text);
    let e = gtk::Entry::builder()
        .text(initial)
        .max_length(16384)
        .hexpand(true)
        .build();
    e.set_widget_name(name);
    row.append(&e);
    panel.append(&row);
    e
}
fn number_form(
    panel: &gtk::Box,
    title: &str,
    original: Value,
    name: &str,
    bounds: Option<(f64, f64)>,
    native: bool,
) -> (gtk::Entry, Rc<dyn Fn() -> Result<Value, String>>) {
    let display = match &original {
        Value::String(s) => s.clone(),
        Value::Bool(b) => if *b { "1" } else { "0" }.into(),
        Value::Float(n) if native => (*n as f32).to_string(),
        v => v.lua(),
    };
    let e = entry(panel, title, &display, name);
    if let Some((mut min, mut max)) = bounds {
        if native {
            if let Ok(n) = animation::number(&original, true) {
                min = min.min(n);
                max = max.max(n);
            }
        }
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, 0.01);
        scale.set_draw_value(false);
        scale.set_hexpand(true);
        scale.set_value(
            animation::number(&original, true)
                .unwrap_or(min)
                .clamp(min, max),
        );
        panel.append(&scale);
        let weak = e.downgrade();
        scale.connect_value_changed(move |scale| {
            if let Some(e) = weak.upgrade() {
                e.set_text(&format!("{:.6}", scale.value()));
            }
        });
    } else {
        // Buttons provide GUI stepping; exact entry avoids imposing an artificial upper bound.
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        for (title, delta) in [("−1", -1.), ("+1", 1.)] {
            let button = gtk::Button::with_label(title);
            row.append(&button);
            let weak = e.downgrade();
            button.connect_clicked(move |_| {
                if let Some(e) = weak.upgrade() {
                    if let Ok(n) = e.text().parse::<f64>() {
                        e.set_text(&(n + delta).to_string());
                    }
                }
            });
        }
        panel.append(&row);
    }
    let field = e.clone();
    (
        e,
        Rc::new(move || {
            if field.text().as_str() == display {
                return Ok(original.clone());
            }
            let n = field
                .text()
                .parse::<f64>()
                .map_err(|_| "Enter a finite number".to_string())?;
            if !n.is_finite() {
                return Err("Enter a finite number".into());
            }
            Ok(Value::Float(n))
        }),
    )
}
fn plot_domain(fields: &[gtk::Entry; 4], wide: bool) -> [f64; 4] {
    let mut d = [-1.0f64, 2., -1., 2.];
    if wide {
        for (i, e) in fields.iter().enumerate() {
            if let Ok(n) = e.text().parse::<f64>() {
                if n.is_finite() && (n as f32).is_finite() {
                    let at = if i % 2 == 0 { 0 } else { 2 };
                    d[at] = d[at].min(n);
                    d[at + 1] = d[at + 1].max(n);
                }
            }
        }
    }
    d
}
fn diagram(panel: &gtk::Box, fields: [gtk::Entry; 4], wide: bool) {
    panel.append(&label("Bézier control points — drag either handle. This diagram shows curve geometry; it does not preview your desktop."));
    let area = gtk::DrawingArea::builder()
        .content_width(240)
        .content_height(160)
        .hexpand(true)
        .build();
    area.set_widget_name("animation-diagram");
    panel.append(&area);
    let entries = fields.clone();
    area.set_draw_func(move |_, cr, width, height| {
        let w = f64::from(width);
        let h = f64::from(height);
        let [xmin, xmax, ymin, ymax] = plot_domain(&entries, wide);
        let xy = |x: f64, y: f64| {
            (
                (x - xmin) / (xmax - xmin) * w,
                (ymax - y) / (ymax - ymin) * h,
            )
        };
        cr.set_source_rgb(0.15, 0.17, 0.22);
        let _ = cr.paint();
        cr.set_source_rgb(0.36, 0.4, 0.5);
        cr.set_line_width(1.);
        for n in [0., 1.] {
            let (x, _) = xy(n, 0.);
            cr.move_to(x, 0.);
            cr.line_to(x, h);
            let (_, y) = xy(0., n);
            cr.move_to(0., y);
            cr.line_to(w, y);
        }
        let _ = cr.stroke();
        let points = entries
            .iter()
            .map(|e| e.text().parse::<f64>())
            .collect::<Result<Vec<_>, _>>();
        let Ok(p) = points else {
            return;
        };
        if p.iter().any(|n| {
            !n.is_finite()
                || if wide {
                    !(*n as f32).is_finite()
                } else {
                    !(-1. ..=2.).contains(n)
                }
        }) {
            return;
        }
        let c = Curve {
            name: String::new(),
            shape: CurveKind::Bezier {
                points: [
                    [Value::Float(p[0]), Value::Float(p[1])],
                    [Value::Float(p[2]), Value::Float(p[3])],
                ],
            },
        };
        cr.set_source_rgb(0.72, 0.61, 0.94);
        cr.set_line_width(2.);
        for n in 0..=100 {
            let [x, y] = c.diagram_point(f64::from(n) / 100.).unwrap();
            let (x, y) = xy(x, y);
            if n == 0 {
                cr.move_to(x, y);
            } else {
                cr.line_to(x, y);
            }
        }
        let _ = cr.stroke();
        cr.set_source_rgb(0.65, 0.7, 0.8);
        for (i, (x0, y0)) in [(0, (0., 0.)), (2, (1., 1.))] {
            let (x, y) = xy(p[i], p[i + 1]);
            let (a, b) = xy(x0, y0);
            cr.move_to(a, b);
            cr.line_to(x, y);
            let _ = cr.stroke();
            cr.arc(x, y, 6., 0., std::f64::consts::TAU);
            let _ = cr.fill();
        }
    });
    for e in &fields {
        let weak = area.downgrade();
        e.connect_changed(move |_| {
            if let Some(area) = weak.upgrade() {
                area.queue_draw();
            }
        });
    }
    let gesture = gtk::GestureDrag::new();
    let start = Rc::new(Cell::new(None::<(usize, f64, f64, [f64; 4])>));
    let weak = area.downgrade();
    let entries = fields.clone();
    let selected = start.clone();
    gesture.connect_drag_begin(move |_, x, y| {
        selected.set(None);
        let Some(area) = weak.upgrade() else {
            return;
        };
        let w = f64::from(area.width());
        let h = f64::from(area.height());
        let domain = plot_domain(&entries, wide);
        let [xmin, xmax, ymin, ymax] = domain;
        for i in [0, 2] {
            if let (Ok(px), Ok(py)) = (
                entries[i].text().parse::<f64>(),
                entries[i + 1].text().parse::<f64>(),
            ) {
                if ((px - xmin) / (xmax - xmin) * w - x).hypot((ymax - py) / (ymax - ymin) * h - y)
                    <= 18.
                {
                    selected.set(Some((i, x, y, domain)));
                    break;
                }
            }
        }
    });
    let weak = area.downgrade();
    gesture.connect_drag_update(move |_, dx, dy| {
        let (Some((i, x, y, [xmin, xmax, ymin, ymax])), Some(area)) = (start.get(), weak.upgrade())
        else {
            return;
        };
        if area.width() == 0 || area.height() == 0 {
            return;
        }
        fields[i].set_text(&format!(
            "{:.6}",
            ((x + dx) / f64::from(area.width()) * (xmax - xmin) + xmin).clamp(xmin, xmax)
        ));
        fields[i + 1].set_text(&format!(
            "{:.6}",
            (ymax - (y + dy) / f64::from(area.height()) * (ymax - ymin)).clamp(ymin, ymax)
        ));
    });
    area.add_controller(gesture);
}
/// A small flat icon button.
fn icon(name: &str, tip: &str, enabled: bool) -> gtk::Button {
    let b = gtk::Button::builder()
        .icon_name(name)
        .tooltip_text(tip)
        .valign(gtk::Align::Center)
        .sensitive(enabled)
        .build();
    b.add_css_class("flat");
    b
}
/// A box with the usual padding inside an expander row.
fn inset() -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_margin_top(10);
    b.set_margin_bottom(12);
    b.set_margin_start(12);
    b.set_margin_end(12);
    b
}
fn title(d: &Declaration) -> String {
    match &d.operation {
        Operation::Curve(c) => format!(
            "{} Curve {}",
            if matches!(c.shape, CurveKind::Spring { .. }) {
                "Spring"
            } else {
                "Bézier"
            },
            c.name
        ),
        Operation::Node(n) => super::human_name(&n.leaf),
    }
}
fn summary(d: &Declaration) -> String {
    let text = |v: &Value| match v {
        Value::String(s) => s.clone(),
        v => v.lua(),
    };
    let mut parts = Vec::new();
    if d.legacy {
        parts.push("Imported".to_owned());
    }
    match &d.operation {
        Operation::Curve(c) => match &c.shape {
            CurveKind::Bezier { points } => parts.push(
                points
                    .iter()
                    .flatten()
                    .map(text)
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            CurveKind::Spring {
                stiffness,
                damping,
                mass,
                ..
            } => parts.push(format!(
                "stiffness {}, damping {}, mass {}",
                text(stiffness),
                text(damping),
                text(mass)
            )),
        },
        Operation::Node(n) => {
            if animation::enabled(&n.enabled).unwrap_or(false) {
                parts.push("On".into());
                if let Some(s) = &n.speed {
                    parts.push(format!("speed {}", text(s)));
                }
                if let Some(c) = n.bezier.as_ref().or(n.spring.as_ref()) {
                    parts.push(c.clone());
                }
                if let Some(s) = n.style.as_ref().filter(|s| !s.is_empty()) {
                    parts.push(s.clone());
                }
            } else {
                parts.push("Off".into());
            }
        }
    }
    parts.join(" · ")
}
/// The page for one declaration: a curve's shape, or a branch's switch,
/// speed, curve and style. The branch and its switch change the draft at
/// once; typed values go in with Apply. Every change reads the whole page, so
/// switching declarations or closing commits typed edits too.
fn editor(
    host: &gtk::Box,
    state: &Shared,
    declaration: &Declaration,
    status: &gtk::Label,
    feedback: &gtk::Label,
    changed: &Rc<dyn Fn()>,
) -> Getter {
    let version = state.borrow().draft.version.clone();
    let group = adw::PreferencesGroup::builder()
        .title(gtk::glib::markup_escape_text(&title(declaration)))
        .build();
    group.set_widget_name("animation-details");
    if declaration.legacy {
        group.set_description(Some("Imported .conf animation. Review Source Copy includes these edits; no desktop animation is activated."));
    }
    host.append(&group);
    let apply = gtk::Button::with_label("Apply");
    apply.set_widget_name("animation-apply");
    apply.set_halign(gtk::Align::End);
    apply.add_css_class("suggested-action");
    // Controls with change signals that commit at once.
    let mut instant: Vec<gtk::Widget> = Vec::new();
    let get: Rc<dyn Fn() -> Result<Operation, String>> = match &declaration.operation {
        Operation::Curve(curve) => {
            let row = adw::ExpanderRow::builder()
                .title("Shape")
                .subtitle(match curve.shape {
                    CurveKind::Bezier { .. } => "Two control points between start and end",
                    CurveKind::Spring { .. } => "Settles by stiffness, damping and mass",
                })
                .expanded(true)
                .build();
            row.set_widget_name("animation-shape");
            let panel = inset();
            let name = entry(&panel, "Curve name", &curve.name, "animation-name");
            let get: Rc<dyn Fn() -> Result<Operation, String>> = match &curve.shape {
                CurveKind::Bezier { points } => {
                    let grid = gtk::FlowBox::builder()
                        .selection_mode(gtk::SelectionMode::None)
                        .min_children_per_line(1)
                        .max_children_per_line(2)
                        .row_spacing(8)
                        .column_spacing(12)
                        .homogeneous(true)
                        .build();
                    panel.append(&grid);
                    let mut entries = vec![];
                    let mut getters = vec![];
                    for (i, title) in ["First X", "First Y", "Second X", "Second Y"]
                        .iter()
                        .enumerate()
                    {
                        let cell = gtk::Box::new(gtk::Orientation::Vertical, 4);
                        grid.insert(&cell, -1);
                        let (e, g) = number_form(
                            &cell,
                            title,
                            points[i / 2][i % 2].clone(),
                            &format!("animation-point-{i}"),
                            Some((-1., 2.)),
                            declaration.legacy,
                        );
                        entries.push(e);
                        getters.push(g);
                    }
                    diagram(&panel, entries.try_into().unwrap(), declaration.legacy);
                    Rc::new(move || {
                        Ok(Operation::Curve(Curve {
                            name: name.text().into(),
                            shape: CurveKind::Bezier {
                                points: [
                                    [getters[0]()?, getters[1]()?],
                                    [getters[2]()?, getters[3]()?],
                                ],
                            },
                        }))
                    })
                }
                CurveKind::Spring {
                    stiffness,
                    damping,
                    mass,
                    dampening_alias,
                } => {
                    let hint = label("Each value must be greater than 0.5. Speed does not give a spring a fixed duration.");
                    hint.add_css_class("dim-label");
                    panel.append(&hint);
                    let (_, k) = number_form(
                        &panel,
                        "Stiffness",
                        stiffness.clone(),
                        "animation-stiffness",
                        None,
                        false,
                    );
                    let (_, d) = number_form(
                        &panel,
                        "Damping",
                        damping.clone(),
                        "animation-damping",
                        None,
                        false,
                    );
                    let (_, m) =
                        number_form(&panel, "Mass", mass.clone(), "animation-mass", None, false);
                    let alias = *dampening_alias;
                    Rc::new(move || {
                        Ok(Operation::Curve(Curve {
                            name: name.text().into(),
                            shape: CurveKind::Spring {
                                stiffness: k()?,
                                damping: d()?,
                                mass: m()?,
                                dampening_alias: alias,
                            },
                        }))
                    })
                }
            };
            panel.append(&apply);
            row.add_row(&panel);
            group.add(&row);
            get
        }
        Operation::Node(node) => {
            let nodes = animation::catalogue(&version);
            let names = nodes.iter().map(|n| n.name.as_str()).collect::<Vec<_>>();
            let leaf = adw::ComboRow::builder()
                .title("Animates")
                .subtitle("A branch also sets the branches under it that you don't set")
                .model(&gtk::StringList::new(&names))
                .selected(nodes.iter().position(|n| n.name == node.leaf).unwrap_or(0) as u32)
                .build();
            leaf.set_widget_name("animation-leaf");
            group.add(&leaf);
            let enabled = adw::SwitchRow::builder()
                .title("Animated")
                .active(animation::enabled(&node.enabled).unwrap_or(false))
                .build();
            enabled.set_widget_name("animation-enabled");
            group.add(&enabled);
            let motion = adw::ExpanderRow::builder()
                .title("Speed, Curve and Style")
                .subtitle("Bézier duration = speed × 100 ms")
                .expanded(true)
                .sensitive(enabled.is_active())
                .build();
            motion.set_widget_name("animation-motion");
            let fields = inset();
            let original_speed = node.speed.clone();
            let (_, speed) = number_form(
                &fields,
                "Speed",
                node.speed.clone().unwrap_or(Value::Float(8.)),
                "animation-speed",
                Some((0.01, 100.)),
                declaration.legacy,
            );
            let draft = current(state);
            let index = draft
                .declarations
                .iter()
                .position(|d| d.id == declaration.id)
                .unwrap();
            let mut curves = vec![(false, "default".to_string()), (false, "linear".into())];
            if !declaration.legacy {
                curves.push((true, "default".into()));
            }
            for d in &draft.declarations[..index] {
                if d.legacy != declaration.legacy {
                    continue;
                }
                if let Operation::Curve(c) = &d.operation {
                    let item = (matches!(c.shape, CurveKind::Spring { .. }), c.name.clone());
                    if !curves.contains(&item) {
                        curves.push(item);
                    }
                }
            }
            let initial = node
                .bezier
                .as_ref()
                .map(|n| (false, n.clone()))
                .or_else(|| node.spring.as_ref().map(|n| (true, n.clone())));
            if let Some(item) = &initial {
                if !curves.contains(item) {
                    curves.push(item.clone());
                }
            }
            let titles = curves
                .iter()
                .map(|(s, n)| format!("{} · {n}", if *s { "Spring" } else { "Bézier" }))
                .collect::<Vec<_>>();
            let curve =
                gtk::DropDown::from_strings(&titles.iter().map(String::as_str).collect::<Vec<_>>());
            compact(&curve);
            curve.set_widget_name("animation-curve");
            let initial_index = initial
                .as_ref()
                .and_then(|c| curves.iter().position(|p| p == c))
                .unwrap_or(0) as u32;
            curve.set_selected(initial_index);
            fields.append(&label("Curve (curves declared above this branch)"));
            fields.append(&curve);
            let style = entry(
                &fields,
                "Style",
                node.style.as_deref().unwrap_or(""),
                "animation-style",
            );
            let style_model = gtk::StringList::new(&[]);
            let style_choices = gtk::DropDown::builder().model(&style_model).build();
            let available = move |name: &str| {
                let mut styles = vec!["Choose a style…", "Default"];
                styles.extend(
                    [
                        "slide",
                        "slide left",
                        "slide right",
                        "slide top",
                        "slide bottom",
                        "popin",
                        "popin 80%",
                        "gnome",
                        "gnomed",
                        "fade",
                        "slidevert",
                        "slidefade",
                        "slidefadevert",
                        "loop",
                        "once",
                    ]
                    .into_iter()
                    .filter(|s| animation::validate_style(name, s).is_ok()),
                );
                styles
            };
            style_model.splice(0, 0, &available(&node.leaf));
            {
                let (model, pick) = (style_model.downgrade(), style_choices.downgrade());
                leaf.connect_selected_notify(move |leaf| {
                    let (Some(model), Some(name)) = (
                        model.upgrade(),
                        leaf.selected_item().and_downcast::<gtk::StringObject>(),
                    ) else {
                        return;
                    };
                    model.splice(0, model.n_items(), &available(&name.string()));
                    if let Some(pick) = pick.upgrade() {
                        pick.set_selected(0);
                    }
                });
            }
            compact(&style_choices);
            fields.append(&style_choices);
            {
                let weak = style.downgrade();
                style_choices.connect_selected_notify(move |p| {
                    if let Some(style) = weak.upgrade() {
                        if p.selected() == 1 {
                            style.set_text("");
                        } else if p.selected() > 1 {
                            if let Some(s) = p.selected_item().and_downcast::<gtk::StringObject>() {
                                style.set_text(&s.string());
                            }
                        }
                    }
                });
            }
            {
                let weak = motion.downgrade();
                enabled.connect_active_notify(move |e| {
                    if let Some(m) = weak.upgrade() {
                        m.set_sensitive(e.is_active());
                    }
                });
            }
            fields.append(&apply);
            motion.add_row(&fields);
            group.add(&motion);
            if let Ok(resolved) = draft.resolve(&version) {
                if let Some(r) = resolved.get(&node.leaf) {
                    let row = adw::ActionRow::builder()
                        .title("Result")
                        .subtitle(format!(
                            "{} · {} · curve {} · from {}{}",
                            if r.value.enabled { "on" } else { "off" },
                            r.value
                                .bezier_duration_ms()
                                .map_or("spring settling".into(), |ms| format!("{ms} ms")),
                            r.value.curve,
                            r.origin,
                            if r.user_override {
                                " (this draft)"
                            } else {
                                " (built-in)"
                            }
                        ))
                        .build();
                    row.set_widget_name("animation-result");
                    group.add(&row);
                }
            }
            instant.push(leaf.clone().upcast());
            instant.push(enabled.clone().upcast());
            let original = node.clone();
            let (leaf, enabled) = (leaf.downgrade(), enabled.downgrade());
            Rc::new(move || {
                let (Some(leaf), Some(enabled)) = (leaf.upgrade(), enabled.upgrade()) else {
                    return Err("The animation page was closed".into());
                };
                let mut n = original.clone();
                n.leaf = nodes[leaf.selected() as usize].name.clone();
                if enabled.is_active() != animation::enabled(&original.enabled)? {
                    n.enabled = Value::Bool(enabled.is_active());
                }
                let v = speed()?;
                if original_speed.is_some() || enabled.is_active() || v != Value::Float(8.) {
                    n.speed = Some(v);
                }
                if curve.selected() != initial_index || (enabled.is_active() && initial.is_none()) {
                    let (spring, name) = &curves[curve.selected() as usize];
                    n.bezier = (!spring).then(|| name.clone());
                    n.spring = (*spring).then(|| name.clone());
                }
                if style.text().as_str() != original.style.as_deref().unwrap_or("") {
                    n.style = Some(style.text().into());
                }
                Ok(Operation::Node(n))
            })
        }
    };
    let state = state.clone();
    let id = declaration.id.clone();
    let status = status.clone();
    let changed = changed.clone();
    let submit: Getter = Rc::new(move || {
        let mut draft = current(&state);
        let d = draft
            .declarations
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or("Animation declaration removed")?;
        d.operation = get()?;
        state.borrow_mut().replace_animations(draft)?;
        super::summary(&state, &status);
        changed();
        Ok(())
    });
    let commit: Rc<dyn Fn()> = {
        let (weak, feedback) = (Rc::downgrade(&submit), feedback.clone());
        Rc::new(move || {
            if let Some(submit) = weak.upgrade() {
                feedback.set_text(&match submit() {
                    Ok(()) => String::new(),
                    Err(e) => e,
                });
            }
        })
    };
    {
        let commit = commit.clone();
        apply.connect_clicked(move |_| commit());
    }
    for w in instant {
        let commit = commit.clone();
        if let Some(r) = w.downcast_ref::<adw::ComboRow>() {
            r.connect_selected_notify(move |_| commit());
        } else if let Some(r) = w.downcast_ref::<adw::SwitchRow>() {
            r.connect_active_notify(move |_| commit());
        }
    }
    submit
}
pub(super) fn connect(
    button: &gtk::Button,
    parent: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
) {
    let parent = parent.downgrade();
    let state = state.clone();
    let status = status.clone();
    button.connect_clicked(move |_| {
        if let Some(parent) = parent.upgrade() {
            show(&parent, &state, &status);
        }
    });
}
pub(super) fn show(
    parent: &impl IsA<gtk::Window>,
    state: &Shared,
    status: &gtk::Label,
) -> adw::Window {
    let (win, root, content) = super::controls::editor_window(parent, "Animations", 700);
    let intro = label("Named curves and animation branches, in order. A branch you don't set follows the nearest branch above it that you do. The Animation Studio previews them.");
    intro.add_css_class("dim-label");
    content.append(&intro);
    let legacy = state
        .borrow()
        .legacy_sources
        .contains_key(&state.borrow().draft.version);
    let list = adw::PreferencesGroup::builder().title("Animations").build();
    list.set_widget_name("animation-list");
    let undo = icon("edit-undo-symbolic", "Undo the last change", true);
    undo.set_widget_name("animation-undo");
    list.set_header_suffix(Some(&undo));
    content.append(&list);
    let host = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.append(&host);
    let feedback = label("");
    feedback.set_widget_name("animation-feedback");
    content.append(&feedback);
    let tree = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let nodes = animation::catalogue(&state.borrow().draft.version);
    let inspect =
        gtk::DropDown::from_strings(&nodes.iter().map(|n| n.name.as_str()).collect::<Vec<_>>());
    compact(&inspect);
    inspect.set_widget_name("animation-inspect-node");
    tree.append(&inspect);
    let details = label("");
    tree.append(&details);
    content.append(
        &gtk::Expander::builder()
            .label("Inspect Branch Inheritance")
            .child(&tree)
            .build(),
    );
    let check = gtk::Button::with_label("Check Animation Relationships");
    check.set_widget_name("animation-check");
    check.set_halign(gtk::Align::Start);
    content.append(&check);
    root.append(
        &gtk::ScrolledWindow::builder()
            .child(
                &adw::Clamp::builder()
                    .maximum_size(760)
                    .child(&content)
                    .build(),
            )
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build(),
    );
    win.set_content(Some(&root));
    let update_inheritance: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let inspect = inspect.downgrade();
        let details = details.downgrade();
        move || {
            let (Some(inspect), Some(details)) = (inspect.upgrade(), details.upgrade()) else {
                return;
            };
            let Some(name) = inspect.selected_item().and_downcast::<gtk::StringObject>() else {
                return;
            };
            let draft = current(&state);
            let version = state.borrow().draft.version.clone();
            match draft.resolve(&version) {
                Ok(resolved) => {
                    if let Some(r) = resolved.get(name.string().as_str()) {
                        details.set_text(&format!(
                            "{} · source branch {} · {} · curve {} · style {}",
                            if r.value.enabled {
                                "Enabled"
                            } else {
                                "Disabled"
                            },
                            r.origin,
                            if !r.value.enabled {
                                "no motion".into()
                            } else {
                                r.value
                                    .bezier_duration_ms()
                                    .map_or("spring settling".into(), |ms| format!("{ms} ms"))
                            },
                            r.value.curve,
                            if r.value.style.is_empty() {
                                "default"
                            } else {
                                &r.value.style
                            }
                        ));
                    }
                }
                Err(e) => details.set_text(&e),
            }
        }
    });
    {
        let weak = Rc::downgrade(&update_inheritance);
        inspect.connect_selected_notify(move |_| {
            if let Some(update) = weak.upgrade() {
                update();
            }
        });
    }

    let selected = Rc::new(Cell::new(0usize));
    let commit = Rc::new(RefCell::new(None::<Getter>));
    let flush: Getter = Rc::new({
        let commit = commit.clone();
        move || {
            let commit = commit.borrow().clone();
            match commit {
                Some(commit) => commit(),
                None => Ok(()),
            }
        }
    });
    let rows: Rc<RefCell<Vec<gtk::Widget>>> = Rc::default();
    type Fill = Rc<RefCell<Option<Rc<dyn Fn(bool)>>>>;
    let fill_cell: Fill = Rc::default();
    let fill: Rc<dyn Fn(bool)> = {
        let (state, status, feedback, list, host, selected, commit, rows, fill_cell, flush) = (
            state.clone(),
            status.clone(),
            feedback.clone(),
            list.clone(),
            host.clone(),
            selected.clone(),
            commit.clone(),
            rows.clone(),
            fill_cell.clone(),
            flush.clone(),
        );
        let update_inheritance = update_inheritance.clone();
        Rc::new(move |all| {
            update_inheritance();
            let again: Rc<dyn Fn(bool)> = {
                let cell = fill_cell.clone();
                Rc::new(move |all| {
                    if let Some(f) = cell.borrow().clone() {
                        f(all)
                    }
                })
            };
            for row in rows.borrow_mut().drain(..) {
                list.remove(&row);
            }
            let draft = current(&state);
            let len = draft.declarations.len();
            if selected.get() >= len {
                selected.set(len.saturating_sub(1));
            }
            // 0 branch, 1 Bézier, 2 spring, 3 duplicate, 4 remove, 5 up, 6 down.
            let change = {
                let (state, status, feedback, selected, again, flush) = (
                    state.clone(),
                    status.clone(),
                    feedback.clone(),
                    selected.clone(),
                    again.clone(),
                    flush.clone(),
                );
                Rc::new(move |op: u8, index: usize| {
                    if op != 4 {
                        if let Err(e) = flush() {
                            feedback.set_text(&e);
                            return;
                        }
                    }
                    let mut draft = current(&state);
                    let n = draft.declarations.len();
                    let target = match op {
                        0..=2 => {
                            let operation = match op {
                                0 => Operation::Node(Node::new("windows")),
                                1 => Operation::Curve(Curve::bezier(&curve_name(&draft))),
                                _ => Operation::Curve(Curve::spring(&curve_name(&draft))),
                            };
                            let id = unique(&draft);
                            draft.declarations.push(Declaration {
                                id,
                                operation,
                                legacy,
                            });
                            n
                        }
                        3 if index < n => {
                            let mut d = draft.declarations[index].clone();
                            d.id = unique(&draft);
                            if let Operation::Curve(c) = &mut d.operation {
                                c.name = curve_name(&draft);
                            }
                            draft.declarations.insert(index + 1, d);
                            index + 1
                        }
                        4 if index < n => {
                            draft.declarations.remove(index);
                            index.min(n.saturating_sub(2))
                        }
                        5 if index > 0 && index < n => {
                            draft.declarations.swap(index, index - 1);
                            index - 1
                        }
                        6 if index + 1 < n => {
                            draft.declarations.swap(index, index + 1);
                            index + 1
                        }
                        _ => return,
                    };
                    let result = state.borrow_mut().replace_animations(draft);
                    match result {
                        Ok(()) => {
                            feedback.set_text("");
                            super::summary(&state, &status);
                            selected.set(target);
                            let again = again.clone();
                            gtk::glib::idle_add_local_once(move || again(true));
                        }
                        Err(e) => feedback.set_text(&e),
                    }
                })
            };
            for (i, d) in draft.declarations.iter().enumerate() {
                let row = adw::ActionRow::builder()
                    .title(gtk::glib::markup_escape_text(&title(d)))
                    .subtitle(gtk::glib::markup_escape_text(&summary(d)))
                    .activatable(true)
                    .build();
                row.set_widget_name(&format!("animation-row-{i}"));
                let mark = gtk::Image::from_icon_name("object-select-symbolic");
                mark.set_opacity(if i == selected.get() { 1. } else { 0. });
                row.add_prefix(&mark);
                if i == selected.get() {
                    row.add_css_class("selected-rule");
                }
                for (op, name, tip, enabled) in [
                    (5u8, "go-up-symbolic", "Move up", i > 0),
                    (6, "go-down-symbolic", "Move down", i + 1 < len),
                    (3, "edit-copy-symbolic", "Duplicate", true),
                    (4, "user-trash-symbolic", "Remove", true),
                ] {
                    let b = icon(name, tip, enabled);
                    let change = change.clone();
                    b.connect_clicked(move |_| change(op, i));
                    row.add_suffix(&b);
                }
                {
                    let (selected, feedback, again, flush) = (
                        selected.clone(),
                        feedback.clone(),
                        again.clone(),
                        flush.clone(),
                    );
                    row.connect_activated(move |_| {
                        if selected.get() == i {
                            return;
                        }
                        if let Err(e) = flush() {
                            feedback.set_text(&e);
                            return;
                        }
                        selected.set(i);
                        let again = again.clone();
                        gtk::glib::idle_add_local_once(move || again(true));
                    });
                }
                list.add(&row);
                rows.borrow_mut().push(row.upcast());
            }
            for (op, title, name) in [
                (0u8, "Add Animation Branch", "animation-add-branch"),
                (1, "Add Bézier Curve", "animation-add-bezier"),
                (2, "Add Spring Curve", "animation-add-spring"),
            ] {
                if op == 2 && legacy {
                    continue;
                }
                let add = adw::ActionRow::builder()
                    .title(title)
                    .activatable(true)
                    .build();
                add.set_widget_name(name);
                add.add_prefix(&gtk::Image::from_icon_name("list-add-symbolic"));
                let change = change.clone();
                add.connect_activated(move |_| change(op, 0));
                list.add(&add);
                rows.borrow_mut().push(add.upcast());
            }
            if !all {
                return;
            }
            while let Some(child) = host.first_child() {
                host.remove(&child);
            }
            let only_list: Rc<dyn Fn()> = {
                let again = again.clone();
                Rc::new(move || again(false))
            };
            *commit.borrow_mut() = draft
                .declarations
                .get(selected.get())
                .map(|d| editor(&host, &state, d, &status, &feedback, &only_list));
            if draft.is_empty() {
                let empty = label("No animations yet. Add a branch to change how windows, workspaces or layers move, or a curve to shape that motion.");
                empty.add_css_class("dim-label");
                host.append(&empty);
            }
        })
    };
    *fill_cell.borrow_mut() = Some(fill.clone());
    {
        let (state, status, cell) = (state.clone(), status.clone(), fill_cell.clone());
        undo.connect_clicked(move |_| {
            state.borrow_mut().undo_last();
            super::summary(&state, &status);
            if let Some(fill) = cell.borrow().clone() {
                fill(true);
            }
        });
    }
    {
        let (cell, commit) = (fill_cell.clone(), commit.clone());
        win.connect_destroy(move |_| {
            cell.borrow_mut().take();
            commit.borrow_mut().take();
        });
    }
    {
        let (flush, state, feedback) = (flush.clone(), state.clone(), feedback.clone());
        check.connect_clicked(move |_| {
            if let Err(e) = flush() {
                feedback.set_text(&e);
                return;
            }
            let findings = current(&state).findings();
            feedback.set_text(&if findings.is_empty() {
                "No declaration conflicts found. Desktop behavior is unverified.".into()
            } else {
                findings.join("\n")
            });
        });
    }
    super::controls::confirm_discard_on_close(&win, {
        let flush = flush.clone();
        move || flush()
    });
    fill(true);
    drop(fill);
    win.present();
    win
}
#[cfg(test)]
pub(super) fn test_editor(parent: &adw::ApplicationWindow) {
    use super::test_support::descendants;
    fn widget<T: IsA<gtk::Widget> + gtk::glib::object::ObjectType>(
        win: &adw::Window,
        name: &str,
    ) -> T {
        descendants(win.upcast_ref())
            .into_iter()
            .find(|w| w.widget_name() == name)
            .unwrap_or_else(|| panic!("Missing animation widget {name}"))
            .downcast()
            .unwrap()
    }
    let context = gtk::glib::MainContext::default();
    let settle = || {
        for _ in 0..5 {
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let activate = |win: &adw::Window, name: &str| {
        widget::<adw::ActionRow>(win, name).emit_by_name::<()>("activated", &[]);
        settle();
    };
    let apply = |win: &adw::Window| {
        widget::<gtk::Button>(win, "animation-apply").emit_clicked();
        settle();
    };
    let tip = |win: &adw::Window, row: &str, tip: &str| {
        descendants(widget::<gtk::Widget>(win, row).upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.tooltip_text().as_deref() == Some(tip))
            .unwrap_or_else(|| panic!("{tip}"))
            .emit_clicked();
        settle();
    };
    let selected = |win: &adw::Window, i: usize| {
        widget::<adw::ActionRow>(win, &format!("animation-row-{i}")).has_css_class("selected-rule")
    };
    let state = super::initial_state();
    let status = label("");
    let win = show(parent, &state, &status);
    activate(&win, "animation-add-bezier");
    widget::<gtk::Entry>(&win, "animation-name").set_text("ease");
    widget::<gtk::Entry>(&win, "animation-point-0").set_text("0.35");
    apply(&win);
    assert!(state.borrow().dirty());
    assert!(widget::<adw::ActionRow>(&win, "animation-row-0")
        .title()
        .contains("ease"));
    activate(&win, "animation-add-branch");
    widget::<gtk::Entry>(&win, "animation-speed").set_text("5");
    widget::<gtk::DropDown>(&win, "animation-curve").set_selected(3);
    apply(&win);
    // The switch changes the draft at once.
    widget::<adw::SwitchRow>(&win, "animation-enabled").set_active(true);
    settle();
    let Operation::Node(n) = &current(&state).declarations[1].operation else {
        panic!()
    };
    assert_eq!(n.enabled, Value::Bool(true));
    assert_eq!(n.bezier.as_deref(), Some("ease"));
    let export = state.borrow().export_lua().unwrap();
    let report = hyprland_editor_core::lua::parse(
        &export,
        hyprland_editor_core::BASELINE,
        &state.borrow().catalogue,
    )
    .unwrap();
    assert!(!report.opaque_effects);
    assert!(report.animations.same_declarations(&current(&state)));
    // An invalid speed keeps the branch selected.
    let generation = state.borrow().generation;
    widget::<gtk::Entry>(&win, "animation-speed").set_text("0");
    activate(&win, "animation-row-0");
    assert!(selected(&win, 1));
    assert_eq!(state.borrow().generation, generation);
    widget::<gtk::Entry>(&win, "animation-speed").set_text("6");
    apply(&win);
    widget::<gtk::Button>(&win, "animation-undo").emit_clicked();
    settle();
    let Operation::Node(n) = &current(&state).declarations[1].operation else {
        panic!()
    };
    assert_eq!(
        animation::number(n.speed.as_ref().unwrap(), true).unwrap(),
        5.
    );
    tip(&win, "animation-row-1", "Duplicate");
    assert_eq!(current(&state).declarations.len(), 3);
    assert!(selected(&win, 2));
    tip(&win, "animation-row-2", "Remove");
    assert_eq!(current(&state).declarations.len(), 2);
    activate(&win, "animation-row-0");
    // A curve cannot move below the branch that uses it.
    tip(&win, "animation-row-0", "Move down");
    assert!(selected(&win, 0));
    assert!(widget::<gtk::Label>(&win, "animation-feedback")
        .text()
        .contains("not defined"));
    // Narrow windows still fit.
    win.set_default_size(360, 760);
    settle();
    let (min, _, _, _) = win
        .content()
        .unwrap()
        .measure(gtk::Orientation::Horizontal, -1);
    assert!(min <= 340, "the animation editor requires {min}px");
    win.set_default_size(700, 760);
    for _ in 0..3 {
        settle();
    }
    super::test_support::capture(&win, ".animations.png");
    let area: gtk::DrawingArea = widget(&win, "animation-diagram");
    let controllers = area.observe_controllers();
    let drag = (0..controllers.n_items())
        .find_map(|i| controllers.item(i).and_downcast::<gtk::GestureDrag>())
        .unwrap();
    let width = f64::from(area.width());
    let height = f64::from(area.height());
    assert!(width > 0. && height > 0.);
    drag.emit_by_name::<()>("drag-begin", &[&(1.35 / 3. * width), &(1.9 / 3. * height)]);
    drag.emit_by_name::<()>("drag-update", &[&(0.1 * width), &0.]);
    drop(drag);
    drop(controllers);
    drop(area);
    apply(&win);
    let Operation::Curve(c) = &current(&state).declarations[0].operation else {
        panic!()
    };
    let CurveKind::Bezier { points } = &c.shape else {
        panic!()
    };
    assert!((animation::number(&points[0][0], true).unwrap() - 0.65).abs() < 0.00001);
    activate(&win, "animation-add-spring");
    widget::<gtk::Entry>(&win, "animation-mass").set_text("0.5");
    apply(&win);
    assert!(widget::<gtk::Label>(&win, "animation-feedback")
        .text()
        .contains("greater than 0.5"));
    widget::<gtk::Entry>(&win, "animation-mass").set_text("1");
    apply(&win);
    let text = state.borrow().export_lua().unwrap();
    assert!(text.contains("dampening"));
    let weak = widget::<gtk::Widget>(&win, "animation-details").downgrade();
    let weak_state = Rc::downgrade(&state);
    win.close();
    drop(win);
    drop(state);
    settle();
    assert!(
        weak.upgrade().is_none(),
        "Animation controls leaked after closing"
    );
    assert!(
        weak_state.upgrade().is_none(),
        "closed animation editor retained its draft state"
    );
}
