//! Rows that edit one theme token: the theme's own value on the Theme page,
//! or a part's override ("From theme" until changed, with a reset button).
use super::theme::{self, Kind, Token};
use adw::prelude::*;
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

type Callback = Rc<dyn Fn()>;
/// Moves a row's control to a value.
type Show = Rc<dyn Fn(&Value)>;

pub(crate) struct Binding {
    pub set: Rc<dyn Fn(Value)>,
    /// For a part's override: clear it and return the inherited value.
    pub reset: Option<Rc<dyn Fn() -> Value>>,
    pub overridden: Rc<dyn Fn() -> bool>,
}

impl Binding {
    /// Edits the theme itself; `changed` runs after every edit.
    pub fn theme(key: &'static str, changed: Rc<dyn Fn()>) -> Binding {
        Binding {
            set: Rc::new(move |v| {
                theme::with(|c| c.design.set_theme(key, v));
                changed();
            }),
            reset: None,
            overridden: Rc::new(|| false),
        }
    }
    /// Edits `part`'s override of `key`.
    pub fn part(part: &'static str, key: &'static str, changed: Rc<dyn Fn()>) -> Binding {
        let after = changed.clone();
        Binding {
            set: Rc::new(move |v| {
                theme::with(|c| c.design.set_override(part, key, v));
                changed();
            }),
            reset: Some(Rc::new(move || {
                let value = theme::with(|c| {
                    c.design.clear_override(part, key);
                    c.design.inherited(part).get(key)
                });
                after();
                value.unwrap_or(Value::Null)
            })),
            overridden: Rc::new(move || theme::with(|c| c.design.overridden(part, key))),
        }
    }
}

fn css_color(c: &gtk::gdk::RGBA) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (c.red() * 255.).round() as u8,
        (c.green() * 255.).round() as u8,
        (c.blue() * 255.).round() as u8
    )
}

/// A row for `token` showing `value`.
pub(crate) fn row(token: &Token, value: &Value, binding: Binding) -> gtk::Widget {
    // Set while the control is moved by a reset, so it doesn't write an override.
    let syncing = Rc::new(Cell::new(false));
    // Runs after each edit: updates the reset button and subtitle.
    let after: Rc<RefCell<Option<Callback>>> = Rc::default();
    let send = {
        let (set, syncing, after) = (binding.set.clone(), syncing.clone(), after.clone());
        move |v: Value| {
            if syncing.get() {
                return;
            }
            set(v);
            let after = after.borrow().clone();
            if let Some(after) = after {
                after();
            }
        }
    };
    let (widget, show): (gtk::Widget, Show) = match token.kind {
        Kind::Color => {
            let row = adw::ActionRow::builder().title(token.title).build();
            let dialog = gtk::ColorDialog::new();
            dialog.set_with_alpha(false);
            let button = gtk::ColorDialogButton::new(Some(dialog));
            button.set_valign(gtk::Align::Center);
            button.connect_rgba_notify(move |b| send(json!(css_color(&b.rgba()))));
            row.add_suffix(&button);
            row.set_activatable_widget(Some(&button));
            let show = move |v: &Value| {
                if let Some(c) = v.as_str().and_then(|s| gtk::gdk::RGBA::parse(s).ok()) {
                    button.set_rgba(&c);
                }
            };
            (row.upcast(), Rc::new(show))
        }
        Kind::Int(max) => {
            let row = adw::SpinRow::with_range(0., max as f64, 1.);
            row.set_title(token.title);
            row.set_update_policy(gtk::SpinButtonUpdatePolicy::Always);
            row.connect_value_notify(move |r| send(json!(r.value().round() as u64)));
            let r = row.clone();
            let show = move |v: &Value| r.set_value(v.as_f64().unwrap_or(0.));
            (row.upcast(), Rc::new(show))
        }
        Kind::Fraction => {
            let row = adw::SpinRow::with_range(0., 1., 0.05);
            row.set_title(token.title);
            row.set_digits(2);
            row.set_update_policy(gtk::SpinButtonUpdatePolicy::Always);
            row.connect_value_notify(move |r| send(json!((r.value() * 100.).round() / 100.)));
            let r = row.clone();
            let show = move |v: &Value| r.set_value(v.as_f64().unwrap_or(1.));
            (row.upcast(), Rc::new(show))
        }
        Kind::Switch => {
            let row = adw::SwitchRow::builder().title(token.title).build();
            row.connect_active_notify(move |r| send(json!(r.is_active())));
            let r = row.clone();
            let show = move |v: &Value| r.set_active(v.as_bool().unwrap_or(false));
            (row.upcast(), Rc::new(show))
        }
        Kind::Text => {
            let row = adw::EntryRow::builder().title(token.title).build();
            row.connect_changed(move |e| send(json!(e.text().to_string())));
            let r = row.clone();
            let show = move |v: &Value| {
                let text = v.as_str().unwrap_or("");
                if r.text() != text {
                    r.set_text(text);
                }
            };
            (row.upcast(), Rc::new(show))
        }
        Kind::Weight => {
            let names: Vec<&str> = theme::WEIGHTS.iter().map(|w| w.1).collect();
            let model = gtk::StringList::new(&names);
            let row = adw::ComboRow::builder()
                .title(token.title)
                .model(&model)
                .build();
            row.connect_selected_notify(move |r| {
                if let Some(w) = theme::WEIGHTS.get(r.selected() as usize) {
                    send(json!(w.0));
                }
            });
            let r = row.clone();
            let show = move |v: &Value| {
                let weight = v.as_u64().unwrap_or(400) as u32;
                let at = theme::WEIGHTS
                    .iter()
                    .position(|w| w.0 >= weight)
                    .unwrap_or(1);
                r.set_selected(at as u32);
            };
            (row.upcast(), Rc::new(show))
        }
    };
    syncing.set(true);
    show(value);
    syncing.set(false);
    widget.set_widget_name(&format!("token-{}", token.key));
    let Some(reset) = binding.reset else {
        return widget;
    };
    // Overrides: a reset button while changed, and a subtitle saying where the value comes from.
    let button = gtk::Button::builder()
        .icon_name("edit-undo-symbolic")
        .tooltip_text("Use the theme's value")
        .valign(gtk::Align::Center)
        .build();
    button.add_css_class("flat");
    let action_row = widget.clone().downcast::<adw::ActionRow>().ok();
    let mark: Rc<dyn Fn()> = {
        let (button, action_row, overridden) = (
            button.downgrade(),
            action_row.as_ref().map(|r| r.downgrade()),
            binding.overridden.clone(),
        );
        Rc::new(move || {
            let changed = overridden();
            if let Some(b) = button.upgrade() {
                b.set_visible(changed);
            }
            if let Some(r) = action_row.as_ref().and_then(|r| r.upgrade()) {
                r.set_subtitle(if changed {
                    "Changed for this part"
                } else {
                    "From theme"
                });
            }
        })
    };
    {
        let (mark, show, syncing) = (mark.clone(), show.clone(), syncing.clone());
        button.connect_clicked(move |_| {
            let value = reset();
            syncing.set(true);
            show(&value);
            syncing.set(false);
            mark();
        });
    }
    if let Some(r) = &action_row {
        r.add_suffix(&button);
    } else if let Ok(entry) = widget.clone().downcast::<adw::EntryRow>() {
        entry.add_suffix(&button);
    }
    *after.borrow_mut() = Some(mark.clone());
    mark();
    widget
}
