use super::label;
use adw::prelude::*;
use hyprland_editor_core::{Setting, Value};
use std::{cell::RefCell, rc::Rc};
fn accessible_name(widget: &impl IsA<gtk::Accessible>, text: &str) {
    widget.update_property(&[gtk::accessible::Property::Label(text)]);
}
fn spin(value: f64, min: f64, max: f64, digits: u32) -> gtk::SpinButton {
    let w = gtk::SpinButton::with_range(min, max, if digits == 0 { 1. } else { 0.1 });
    w.set_digits(digits);
    // Out-of-range input snaps to the nearest bound instead of being rejected.
    w.set_update_policy(gtk::SpinButtonUpdatePolicy::Always);
    w.set_value(value);
    w.set_width_chars(9);
    w.connect_output(|w| {
        w.set_text(&w.value().to_string());
        gtk::glib::Propagation::Stop
    });
    w
}
pub(super) fn color_button(color: u32) -> gtk::ColorDialogButton {
    let dialog = gtk::ColorDialog::builder().with_alpha(true).build();
    let b = gtk::ColorDialogButton::new(Some(dialog));
    b.set_rgba(&gtk::gdk::RGBA::new(
        ((color >> 16) & 255) as f32 / 255.,
        ((color >> 8) & 255) as f32 / 255.,
        (color & 255) as f32 / 255.,
        (color >> 24) as f32 / 255.,
    ));
    b
}
pub(super) fn color_value(b: &gtk::ColorDialogButton) -> u32 {
    let c = b.rgba();
    let byte = |x: f32| (x.clamp(0., 1.) * 255.).round() as u32;
    (byte(c.alpha()) << 24) | (byte(c.red()) << 16) | (byte(c.green()) << 8) | byte(c.blue())
}
/// A dropdown of a setting's named choices. A current value that is not one
/// of them stays selectable, and settings that take other text get "Other…".
fn choice_form(
    name: &str,
    mut choices: Vec<super::choices::Choice>,
    custom: bool,
    value: Option<Value>,
    box_: &gtk::Box,
) -> Box<dyn Fn() -> Result<Value, String>> {
    if let Some(value) = value
        .as_ref()
        .filter(|v| !choices.iter().any(|c| &c.value == *v))
    {
        let label = match value {
            Value::String(t) => t.clone(),
            other => super::presentation::value_text(other),
        };
        choices.push(super::choices::Choice {
            value: value.clone(),
            label: format!("Current: {label}"),
        });
    }
    let mut labels: Vec<&str> = choices.iter().map(|c| c.label.as_str()).collect();
    if custom {
        labels.push("Other…");
    }
    let picker = gtk::DropDown::from_strings(&labels);
    picker.set_halign(gtk::Align::Start);
    accessible_name(&picker, name);
    let selected = value
        .as_ref()
        .and_then(|v| choices.iter().position(|c| &c.value == v))
        .unwrap_or(0);
    picker.set_selected(selected as u32);
    box_.append(&picker);
    let other = gtk::Entry::builder()
        .placeholder_text("Value, e.g. lua:mylayout")
        .max_length(16384)
        .visible(false)
        .build();
    box_.append(&other);
    let count = choices.len() as u32;
    let entry = other.clone();
    picker.connect_selected_notify(move |p| entry.set_visible(p.selected() == count));
    Box::new(move || {
        let index = picker.selected();
        if index == count {
            let text = other.text().trim().to_string();
            if text.is_empty() {
                return Err("Enter a value for Other".into());
            }
            return Ok(Value::String(text));
        }
        choices
            .get(index as usize)
            .map(|c| c.value.clone())
            .ok_or_else(|| "Choose a value".into())
    })
}

pub(super) fn form(
    setting: &Setting,
    value: Option<Value>,
    box_: &gtk::Box,
) -> Box<dyn Fn() -> Result<Value, String>> {
    let value = value.or_else(|| setting.known_default());
    let name = super::human_name(&setting.id);
    if let Some((choices, custom)) = super::choices::of(&setting.id, &setting.version) {
        return choice_form(&name, choices, custom, value, box_);
    }
    match setting.kind.as_str() {
        "Bool" => {
            let w = gtk::Switch::builder()
                .halign(gtk::Align::Start)
                .active(matches!(value, Some(Value::Bool(true))))
                .build();
            accessible_name(&w, &name);
            box_.append(&w);
            Box::new(move || Ok(Value::Bool(w.is_active())))
        }
        "Int" => {
            let v = if let Some(Value::Int(v)) = value {
                v as f64
            } else {
                0.
            };
            let w = spin(
                v,
                setting.bounds.min.unwrap_or(-2_147_483_648.),
                setting.bounds.max.unwrap_or(2_147_483_647.),
                0,
            );
            accessible_name(&w, &name);
            box_.append(&w);
            Box::new(move || {
                w.update();
                Ok(Value::Int(w.value() as i64))
            })
        }
        "Float" => {
            let v = if let Some(Value::Float(v)) = value {
                v
            } else {
                0.
            };
            let w = spin(
                v,
                setting.bounds.min.unwrap_or(-1_000_000.),
                setting.bounds.max.unwrap_or(1_000_000.),
                6,
            );
            accessible_name(&w, &name);
            box_.append(&w);
            Box::new(move || {
                w.update();
                Ok(Value::Float(w.value()))
            })
        }
        "String" => {
            let v = if let Some(Value::String(v)) = value {
                v
            } else {
                String::new()
            };
            let w = gtk::Entry::builder().text(v).max_length(16384).build();
            accessible_name(&w, &name);
            box_.append(&w);
            Box::new(move || Ok(Value::String(w.text().into())))
        }
        "Color" => {
            let v = if let Some(Value::Color(v)) = value {
                v
            } else {
                0xff000000
            };
            let w = color_button(v);
            accessible_name(&w, &name);
            box_.append(&w);
            Box::new(move || Ok(Value::Color(color_value(&w))))
        }
        "FontWeight" => {
            let v = if let Some(Value::FontWeight(v)) = value {
                v
            } else {
                400
            };
            let w = gtk::Entry::builder()
                .text(v.to_string())
                .input_purpose(gtk::InputPurpose::Number)
                .max_length(21)
                .hexpand(true)
                .build();
            accessible_name(&w, &name);
            box_.append(&w);
            Box::new(move || {
                let value = w
                    .text()
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| "Enter an exact nonnegative 64-bit font weight")?;
                if value < 0 {
                    return Err("Font weight must not be negative".into());
                }
                Ok(Value::FontWeight(value))
            })
        }
        "Vec2" => {
            let v = if let Some(Value::Vec2(v)) = value {
                v
            } else {
                [0.; 2]
            };
            let grid = gtk::Grid::builder()
                .column_spacing(16)
                .row_spacing(12)
                .build();
            box_.append(&grid);
            let mut fields = vec![];
            for (i, n) in v.into_iter().enumerate() {
                let caption = label(if i == 0 {
                    "X coordinate"
                } else {
                    "Y coordinate"
                });
                grid.attach(&caption, 0, i as i32, 1, 1);
                let w = spin(n, -1_000_000., 1_000_000., 6);
                caption.set_mnemonic_widget(Some(&w));
                accessible_name(&w, &format!("{name}: {}", caption.text()));
                w.set_hexpand(true);
                grid.attach(&w, 1, i as i32, 1, 1);
                fields.push(w);
            }
            Box::new(move || {
                for f in &fields {
                    f.update();
                }
                Ok(Value::Vec2([fields[0].value(), fields[1].value()]))
            })
        }
        "CssGap" => {
            let v = if let Some(Value::CssGap(v)) = value {
                v
            } else {
                [0; 4]
            };
            let grid = gtk::Grid::builder()
                .column_spacing(16)
                .row_spacing(12)
                .build();
            box_.append(&grid);
            let mut fields = vec![];
            for (i, (name, n)) in ["Top", "Right", "Bottom", "Left"]
                .into_iter()
                .zip(v)
                .enumerate()
            {
                let caption = label(name);
                grid.attach(&caption, 0, i as i32, 1, 1);
                let w = gtk::Entry::builder()
                    .text(n.to_string())
                    .input_purpose(gtk::InputPurpose::Number)
                    .max_length(21)
                    .hexpand(true)
                    .build();
                caption.set_mnemonic_widget(Some(&w));
                accessible_name(&w, &format!("{name}: {}", caption.text()));
                w.set_hexpand(true);
                grid.attach(&w, 1, i as i32, 1, 1);
                fields.push(w);
            }
            Box::new(move || {
                let mut values = [0; 4];
                for (index, field) in fields.iter().enumerate() {
                    values[index] = field
                        .text()
                        .trim()
                        .parse::<i64>()
                        .map_err(|_| "Enter an exact 64-bit whole number for each gap")?;
                }
                Ok(Value::CssGap(values))
            })
        }
        "Gradient" => {
            let (colors, angle) = if let Some(Value::Gradient { colors, angle }) = value {
                (colors, angle)
            } else {
                (vec![0xff000000], 0.)
            };
            let stops = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            stops.set_halign(gtk::Align::Start);
            let fields = Rc::new(RefCell::new(Vec::new()));
            for (i, color) in colors.into_iter().enumerate() {
                let w = color_button(color);
                accessible_name(&w, &format!("{name}: Color {}", i + 1));
                stops.append(&w);
                fields.borrow_mut().push(w);
            }
            box_.append(&label("Colors (left to right)"));
            box_.append(
                &gtk::ScrolledWindow::builder()
                    .child(&stops)
                    .hscrollbar_policy(gtk::PolicyType::Automatic)
                    .vscrollbar_policy(gtk::PolicyType::Never)
                    .propagate_natural_height(true)
                    .build(),
            );
            let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let add = gtk::Button::with_label("Add Color");
            let remove = gtk::Button::with_label("Remove Last");
            actions.append(&add);
            actions.append(&remove);
            box_.append(&actions);
            let f = fields.clone();
            let b = stops.clone();
            let gradient_name = name.clone();
            add.connect_clicked(move |_| {
                if f.borrow().len() < 32 {
                    let w = color_button(0xffffffff);
                    accessible_name(
                        &w,
                        &format!("{gradient_name}: Color {}", f.borrow().len() + 1),
                    );
                    b.append(&w);
                    f.borrow_mut().push(w);
                }
            });
            let f = fields.clone();
            remove.connect_clicked(move |_| {
                if f.borrow().len() > 1 {
                    let w = f.borrow_mut().pop().unwrap();
                    stops.remove(&w);
                }
            });
            box_.append(&label("Angle in degrees"));
            let angle = spin(angle, -36000., 36000., 2);
            accessible_name(&angle, &format!("{name}: Angle in degrees"));
            box_.append(&angle);
            Box::new(move || {
                angle.update();
                Ok(Value::Gradient {
                    colors: fields.borrow().iter().map(color_value).collect(),
                    angle: angle.value(),
                })
            })
        }
        _ => Box::new(|| Err("No editor for this type".into())),
    }
}

/// A modal family editor: header bar plus a padded vertical content box.
/// Callers fill `content` and place it inside `root`.
pub(super) fn editor_window(
    parent: &impl IsA<gtk::Window>,
    title: &str,
    width: i32,
) -> (adw::Window, gtk::Box, gtk::Box) {
    let win = adw::Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .default_width(width)
        .default_height(760)
        .build();
    win.set_size_request(350, 480);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&adw::HeaderBar::new());
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(16);
    content.set_margin_bottom(16);
    content.set_margin_start(16);
    content.set_margin_end(16);
    (win, root, content)
}

/// Closing an editor first flushes its form. If the form is invalid, ask
/// before discarding instead of losing the edit silently.
pub(super) fn confirm_discard_on_close(
    win: &adw::Window,
    flush: impl Fn() -> Result<(), String> + 'static,
) {
    win.connect_close_request(move |win| match flush() {
        Ok(()) => gtk::glib::Propagation::Proceed,
        Err(e) => {
            let dialog =
                adw::MessageDialog::new(Some(win), Some("Discard invalid form changes?"), Some(&e));
            dialog.add_response("keep", "Keep Editing");
            dialog.add_response("discard", "Discard Form Changes");
            dialog.set_default_response(Some("keep"));
            dialog.set_close_response("keep");
            dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
            let weak = win.downgrade();
            dialog.connect_response(None, move |_, response| {
                if response == "discard" {
                    if let Some(win) = weak.upgrade() {
                        win.destroy();
                    }
                }
            });
            dialog.present();
            gtk::glib::Propagation::Stop
        }
    });
}

/// `content` under a header bar: adw::Window draws no title bar or close
/// button of its own.
pub(super) fn titled(content: &impl IsA<gtk::Widget>) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&adw::HeaderBar::new());
    content.set_vexpand(true);
    root.append(content);
    root
}

/// A small flat icon button.
pub(super) fn icon(name: &str, tip: &str, enabled: bool) -> gtk::Button {
    let b = gtk::Button::builder()
        .icon_name(name)
        .tooltip_text(tip)
        .valign(gtk::Align::Center)
        .sensitive(enabled)
        .build();
    b.add_css_class("flat");
    b
}

/// Marks entry `i` of `len` in an editor's list (a check while `selected`)
/// and adds Move up, Move down, Duplicate and Remove buttons, which call
/// `change(op, i)` with the matching code from `ops` (in that order).
pub(super) fn row_buttons<F: Fn(u8, usize) + ?Sized + 'static>(
    row: &adw::ActionRow,
    selected: bool,
    (i, len): (usize, usize),
    up_tip: &str,
    ops: [u8; 4],
    change: &std::rc::Rc<F>,
) {
    let mark = gtk::Image::from_icon_name("object-select-symbolic");
    mark.set_opacity(if selected { 1. } else { 0. });
    row.add_prefix(&mark);
    if selected {
        row.add_css_class("selected-rule");
    }
    let [up, down, duplicate, remove] = ops;
    for (op, name, tip, enabled) in [
        (up, "go-up-symbolic", up_tip, i > 0),
        (down, "go-down-symbolic", "Move down", i + 1 < len),
        (duplicate, "edit-copy-symbolic", "Duplicate", true),
        (remove, "user-trash-symbolic", "Remove", true),
    ] {
        let b = icon(name, tip, enabled);
        let change = change.clone();
        b.connect_clicked(move |_| change(op, i));
        row.add_suffix(&b);
    }
}

/// An activatable "Add …" row with a plus icon.
pub(super) fn add_row(title: &str, name: &str) -> adw::ActionRow {
    let add = adw::ActionRow::builder()
        .title(title)
        .activatable(true)
        .build();
    add.set_widget_name(name);
    add.add_prefix(&gtk::Image::from_icon_name("list-add-symbolic"));
    add
}
