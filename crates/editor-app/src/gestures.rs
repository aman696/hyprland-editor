//! Selected gesture forms; callback blocks and data samples stay inert.
use super::{label, monitors::compact, Shared};
use adw::prelude::*;
use hyprland_editor_core::{
    action,
    gesture::{
        self, Callbacks, Draft, EventKind, EventSample, GestureAction, Phase, Spec, Workflow,
    },
    Value, AUDITED_MAIN,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
mod native;
type Submit = Rc<dyn Fn() -> Result<(), String>>;
type ActionGet = Rc<dyn Fn() -> Result<GestureAction, String>>;
fn current(state: &Shared) -> Draft {
    let s = state.borrow();
    s.gestures
        .get(&s.draft.version)
        .cloned()
        .unwrap_or_default()
}
fn title(spec: &Spec) -> String {
    let action = match &spec.action {
        GestureAction::Builtin(n) => super::human_name(n),
        GestureAction::NativeDispatcher { .. } => "Native Dispatcher".into(),
        GestureAction::Callbacks(_) => "Phase Action Blocks".into(),
        GestureAction::LegacyFinish(_) => "Legacy Finish Blocks".into(),
    };
    format!(
        "{} fingers · {} · {}",
        display(&spec.fingers),
        super::human_name(&spec.direction),
        action
    )
}
fn unique(d: &Draft) -> String {
    (0..)
        .map(|n| format!("gesture-{n}"))
        .find(|id| d.declarations.iter().all(|s| s.id != *id))
        .unwrap()
}
fn entry(parent: &gtk::Box, title: &str, initial: &str, name: &str) -> gtk::Entry {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = label(title);
    title.set_width_chars(12);
    row.append(&title);
    let e = gtk::Entry::builder()
        .text(initial)
        .max_length(16384)
        .hexpand(true)
        .build();
    e.set_widget_name(name);
    row.append(&e);
    parent.append(&row);
    e
}
fn display(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        v => v.lua(),
    }
}
fn text_field(
    parent: &gtk::Box,
    title: &str,
    original: Option<Value>,
    name: &str,
) -> Box<dyn Fn() -> Option<Value>> {
    let set = gtk::CheckButton::with_label(&format!("Set {title}"));
    set.set_active(original.is_some());
    parent.append(&set);
    let shown = original.as_ref().map_or(String::new(), display);
    let e = entry(parent, title, &shown, name);
    e.set_sensitive(set.is_active());
    if name == "gesture-mode" {
        let presets = [
            ("Keep Entered Value", ""),
            ("Toggle", "toggle"),
            ("Float", "float"),
            ("Tile", "tile"),
            ("Fullscreen", "fullscreen"),
            ("Maximize", "maximize"),
            ("Multiply Zoom", "mult"),
            ("Live Zoom", "live"),
        ];
        let pick = gtk::DropDown::from_strings(
            &presets.iter().map(|(label, _)| *label).collect::<Vec<_>>(),
        );
        compact(&pick);
        pick.set_widget_name("gesture-mode-preset");
        parent.append(&pick);
        let weak = e.downgrade();
        let set = set.downgrade();
        pick.connect_selected_notify(move |p| {
            if p.selected() == 0 {
                return;
            }
            if let (Some(e), Some(set), Some((_, value))) = (
                weak.upgrade(),
                set.upgrade(),
                presets.get(p.selected() as usize),
            ) {
                set.set_active(true);
                e.set_text(value);
            }
        });
    }

    let weak = e.downgrade();
    set.connect_toggled(move |set| {
        if let Some(e) = weak.upgrade() {
            e.set_sensitive(set.is_active());
        }
    });
    Box::new(move || {
        if !set.is_active() {
            None
        } else if e.text().as_str() == shown {
            original
                .clone()
                .or_else(|| Some(Value::String(String::new())))
        } else {
            Some(Value::String(e.text().into()))
        }
    })
}
fn workflow_form(
    parent: &gtk::Box,
    original: &Workflow,
    version: &str,
    feedback: &gtk::Label,
) -> Rc<dyn Fn() -> Result<Workflow, String>> {
    let draft = Rc::new(RefCell::new(original.clone()));
    let version = version.to_string();
    let model = gtk::StringList::new(&[]);
    let pick = gtk::DropDown::builder().model(&model).build();
    compact(&pick);
    pick.set_widget_name("gesture-step");
    parent.append(&pick);
    let row = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(1)
        .max_children_per_line(4)
        .column_spacing(6)
        .row_spacing(6)
        .build();
    let buttons =
        ["Add Action Block", "Remove Block", "↑ Block", "↓ Block"].map(gtk::Button::with_label);
    for b in &buttons {
        row.insert(b, -1);
    }
    parent.append(&row);
    let defs = action::catalogue(&version);
    let names = defs.iter().map(|d| d.name.clone()).collect::<Vec<_>>();
    let titles = names
        .iter()
        .map(|n| super::human_name(n))
        .collect::<Vec<_>>();
    let constructor =
        gtk::DropDown::from_strings(&titles.iter().map(String::as_str).collect::<Vec<_>>());
    compact(&constructor);
    constructor.set_widget_name("gesture-constructor");
    parent.append(&constructor);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    parent.append(&body);
    let busy = Rc::new(Cell::new(false));
    let active = Rc::new(Cell::new(0usize));
    let get = Rc::new(RefCell::new(
        None::<Box<dyn Fn() -> Result<action::Action, String>>>,
    ));
    let flush: Submit = Rc::new({
        let draft = draft.clone();
        let active = active.clone();
        let get = get.clone();
        move || {
            if let Some(g) = get.borrow().as_ref() {
                let a = g()?;
                let mut d = draft.borrow_mut();
                if let Some(slot) = d.actions.get_mut(active.get()) {
                    *slot = a;
                }
            }
            Ok(())
        }
    });
    let render: Rc<dyn Fn()> = Rc::new({
        let model = model.clone();
        let pick = pick.clone();
        let constructor = constructor.clone();
        let body = body.clone();
        let busy = busy.clone();
        let active = active.clone();
        let draft = draft.clone();
        let get = get.clone();
        let names = names.clone();
        let version = version.clone();
        move || {
            busy.set(true);
            let d = draft.borrow();
            let index = active.get().min(d.actions.len().saturating_sub(1));
            active.set(index);
            let titles = d
                .actions
                .iter()
                .enumerate()
                .map(|(i, a)| format!("{} · {}", i + 1, super::human_name(&a.constructor)))
                .collect::<Vec<_>>();
            model.splice(
                0,
                model.n_items(),
                &titles.iter().map(String::as_str).collect::<Vec<_>>(),
            );
            pick.set_selected(if d.actions.is_empty() {
                gtk::INVALID_LIST_POSITION
            } else {
                index as u32
            });
            while let Some(child) = body.first_child() {
                body.remove(&child);
            }
            constructor.set_sensitive(!d.actions.is_empty());
            *get.borrow_mut() = d.actions.get(index).map(|a| {
                constructor
                    .set_selected(names.iter().position(|n| n == &a.constructor).unwrap() as u32);
                super::bind_forms::action(&body, a, &version)
            });
            busy.set(false);
        }
    });
    let weak = Rc::downgrade(&render);
    let f = flush.clone();
    let a = active.clone();
    let b = busy.clone();
    let message = feedback.clone();
    pick.connect_selected_notify(move |p| {
        if b.get() {
            return;
        }
        if let Err(e) = f() {
            b.set(true);
            p.set_selected(a.get() as u32);
            b.set(false);
            message.set_text(&e);
            return;
        }
        a.set(p.selected() as usize);
        if let Some(r) = weak.upgrade() {
            r();
        }
    });
    let weak = Rc::downgrade(&render);
    let d = draft.clone();
    let f = flush.clone();
    let a = active.clone();
    let b = busy.clone();
    let names_c = names.clone();
    let v = version.clone();
    let message = feedback.clone();
    constructor.connect_selected_notify(move |p| {
        if b.get() {
            return;
        }
        if let Err(e) = f() {
            b.set(true);
            if let Some(old) = d.borrow().actions.get(a.get()) {
                p.set_selected(names_c.iter().position(|n| n == &old.constructor).unwrap() as u32);
            }
            b.set(false);
            message.set_text(&e);
            return;
        }
        let Some(name) = names_c.get(p.selected() as usize) else {
            return;
        };
        let def = action::find(name, &v).unwrap();
        let mut draft = d.borrow_mut();
        if let Some(slot) = draft.actions.get_mut(a.get()) {
            let at_load = slot.at_load;
            *slot = action::Action::new(def);
            slot.at_load = at_load;
        }
        drop(draft);
        if let Some(r) = weak.upgrade() {
            r();
        }
    });
    for (op, button) in buttons.iter().enumerate() {
        let d = draft.clone();
        let a = active.clone();
        let f = flush.clone();
        let r = render.clone();
        let v = version.clone();
        let message = feedback.clone();
        button.connect_clicked(move |_| {
            if op != 1 {
                if let Err(e) = f() {
                    message.set_text(&e);
                    return;
                }
            }
            let mut d = d.borrow_mut();
            let index = a.get();
            match op {
                0 => {
                    if d.actions.len() >= 64 {
                        message.set_text("A phase supports at most 64 action blocks");
                        return;
                    }
                    let def = action::find("no_op", &v).unwrap();
                    d.actions.push(action::Action::new(def));
                    a.set(d.actions.len() - 1);
                }
                1 => {
                    if index < d.actions.len() {
                        d.actions.remove(index);
                    }
                }
                2 | 3 => {
                    let next = if op == 2 {
                        index.checked_sub(1)
                    } else {
                        index.checked_add(1)
                    };
                    if let Some(next) = next.filter(|n| *n < d.actions.len()) {
                        d.actions.swap(index, next);
                        a.set(next);
                    }
                }
                _ => {}
            }
            drop(d);
            r();
        });
    }
    render();
    let version = version.clone();
    Rc::new(move || {
        let _ = &render;
        flush()?;
        let d = draft.borrow().clone();
        d.validate(&version)?;
        Ok(d)
    })
}
fn callback_form(
    parent: &gtk::Box,
    original: &Callbacks,
    version: &str,
    feedback: &gtk::Label,
) -> ActionGet {
    parent.append(&label("Build action blocks for each phase using the values you set here. Editing actions that read gesture data is not available yet."));
    let phases = gtk::DropDown::from_strings(&["Start", "Update", "Finish"]);
    phases.set_widget_name("gesture-phase");
    parent.append(&phases);
    let enabled = gtk::CheckButton::with_label("Use this phase");
    enabled.set_widget_name("gesture-phase-enabled");
    parent.append(&enabled);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    parent.append(&body);
    let draft = Rc::new(RefCell::new(original.clone()));
    let active = Rc::new(Cell::new(0usize));
    let busy = Rc::new(Cell::new(false));
    type WorkflowGet = Rc<dyn Fn() -> Result<Workflow, String>>;
    let get = Rc::new(RefCell::new(None::<WorkflowGet>));
    let flush: Submit = Rc::new({
        let d = draft.clone();
        let a = active.clone();
        let get = get.clone();
        let enabled = enabled.clone();
        move || {
            let value = if enabled.is_active() {
                Some(get.borrow().as_ref().ok_or("Phase form missing")?()?)
            } else {
                None
            };
            let mut d = d.borrow_mut();
            match a.get() {
                0 => d.start = value,
                1 => d.update = value,
                _ => d.finish = value,
            };
            Ok(())
        }
    });
    let render: Rc<dyn Fn()> = Rc::new({
        let d = draft.clone();
        let a = active.clone();
        let b = busy.clone();
        let body = body.clone();
        let enabled = enabled.clone();
        let get = get.clone();
        let version = version.to_string();
        let feedback = feedback.clone();
        move || {
            b.set(true);
            while let Some(child) = body.first_child() {
                body.remove(&child);
            }
            let d = d.borrow();
            let original = d.phases()[a.get()].cloned();
            enabled.set_active(original.is_some());
            body.set_sensitive(enabled.is_active());
            *get.borrow_mut() = Some(workflow_form(
                &body,
                &original.unwrap_or_default(),
                &version,
                &feedback,
            ));
            b.set(false);
        }
    });
    let weak = Rc::downgrade(&render);
    let f = flush.clone();
    let a = active.clone();
    let b = busy.clone();
    let message = feedback.clone();
    phases.connect_selected_notify(move |p| {
        if b.get() {
            return;
        }
        if let Err(e) = f() {
            b.set(true);
            p.set_selected(a.get() as u32);
            b.set(false);
            message.set_text(&e);
            return;
        }
        a.set(p.selected() as usize);
        if let Some(r) = weak.upgrade() {
            r();
        }
    });
    let weak = body.downgrade();
    enabled.connect_toggled(move |e| {
        if let Some(body) = weak.upgrade() {
            body.set_sensitive(e.is_active());
        }
    });
    render();
    Rc::new(move || {
        let _ = &render;
        flush()?;
        Ok(GestureAction::Callbacks(draft.borrow().clone()))
    })
}
fn action_form(
    parent: &gtk::Box,
    original: &GestureAction,
    version: &str,
    feedback: &gtk::Label,
) -> ActionGet {
    let kind = gtk::DropDown::from_strings(&[
        "Built-in Gesture",
        "Phase Action Blocks",
        "Legacy Finish Action Blocks",
    ]);
    kind.set_widget_name("gesture-action-kind");
    parent.append(&kind);
    let index = match original {
        GestureAction::Builtin(_) | GestureAction::NativeDispatcher { .. } => 0,
        GestureAction::Callbacks(_) => 1,
        GestureAction::LegacyFinish(_) => 2,
    };
    kind.set_selected(index);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    parent.append(&body);
    let active = Rc::new(Cell::new(index));
    let busy = Rc::new(Cell::new(false));
    let draft = Rc::new(RefCell::new(original.clone()));
    let get = Rc::new(RefCell::new(None::<ActionGet>));
    let flush: Submit = Rc::new({
        let draft = draft.clone();
        let get = get.clone();
        move || {
            if let Some(g) = get.borrow().as_ref() {
                *draft.borrow_mut() = g()?;
            }
            Ok(())
        }
    });
    let render: Rc<dyn Fn()> = Rc::new({
        let body = body.clone();
        let draft = draft.clone();
        let get = get.clone();
        let version = version.to_string();
        let feedback = feedback.clone();
        move || {
            while let Some(child) = body.first_child() {
                body.remove(&child);
            }
            let next: ActionGet = match &*draft.borrow() {
                GestureAction::Builtin(name) => {
                    let choices = gtk::DropDown::from_strings(&[
                        "Switch workspace",
                        "Resize window",
                        "Move window",
                        "Special workspace",
                        "Close window",
                        "Float or tile window",
                        "Fullscreen or maximize",
                        "Cursor zoom",
                        "Cursor zoom (alias)",
                        "Scroll movement",
                        "Remove registration",
                    ]);
                    compact(&choices);
                    choices.set_widget_name("gesture-builtin");
                    choices.set_selected(
                        gesture::BUILTINS
                            .iter()
                            .position(|s| *s == name)
                            .unwrap_or(0) as u32,
                    );
                    body.append(&choices);
                    Rc::new(move || {
                        Ok(GestureAction::Builtin(
                            gesture::BUILTINS
                                .get(choices.selected() as usize)
                                .ok_or("Choose a gesture action")?
                                .to_string(),
                        ))
                    })
                }
                GestureAction::NativeDispatcher { .. } => {
                    Rc::new(|| Err("Native dispatchers require the native gesture form".into()))
                }
                GestureAction::Callbacks(c) => callback_form(&body, c, &version, &feedback),
                GestureAction::LegacyFinish(w) => {
                    body.append(&label("Legacy finish callbacks receive no event data."));
                    let g = workflow_form(&body, w, &version, &feedback);
                    Rc::new(move || Ok(GestureAction::LegacyFinish(g()?)))
                }
            };
            *get.borrow_mut() = Some(next);
        }
    });
    let weak = Rc::downgrade(&render);
    let f = flush.clone();
    let d = draft.clone();
    let a = active.clone();
    let b = busy.clone();
    let message = feedback.clone();
    kind.connect_selected_notify(move |p| {
        if b.get() {
            return;
        }
        if let Err(e) = f() {
            b.set(true);
            p.set_selected(a.get());
            b.set(false);
            message.set_text(&e);
            return;
        }
        a.set(p.selected());
        *d.borrow_mut() = match p.selected() {
            1 => GestureAction::Callbacks(Callbacks {
                start: Some(Workflow::default()),
                ..Default::default()
            }),
            2 => GestureAction::LegacyFinish(Workflow::default()),
            _ => GestureAction::Builtin("workspace".into()),
        };
        if let Some(r) = weak.upgrade() {
            r();
        }
    });
    render();
    Rc::new(move || {
        let _ = &render;
        flush()?;
        Ok(draft.borrow().clone())
    })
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
fn apply_button(name: &str) -> gtk::Button {
    let b = gtk::Button::with_label("Apply");
    b.set_widget_name(name);
    b.set_halign(gtk::Align::End);
    b.add_css_class("suggested-action");
    b
}
/// What a gesture's list row says under its title.
fn summary(spec: &Spec) -> String {
    let mut parts = Vec::new();
    if spec.legacy {
        parts.push("Imported".to_owned());
    }
    if let Some(m) = &spec.mods {
        parts.push(format!("with {}", display(m)));
    }
    if let Some(s) = &spec.scale {
        parts.push(format!("motion × {}", display(s)));
    }
    if parts.is_empty() {
        parts.push("No modifiers".into());
    }
    parts.join(" · ")
}
/// The page for one gesture. Fingers, direction, modifiers and the inhibit
/// switch change the draft at once; the motion multiplier, action and extra
/// parameters go in with their Apply buttons. Every change reads the whole
/// page, so switching gestures or closing commits typed edits too.
fn editor(
    parent: &gtk::Box,
    state: &Shared,
    original: &Spec,
    status: &gtk::Label,
    feedback: &gtk::Label,
    changed: Rc<dyn Fn()>,
    unset_copy: Rc<dyn Fn()>,
) -> Submit {
    let version = state.borrow().draft.version.clone();
    let group = adw::PreferencesGroup::builder()
        .title("This Gesture")
        .build();
    group.set_widget_name("gesture-details");
    if original.legacy {
        group.set_description(Some("Imported .conf gesture. Edits join Review Source Copy; no touchpad input or dispatcher is run."));
    }
    parent.append(&group);
    let fingers = adw::SpinRow::with_range(2., 9., 1.);
    fingers.set_title("Fingers");
    fingers.set_value(if let Value::Int(n) = original.fingers {
        n as f64
    } else {
        3.
    });
    fingers.set_widget_name("gesture-fingers");
    group.add(&fingers);
    let direction = adw::ComboRow::builder()
        .title("Direction")
        .model(&gtk::StringList::new(&[
            "Any swipe",
            "Left",
            "Right",
            "Up",
            "Down",
            "Horizontal",
            "Vertical",
            "Any pinch",
            "Pinch in",
            "Pinch out",
        ]))
        .build();
    direction.set_widget_name("gesture-direction");
    let original_direction = gesture::Direction::parse(&original.direction).unwrap();
    let direction_index = gesture::DIRECTIONS
        .iter()
        .position(|s| *s == original_direction.name())
        .unwrap() as u32;
    direction.set_selected(direction_index);
    group.add(&direction);
    let mask = gesture::modifier_mask(original.mods.as_ref()).unwrap();
    let modifiers_row = adw::ExpanderRow::builder()
        .title("Modifiers")
        .subtitle("Keys held during the gesture; they must match exactly")
        .build();
    modifiers_row.set_widget_name("gesture-modifiers");
    let modifiers = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(2)
        .max_children_per_line(4)
        .homogeneous(true)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(12)
        .margin_end(12)
        .build();
    let checks = gesture::MODIFIERS
        .iter()
        .map(|(name, bit)| {
            let check = gtk::CheckButton::with_label(name);
            check.set_active(mask & bit != 0);
            modifiers.insert(&check, -1);
            (*name, *bit, check)
        })
        .collect::<Vec<_>>();
    modifiers_row.add_row(&modifiers);
    group.add(&modifiers_row);
    let initial_inhibit = original
        .disable_inhibit
        .as_ref()
        .map(hyprland_editor_core::animation::enabled)
        .transpose()
        .unwrap()
        .unwrap_or(false);
    let inhibit = adw::SwitchRow::builder()
        .title("Works While Shortcuts Are Inhibited")
        .active(initial_inhibit)
        .build();
    inhibit.set_widget_name("gesture-disable-inhibit");
    group.add(&inhibit);
    let scale_set = adw::ExpanderRow::builder()
        .title("Motion Multiplier")
        .subtitle("How far the action moves per finger movement")
        .show_enable_switch(true)
        .enable_expansion(original.scale.is_some())
        .build();
    scale_set.set_widget_name("gesture-scale-set");
    let scale_row = inset();
    let scale_shown = original.scale.as_ref().map_or("1".into(), |v| match v {
        Value::Float(n) if original.legacy => (*n as f32).to_string(),
        _ => display(v),
    });
    let scale = entry(&scale_row, "Multiplier", &scale_shown, "gesture-scale");
    let n = original
        .scale
        .as_ref()
        .map(|v| hyprland_editor_core::animation::number(v, true).unwrap())
        .unwrap_or(1.);
    let invert = gtk::CheckButton::with_label("Invert motion");
    invert.set_sensitive(version == AUDITED_MAIN);
    invert.set_visible(!original.legacy);
    invert.set_active(n < 0. && !original.legacy);
    scale_row.append(&invert);
    let slider = gtk::Scale::with_range(
        gtk::Orientation::Horizontal,
        if version == AUDITED_MAIN {
            0.1
        } else {
            gesture::MIN_SCALE
        },
        10.,
        0.01,
    );
    slider.set_draw_value(false);
    slider.set_value(if original.legacy {
        n.clamp(gesture::MIN_SCALE, 10.)
    } else {
        n.abs().clamp(gesture::MIN_SCALE, 10.)
    });
    if original.legacy {
        scale_row.append(&label("Native motion multipliers are clamped to 0.1–10; negative values do not invert motion."));
    }
    scale_row.append(&slider);
    {
        let weak = scale.downgrade();
        let invert = invert.downgrade();
        slider.connect_value_changed(move |s| {
            if let (Some(e), Some(invert)) = (weak.upgrade(), invert.upgrade()) {
                e.set_text(&(s.value() * if invert.is_active() { -1. } else { 1. }).to_string());
            }
        });
    }
    {
        let weak = scale.downgrade();
        invert.connect_toggled(move |invert| {
            if let Some(e) = weak.upgrade() {
                if let Ok(n) = e.text().parse::<f64>() {
                    e.set_text(&(n.abs() * if invert.is_active() { -1. } else { 1. }).to_string());
                }
            }
        });
    }
    let apply_scale = apply_button("gesture-scale-apply");
    scale_row.append(&apply_scale);
    scale_set.add_row(&scale_row);
    group.add(&scale_set);
    let unset = adw::ActionRow::builder()
        .title("Add an Unset Copy")
        .subtitle("A declaration after this one that removes this gesture")
        .activatable(true)
        .build();
    unset.set_widget_name("gesture-create-unset");
    unset.add_prefix(&gtk::Image::from_icon_name("list-add-symbolic"));
    unset.connect_activated(move |_| unset_copy());
    group.add(&unset);

    let does = adw::PreferencesGroup::builder().title("Does").build();
    does.set_widget_name("gesture-action-group");
    parent.append(&does);
    let action_row = adw::ExpanderRow::builder()
        .title("Action")
        .subtitle(
            title(original)
                .rsplit(" · ")
                .next()
                .unwrap_or("")
                .to_owned(),
        )
        .expanded(true)
        .build();
    action_row.set_widget_name("gesture-action-row");
    let action_panel = inset();
    let action = if original.legacy {
        native::form(&action_panel, &original.action)
    } else {
        action_form(&action_panel, &original.action, &version, feedback)
    };
    let apply_action = apply_button("gesture-action-apply");
    action_panel.append(&apply_action);
    action_row.add_row(&action_panel);
    does.add(&action_row);
    let extra_row = adw::ExpanderRow::builder()
        .title("Extra Parameters")
        .subtitle("Mode, zoom level and workspace name for actions that use them")
        .build();
    extra_row.set_widget_name("gesture-extra");
    let extra = inset();
    let mode = text_field(&extra, "Mode", original.mode.clone(), "gesture-mode");
    let zoom = text_field(
        &extra,
        "Zoom Level",
        original.zoom_level.clone(),
        "gesture-zoom",
    );
    let workspace = text_field(
        &extra,
        "Workspace Name",
        original.workspace_name.clone(),
        "gesture-workspace",
    );
    let hint = label("Mode: float/tile/toggle; fullscreen/maximize; cursor zoom mult/live/toggle. Parameters are kept when a different action ignores them.");
    hint.add_css_class("dim-label");
    extra.append(&hint);
    let apply_extra = apply_button("gesture-extra-apply");
    extra.append(&apply_extra);
    extra_row.add_row(&extra);
    does.add(&extra_row);

    let original = original.clone();
    let state = state.clone();
    let status = status.clone();
    let submit: Submit = Rc::new({
        let (fingers, direction, inhibit, scale_set) = (
            fingers.downgrade(),
            direction.downgrade(),
            inhibit.downgrade(),
            scale_set.downgrade(),
        );
        let checks: Vec<_> = checks
            .iter()
            .map(|(name, bit, c)| (*name, *bit, c.downgrade()))
            .collect();
        let scale = scale.downgrade();
        move || {
            let gone = || "The gesture page was closed".to_owned();
            let (Some(fingers), Some(direction), Some(inhibit), Some(scale_set), Some(scale)) = (
                fingers.upgrade(),
                direction.upgrade(),
                inhibit.upgrade(),
                scale_set.upgrade(),
                scale.upgrade(),
            ) else {
                return Err(gone());
            };
            let mut spec = original.clone();
            fingers.update();
            spec.fingers = Value::Int(fingers.value() as i64);
            if direction.selected() != direction_index {
                spec.direction = gesture::DIRECTIONS
                    .get(direction.selected() as usize)
                    .ok_or("Choose a direction")?
                    .to_string();
            }
            let active = |c: &gtk::glib::WeakRef<gtk::CheckButton>| {
                c.upgrade().is_some_and(|c| c.is_active())
            };
            let new_mask = checks.iter().fold(
                0,
                |mask, (_, bit, c)| {
                    if active(c) {
                        mask | bit
                    } else {
                        mask
                    }
                },
            );
            if new_mask != mask {
                let raw = checks
                    .iter()
                    .filter(|(_, _, c)| active(c))
                    .map(|(name, _, _)| *name)
                    .collect::<Vec<_>>()
                    .join(" ");
                spec.mods = (!raw.is_empty()).then_some(Value::String(raw));
            }
            spec.scale = if !scale_set.enables_expansion() {
                None
            } else if scale.text().as_str() == scale_shown {
                original.scale.clone().or(Some(Value::Int(1)))
            } else {
                Some(Value::Float(
                    scale
                        .text()
                        .parse::<f64>()
                        .map_err(|_| "Enter a finite motion multiplier")?,
                ))
            };
            if inhibit.is_active() != initial_inhibit {
                spec.disable_inhibit = Some(Value::Bool(inhibit.is_active()));
            }
            spec.mode = mode();
            spec.zoom_level = zoom();
            spec.workspace_name = workspace();
            spec.action = action()?;
            let mut draft = current(&state);
            let slot = draft
                .declarations
                .iter_mut()
                .find(|s| s.id == spec.id)
                .ok_or("Gesture declaration removed")?;
            *slot = spec;
            state.borrow_mut().replace_gestures(draft)?;
            changed();
            super::summary(&state, &status);
            Ok(())
        }
    });
    // Every control commits the whole page; handlers hold it weakly so the
    // page can go away.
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
        fingers.connect_value_notify(move |_| commit());
    }
    {
        let commit = commit.clone();
        direction.connect_selected_notify(move |_| commit());
    }
    {
        let commit = commit.clone();
        inhibit.connect_active_notify(move |_| commit());
    }
    {
        let commit = commit.clone();
        scale_set.connect_enable_expansion_notify(move |_| commit());
    }
    for (_, _, check) in &checks {
        let commit = commit.clone();
        check.connect_toggled(move |_| commit());
    }
    for b in [&apply_scale, &apply_action, &apply_extra] {
        let commit = commit.clone();
        b.connect_clicked(move |_| commit());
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
    let (win, root, content) = super::controls::editor_window(parent, "Gestures", 700);
    let intro = label(
        if state
            .borrow()
            .legacy_sources
            .contains_key(&state.borrow().draft.version)
        {
            "Touchpad gestures from your config. Earlier gestures are registered first; your desktop input stays unchanged."
        } else {
            "Touchpad gestures: how many fingers, which way, and what happens. Earlier gestures are registered first."
        },
    );
    intro.add_css_class("dim-label");
    content.append(&intro);
    let list = adw::PreferencesGroup::builder().title("Gestures").build();
    list.set_widget_name("gesture-list");
    let undo = icon("edit-undo-symbolic", "Undo the last change", true);
    undo.set_widget_name("gesture-undo");
    list.set_header_suffix(Some(&undo));
    content.append(&list);
    let host = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.append(&host);
    let feedback = label("");
    feedback.set_widget_name("gesture-feedback");
    content.append(&feedback);
    let check = gtk::Button::with_label("Check Gesture Relationships");
    check.set_widget_name("gesture-check");
    check.set_halign(gtk::Align::Start);
    content.append(&check);
    let sample_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let sample_kind = gtk::DropDown::from_strings(&["Swipe", "Pinch"]);
    let sample_phase = gtk::DropDown::from_strings(&["Start", "Update", "Finish"]);
    sample_box.append(&sample_kind);
    sample_box.append(&sample_phase);
    let sample = gtk::Button::with_label("Inspect Sample Callback Data");
    sample_box.append(&sample);
    sample_box.append(&label("Synthetic data only. This does not run callbacks, inject touchpad input or preview compositor effects."));
    let sample_text = label("");
    sample_box.append(&sample_text);
    content.append(
        &gtk::Expander::builder()
            .label("Callback Data Sample")
            .child(&sample_box)
            .build(),
    );
    {
        let (sample_kind, sample_phase, sample_text) = (
            sample_kind.downgrade(),
            sample_phase.downgrade(),
            sample_text.downgrade(),
        );
        sample.connect_clicked(move |_| {
            let (Some(sample_kind), Some(sample_phase), Some(sample_text)) = (
                sample_kind.upgrade(),
                sample_phase.upgrade(),
                sample_text.upgrade(),
            ) else {
                return;
            };
            let kind = if sample_kind.selected() == 0 {
                EventKind::Swipe
            } else {
                EventKind::Pinch
            };
            let phase = match sample_phase.selected() {
                0 => Phase::Start,
                1 => Phase::Update,
                _ => Phase::Finish,
            };
            let event = EventSample {
                phase,
                kind,
                direction: if kind == EventKind::Swipe {
                    gesture::Direction::Left
                } else {
                    gesture::Direction::PinchIn
                },
                time_ms: 123,
                fingers: 3,
                delta: [-12., 5.],
                scale: 1.2,
                rotation: 10.,
                cancelled: false,
            };
            sample_text.set_text(&serde_json::to_string_pretty(&event.payload().unwrap()).unwrap());
        });
    }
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

    let selected = Rc::new(Cell::new(0usize));
    let commit = Rc::new(RefCell::new(None::<Submit>));
    let flush: Submit = Rc::new({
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
        Rc::new(move |all| {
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
            // 0 add, 1 duplicate, 2 remove, 3 unset copy, 4 up, 5 down.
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
                    if op != 2 {
                        if let Err(e) = flush() {
                            feedback.set_text(&e);
                            return;
                        }
                    }
                    let mut draft = current(&state);
                    let n = draft.declarations.len();
                    let target = match op {
                        0 => {
                            let mut spec = Spec::new(&unique(&draft));
                            spec.legacy = state
                                .borrow()
                                .legacy_sources
                                .contains_key(&state.borrow().draft.version);
                            draft.declarations.push(spec);
                            n
                        }
                        1 | 3 if index < n => {
                            let old = &draft.declarations[index];
                            let mut spec = if op == 3 { old.unset() } else { old.clone() };
                            spec.id = unique(&draft);
                            draft.declarations.insert(index + 1, spec);
                            index + 1
                        }
                        2 if index < n => {
                            draft.declarations.remove(index);
                            index.min(n.saturating_sub(2))
                        }
                        4 if index > 0 && index < n => {
                            draft.declarations.swap(index, index - 1);
                            index - 1
                        }
                        5 if index + 1 < n => {
                            draft.declarations.swap(index, index + 1);
                            index + 1
                        }
                        _ => return,
                    };
                    let result = state.borrow_mut().replace_gestures(draft);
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
            for (i, spec) in draft.declarations.iter().enumerate() {
                let row = adw::ActionRow::builder()
                    .title(gtk::glib::markup_escape_text(&title(spec)))
                    .subtitle(gtk::glib::markup_escape_text(&summary(spec)))
                    .activatable(true)
                    .build();
                row.set_widget_name(&format!("gesture-row-{i}"));
                let mark = gtk::Image::from_icon_name("object-select-symbolic");
                mark.set_opacity(if i == selected.get() { 1. } else { 0. });
                row.add_prefix(&mark);
                if i == selected.get() {
                    row.add_css_class("selected-rule");
                }
                for (op, name, tip, enabled) in [
                    (4u8, "go-up-symbolic", "Move up (registered earlier)", i > 0),
                    (5, "go-down-symbolic", "Move down", i + 1 < len),
                    (1, "edit-copy-symbolic", "Duplicate", true),
                    (2, "user-trash-symbolic", "Remove", true),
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
            let add = adw::ActionRow::builder()
                .title("Add Gesture")
                .activatable(true)
                .build();
            add.set_widget_name("gesture-add");
            add.add_prefix(&gtk::Image::from_icon_name("list-add-symbolic"));
            {
                let change = change.clone();
                add.connect_activated(move |_| change(0, 0));
            }
            list.add(&add);
            rows.borrow_mut().push(add.upcast());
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
            let index = selected.get();
            let unset_copy: Rc<dyn Fn()> = {
                let change = change.clone();
                Rc::new(move || change(3, index))
            };
            *commit.borrow_mut() = draft
                .declarations
                .get(index)
                .map(|s| editor(&host, &state, s, &status, &feedback, only_list, unset_copy));
            if draft.is_empty() {
                let empty = label("No gestures yet. Add one to switch workspaces or move windows with a touchpad swipe.");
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
            let s = state.borrow();
            let d = s
                .gestures
                .get(&s.draft.version)
                .cloned()
                .unwrap_or_default();
            let message = match d.findings(&s.draft.version) {
                Ok(messages) if messages.is_empty() => {
                    "No registration conflicts found in this draft. Runtime state remains unverified."
                        .into()
                }
                Ok(messages) => messages.join("\n").chars().take(4096).collect(),
                Err(e) => e,
            };
            feedback.set_text(&message);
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
            .unwrap_or_else(|| panic!("Missing gesture widget {name}"))
            .downcast()
            .unwrap()
    }
    fn click(win: &adw::Window, name: &str) {
        for e in descendants(win.upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
        {
            e.set_expanded(true);
        }
        descendants(win.upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.label().as_deref() == Some(name))
            .unwrap_or_else(|| panic!("Missing button {name}"))
            .emit_clicked();
    }
    fn capture(win: &adw::Window, suffix: &str) {
        let context = gtk::glib::MainContext::default();
        for _ in 0..10 {
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        if let Ok(path) = std::env::var("HYPRLAND_EDITOR_TEST_CAPTURE") {
            let paintable = gtk::WidgetPaintable::new(Some(win));
            let snapshot = gtk::Snapshot::new();
            paintable.snapshot(&snapshot, win.width() as f64, win.height() as f64);
            win.renderer()
                .unwrap()
                .render_texture(snapshot.to_node().unwrap(), None)
                .save_to_png(format!("{path}.{suffix}.png"))
                .unwrap();
        }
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
    let tip = |win: &adw::Window, row: &str, tip: &str| {
        descendants(widget::<gtk::Widget>(win, row).upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.tooltip_text().as_deref() == Some(tip))
            .unwrap_or_else(|| panic!("{tip}"))
            .emit_clicked();
        settle();
    };
    let press = |win: &adw::Window, name: &str| {
        widget::<gtk::Button>(win, name).emit_clicked();
        settle();
    };
    let selected = |win: &adw::Window, i: usize| {
        widget::<adw::ActionRow>(win, &format!("gesture-row-{i}")).has_css_class("selected-rule")
    };
    let state = super::initial_state();
    let status = label("");
    let win = show(parent, &state, &status);
    activate(&win, "gesture-add");
    // Fingers and direction change the draft at once.
    widget::<adw::SpinRow>(&win, "gesture-fingers").set_value(4.);
    widget::<adw::ComboRow>(&win, "gesture-direction").set_selected(1);
    assert!(state.borrow().dirty());
    assert_eq!(current(&state).declarations[0].fingers, Value::Int(4));
    assert_eq!(current(&state).declarations[0].direction, "left");
    widget::<adw::ExpanderRow>(&win, "gesture-scale-set").set_enable_expansion(true);
    widget::<gtk::Entry>(&win, "gesture-scale").set_text("2");
    press(&win, "gesture-scale-apply");
    assert_eq!(
        current(&state).declarations[0].scale,
        Some(Value::Float(2.))
    );
    assert!(widget::<adw::ActionRow>(&win, "gesture-row-0")
        .subtitle()
        .unwrap()
        .contains("motion × 2"));
    tip(&win, "gesture-row-0", "Duplicate");
    assert_eq!(current(&state).declarations.len(), 2);
    assert!(selected(&win, 1));
    // An invalid multiplier keeps the gesture selected and the window open.
    let generation = state.borrow().generation;
    widget::<gtk::Entry>(&win, "gesture-scale").set_text("-2");
    activate(&win, "gesture-row-0");
    assert!(selected(&win, 1));
    assert_eq!(state.borrow().generation, generation);
    win.close();
    settle();
    assert!(win.is_visible(), "Invalid form must keep its window open");
    for dialog in gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<adw::MessageDialog>().ok())
    {
        dialog.close();
    }
    widget::<gtk::Entry>(&win, "gesture-scale").set_text("3");
    press(&win, "gesture-scale-apply");
    press(&win, "gesture-undo");
    assert_eq!(
        current(&state).declarations[1].scale,
        Some(Value::Float(2.))
    );
    tip(&win, "gesture-row-1", "Remove");
    activate(&win, "gesture-create-unset");
    assert_eq!(current(&state).declarations.len(), 2);
    let registration = current(&state)
        .registrations(hyprland_editor_core::BASELINE)
        .unwrap();
    assert!(registration.iter().all(|r| r.result.is_ok()));
    tip(&win, "gesture-row-1", "Move up (registered earlier)");
    click(&win, "Check Gesture Relationships");
    assert!(!widget::<gtk::Label>(&win, "gesture-feedback")
        .text()
        .starts_with("No registration"));
    press(&win, "gesture-undo");
    tip(&win, "gesture-row-0", "Remove");
    assert_eq!(current(&state).declarations.len(), 1);
    widget::<gtk::DropDown>(&win, "gesture-action-kind").set_selected(1);
    click(&win, "Add Action Block");
    click(&win, "Add Action Block");
    click(&win, "↑ Block");
    click(&win, "Remove Block");
    widget::<gtk::DropDown>(&win, "gesture-phase").set_selected(2);
    widget::<gtk::CheckButton>(&win, "gesture-phase-enabled").set_active(true);
    // An explicitly present empty finish function must survive GUI editing.
    press(&win, "gesture-action-apply");
    let GestureAction::Callbacks(c) = &current(&state).declarations[0].action else {
        panic!("{}", widget::<gtk::Label>(&win, "gesture-feedback").text())
    };
    assert_eq!(c.start.as_ref().unwrap().actions.len(), 1);
    assert!(c.finish.as_ref().unwrap().actions.is_empty());
    widget::<gtk::DropDown>(&win, "gesture-phase").set_selected(0);
    capture(&win, "gestures-callbacks");
    let export = state.borrow().export_lua().unwrap();
    let report = hyprland_editor_core::lua::parse(
        &export,
        hyprland_editor_core::BASELINE,
        &state.borrow().catalogue,
    )
    .unwrap();
    assert!(!report.opaque_effects);
    assert!(report
        .gestures
        .same_declarations(&current(&state), hyprland_editor_core::BASELINE));
    // Narrow windows still fit.
    win.set_default_size(360, 760);
    settle();
    let (min, _, _, _) = win
        .content()
        .unwrap()
        .measure(gtk::Orientation::Horizontal, -1);
    assert!(min <= 340, "the gesture editor requires {min}px");
    let weak = widget::<gtk::Widget>(&win, "gesture-details").downgrade();
    win.close();
    drop(win);
    settle();
    assert!(
        weak.upgrade().is_none(),
        "Gesture controls leaked after closing"
    );
    // Imported aliases and coercible scalar spellings are kept until changed.
    let report = hyprland_editor_core::lua::parse("hl.gesture{fingers=3,direction='L',action='cursorZoom',mods='notWINd',scale='2',disable_inhibit='1',zoom_level=2.0}", hyprland_editor_core::BASELINE, &state.borrow().catalogue).unwrap();
    state
        .borrow_mut()
        .replace_gestures(report.gestures.clone())
        .unwrap();
    let win = show(parent, &state, &status);
    press(&win, "gesture-action-apply");
    assert_eq!(current(&state), report.gestures);
    capture(&win, "gestures");
    win.close();
    drop(win);
    state.borrow_mut().draft.version = AUDITED_MAIN.into();
    let win = show(parent, &state, &status);
    activate(&win, "gesture-add");
    widget::<adw::ExpanderRow>(&win, "gesture-scale-set").set_enable_expansion(true);
    widget::<gtk::Entry>(&win, "gesture-scale").set_text("-0.1");
    press(&win, "gesture-scale-apply");
    assert_eq!(
        current(&state).declarations[0].scale,
        Some(Value::Float(-0.1))
    );
    let weak_state = Rc::downgrade(&state);
    win.close();
    drop(win);
    drop(state);
    settle();
    assert!(
        weak_state.upgrade().is_none(),
        "Closed gesture editor retained its draft state"
    );
}
