//! Focused monitor draft editor. Hardware and original configuration are never mutated.
use super::{controls, label, presentation, Shared};
use adw::prelude::*;
use hyprland_editor_core::{
    monitor::{self, LegacyOperation, Mode, Modeline, Output, Position, Rule},
    Setting, Value,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
fn spin(value: f64, min: f64, max: f64, digits: u32) -> gtk::SpinButton {
    let w = gtk::SpinButton::with_range(min, max, if digits == 0 { 1. } else { 0.01 });
    w.set_digits(digits);
    w.set_value(value);
    w.set_width_chars(8);
    w
}
pub(super) fn number(
    panel: &gtk::Box,
    name: &str,
    value: f64,
    min: f64,
    max: f64,
    digits: u32,
) -> gtk::SpinButton {
    panel.append(&label(name));
    let widget = spin(value, min, max, digits);
    widget.update_property(&[gtk::accessible::Property::Label(name)]);
    panel.append(&widget);
    widget
}
pub(super) fn compact(picker: &gtk::DropDown) {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().unwrap();
        item.set_child(Some(
            &gtk::Label::builder()
                .xalign(0.)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .max_width_chars(24)
                .build(),
        ));
    });
    factory.connect_bind(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().unwrap();
        if let (Some(text), Some(label)) = (
            item.item().and_downcast::<gtk::StringObject>(),
            item.child().and_downcast::<gtk::Label>(),
        ) {
            label.set_text(&text.string());
        }
    });
    picker.set_factory(Some(&factory));
}
pub(super) fn choices(panel: &gtk::Box, names: &[&str], index: u32) -> gtk::DropDown {
    let picker = gtk::DropDown::from_strings(names);
    compact(&picker);
    picker.set_selected(index);
    panel.append(&picker);
    picker
}
fn string_choice(
    panel: &gtk::Box,
    values: &[&'static str],
    text: &str,
) -> Box<dyn Fn() -> Result<Value, String>> {
    let picker = choices(
        panel,
        values,
        values.iter().position(|v| *v == text).unwrap_or(0) as u32,
    );
    let values = values.to_vec();
    Box::new(move || Ok(Value::String(values[picker.selected() as usize].into())))
}
pub(super) fn builder(
    setting: &Setting,
    value: Option<Value>,
    panel: &gtk::Box,
    window: &adw::Window,
    outputs: &[Output],
) -> Box<dyn Fn() -> Result<Value, String>> {
    let initial = value.clone().or_else(|| setting.known_default());
    let string = match &initial {
        Some(Value::String(s)) => s.as_str(),
        _ => "",
    };
    match setting.lua_key.as_str() {
        "mode" => {
            let mode = Mode::parse(string).unwrap_or(Mode::Automatic("preferred".into()));
            let index = match &mode {
                Mode::Automatic(s) => monitor::MODES.iter().position(|v| *v == s).unwrap_or(0),
                Mode::Dimensions { .. } => 4,
                Mode::Modeline(_) => 5,
            };
            let picker = choices(
                panel,
                &[
                    "Preferred",
                    "Highest Refresh",
                    "Highest Resolution",
                    "Maximum Width",
                    "Resolution and Refresh",
                    "Custom Modeline",
                ],
                index as u32,
            );
            let dimensions = gtk::Box::new(gtk::Orientation::Vertical, 8);
            let timing = gtk::Box::new(gtk::Orientation::Vertical, 8);
            panel.append(&dimensions);
            panel.append(&timing);
            let (w, h, rate) = match mode {
                Mode::Dimensions {
                    width,
                    height,
                    refresh,
                } => (f64::from(width), f64::from(height), refresh),
                _ => (1920., 1080., Some(60.)),
            };
            let width = number(&dimensions, "Width (pixels)", w, 1., f64::from(i32::MAX), 0);
            let height = number(
                &dimensions,
                "Height (pixels)",
                h,
                1.,
                f64::from(i32::MAX),
                0,
            );
            let use_rate = gtk::CheckButton::with_label("Set Refresh Rate");
            use_rate.set_active(rate.is_some());
            dimensions.append(&use_rate);
            let refresh = number(
                &dimensions,
                "Refresh Rate (Hz)",
                rate.unwrap_or(60.),
                0.001,
                10000.,
                3,
            );
            let m = if let Mode::Modeline(m) = mode {
                m
            } else {
                Modeline {
                    clock_mhz: 148.5,
                    horizontal: [1920, 2008, 2052, 2200],
                    vertical: [1080, 1084, 1089, 1125],
                    hsync: 1,
                    vsync: 1,
                }
            };
            let clock = number(
                &timing,
                "Pixel Clock (MHz)",
                m.clock_mhz,
                0.001,
                f64::from(u32::MAX) / 1000.,
                3,
            );
            let mut counters = vec![];
            for (name, value) in [
                "Horizontal Display",
                "Horizontal Sync Start",
                "Horizontal Sync End",
                "Horizontal Total",
                "Vertical Display",
                "Vertical Sync Start",
                "Vertical Sync End",
                "Vertical Total",
            ]
            .iter()
            .zip(m.horizontal.iter().chain(&m.vertical))
            {
                counters.push(number(&timing, name, f64::from(*value), 1., 65535., 0));
            }
            let hs = choices(
                &timing,
                &["HSync Unspecified", "HSync Positive", "HSync Negative"],
                if m.hsync == 1 {
                    1
                } else if m.hsync == -1 {
                    2
                } else {
                    0
                },
            );
            let vs = choices(
                &timing,
                &["VSync Unspecified", "VSync Positive", "VSync Negative"],
                if m.vsync == 1 {
                    1
                } else if m.vsync == -1 {
                    2
                } else {
                    0
                },
            );
            timing.append(&label("The audited parser does not recognize its Interlace flag. Pixel-clock rounding and hardware timing need runtime certification."));
            dimensions.set_visible(index == 4);
            timing.set_visible(index == 5);
            picker.connect_selected_notify(move |p| {
                dimensions.set_visible(p.selected() == 4);
                timing.set_visible(p.selected() == 5);
            });
            Box::new(move || {
                for field in [&width, &height, &refresh, &clock] {
                    field.update();
                }
                for field in &counters {
                    field.update();
                }
                let mode = match picker.selected() {
                    0..=3 => Mode::Automatic(monitor::MODES[picker.selected() as usize].into()),
                    4 => Mode::Dimensions {
                        width: width.value() as u32,
                        height: height.value() as u32,
                        refresh: use_rate.is_active().then(|| refresh.value()),
                    },
                    _ => {
                        let values: Vec<u16> = counters.iter().map(|w| w.value() as u16).collect();
                        let sign = |i| match i {
                            1 => 1,
                            2 => -1,
                            _ => 0,
                        };
                        Mode::Modeline(Modeline {
                            clock_mhz: clock.value(),
                            horizontal: values[..4].try_into().unwrap(),
                            vertical: values[4..].try_into().unwrap(),
                            hsync: sign(hs.selected()),
                            vsync: sign(vs.selected()),
                        })
                    }
                };
                mode.encode().map(Value::String)
            })
        }
        "position" => {
            let position = Position::parse(string).unwrap_or(Position::Auto("auto".into()));
            let index = match &position {
                Position::Auto(s) => monitor::POSITIONS.iter().position(|v| *v == s).unwrap_or(0),
                _ => 9,
            };
            let picker = choices(
                panel,
                &[
                    "Automatic",
                    "Right",
                    "Left",
                    "Above",
                    "Below",
                    "Centered Right",
                    "Centered Left",
                    "Centered Above",
                    "Centered Below",
                    "Coordinates",
                ],
                index as u32,
            );
            let coords = gtk::Box::new(gtk::Orientation::Vertical, 8);
            let (x, y) = match position {
                Position::Point(x, y) => (x, y),
                _ => (0, 0),
            };
            let x = number(
                &coords,
                "X (logical pixels)",
                f64::from(x),
                f64::from(i32::MIN),
                f64::from(i32::MAX),
                0,
            );
            let y = number(
                &coords,
                "Y (logical pixels)",
                f64::from(y),
                f64::from(i32::MIN),
                f64::from(i32::MAX),
                0,
            );
            coords.set_visible(index == 9);
            panel.append(&coords);
            picker.connect_selected_notify(move |p| coords.set_visible(p.selected() == 9));
            Box::new(move || {
                x.update();
                y.update();
                Ok(Value::String(if picker.selected() == 9 {
                    Position::Point(x.value() as i32, y.value() as i32).encode()
                } else {
                    monitor::POSITIONS[picker.selected() as usize].into()
                }))
            })
        }
        "scale" => {
            let automatic = gtk::CheckButton::with_label("Automatic Scale");
            automatic.set_active(string == "auto" || string.is_empty());
            panel.append(&automatic);
            let scale = number(
                panel,
                "Scale",
                string.parse().unwrap_or(1.),
                0.25,
                10000.,
                3,
            );
            Box::new(move || {
                scale.update();
                Ok(Value::String(if automatic.is_active() {
                    "auto".into()
                } else {
                    scale.value().to_string()
                }))
            })
        }
        "mirror" => {
            let mut targets = vec![String::new()];
            for output in outputs {
                let name = output.text();
                if !name.is_empty() && !targets.contains(&name) {
                    targets.push(name);
                }
            }
            if !targets.iter().any(|s| s == string) {
                targets.push(string.into());
            }
            let mut labels = vec!["No Mirroring".to_string()];
            labels.extend(
                targets[1..]
                    .iter()
                    .map(|s| hyprland_editor_core::source::display_path_bytes(s.as_bytes())),
            );
            labels.push("Another Output".into());
            let refs: Vec<_> = labels.iter().map(String::as_str).collect();
            let index = targets.iter().position(|s| s == string).unwrap_or(0) as u32;
            let picker = choices(panel, &refs, index);
            let entry = gtk::Entry::new();
            entry.set_placeholder_text(Some("Connector name or desc:description"));
            entry.set_sensitive(false);
            panel.append(&entry);
            let last = targets.len() as u32;
            let weak = entry.downgrade();
            picker.connect_selected_notify(move |p| {
                if let Some(entry) = weak.upgrade() {
                    entry.set_sensitive(p.selected() == last);
                }
            });
            Box::new(move || {
                Ok(Value::String(if picker.selected() == last {
                    entry.text().into()
                } else {
                    targets[picker.selected() as usize].clone()
                }))
            })
        }
        "bitdepth" => {
            let value = if let Some(Value::Int(n)) = initial {
                n
            } else {
                8
            };
            let picker = choices(
                panel,
                &[
                    "8 bit",
                    "10 bit",
                    "Other Integer (interpreted as 8 bit upstream)",
                ],
                match value {
                    8 => 0,
                    10 => 1,
                    _ => 2,
                },
            );
            let custom = number(
                panel,
                "Custom Bit Depth",
                value as f64,
                f64::from(i32::MIN),
                f64::from(i32::MAX),
                0,
            );
            custom.set_sensitive(picker.selected() == 2);
            let weak = custom.downgrade();
            picker.connect_selected_notify(move |p| {
                if let Some(custom) = weak.upgrade() {
                    custom.set_sensitive(p.selected() == 2);
                }
            });
            Box::new(move || {
                custom.update();
                Ok(Value::Int(match picker.selected() {
                    0 => 8,
                    1 => 10,
                    _ => custom.value() as i64,
                }))
            })
        }
        "cm" => string_choice(panel, monitor::COLORS, string),
        "sdr_eotf" => string_choice(panel, monitor::TRANSFER, string),
        "transform" => {
            let index = if let Some(Value::Int(n)) = initial {
                n as u32
            } else {
                0
            };
            let picker = choices(
                panel,
                &[
                    "Normal",
                    "90°",
                    "180°",
                    "270°",
                    "Flipped",
                    "Flipped 90°",
                    "Flipped 180°",
                    "Flipped 270°",
                ],
                index,
            );
            picker.set_widget_name("monitor-transform");
            Box::new(move || Ok(Value::Int(i64::from(picker.selected()))))
        }
        "vrr" => {
            let index = if let Some(Value::Int(n)) = initial {
                (n + 1) as u32
            } else {
                0
            };
            let picker = choices(
                panel,
                &[
                    "Inherit",
                    "Disabled",
                    "Enabled",
                    "Fullscreen Only",
                    "Fullscreen and Video",
                ],
                index,
            );
            Box::new(move || Ok(Value::Int(i64::from(picker.selected()) - 1)))
        }
        "supports_hdr" | "supports_wide_color" => {
            let index = if let Some(Value::Int(n)) = initial {
                (n + 1) as u32
            } else {
                1
            };
            let picker = choices(
                panel,
                &["Force Off", "Automatic Detection", "Force On"],
                index,
            );
            Box::new(move || Ok(Value::Int(i64::from(picker.selected()) - 1)))
        }
        "reserved" | "reserved_area" => {
            let values = if let Some(Value::CssGap(v)) = initial {
                v
            } else {
                [0; 4]
            };
            let fields: Vec<_> = ["Top", "Right", "Bottom", "Left"]
                .iter()
                .zip(values)
                .map(|(name, v)| {
                    number(
                        panel,
                        name,
                        v as f64,
                        f64::from(i32::MIN),
                        f64::from(i32::MAX),
                        0,
                    )
                })
                .collect();
            Box::new(move || {
                for field in &fields {
                    field.update();
                }
                Ok(Value::CssGap(
                    fields
                        .iter()
                        .map(|w| w.value() as i64)
                        .collect::<Vec<_>>()
                        .try_into()
                        .unwrap(),
                ))
            })
        }
        "icc" => {
            let entry = gtk::Entry::new();
            entry.set_text(string);
            panel.append(&entry);
            let choose = gtk::Button::with_label("Choose ICC Profile…");
            panel.append(&choose);
            let win = window.downgrade();
            let output = entry.downgrade();
            choose.connect_clicked(move |_| {
                let Some(win) = win.upgrade() else {
                    return;
                };
                let output = output.clone();
                gtk::FileDialog::builder()
                    .title("Select an ICC profile path")
                    .build()
                    .open(Some(&win), None::<&gtk::gio::Cancellable>, move |result| {
                        if let (Ok(file), Some(output)) = (result, output.upgrade()) {
                            if let Some(path) = file.path() {
                                if let Some(path) = path.to_str() {
                                    output.set_text(path);
                                }
                            }
                        }
                    });
            });
            panel.append(&label("The selected profile is a path reference. Profile contents and hardware color accuracy remain unverified."));
            Box::new(move || Ok(Value::String(entry.text().into())))
        }
        _ => controls::form(setting, value, panel),
    }
}
fn current(state: &Shared) -> Vec<Rule> {
    let s = state.borrow();
    s.monitors
        .get(&s.draft.version)
        .cloned()
        .unwrap_or_default()
}
type Flush = Rc<dyn Fn() -> Result<(), String>>;
type ValueGetter = Box<dyn Fn() -> Result<Value, String>>;
/// A draggable box on the map: rule id, x, y, width, height and map scale.
type Placed = (String, f64, f64, f64, f64, f64);
/// Commit the page; the first key is applied even while switched off, the second is removed.
type EditFn = dyn Fn(Option<&str>, Option<&str>) -> Result<(), String>;
type ActFn = dyn Fn(Option<&str>, Option<&str>);
/// One setting row's form, built when the row is first opened or switched on.
struct FieldForm {
    key: String,
    /// Weak: the row's own handlers hold the forms.
    row: gtk::glib::WeakRef<adw::ExpanderRow>,
    get: RefCell<Option<ValueGetter>>,
}
impl FieldForm {
    fn on(&self) -> bool {
        self.row.upgrade().is_some_and(|r| r.enables_expansion())
    }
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
fn action_button(text: &str, name: &str) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.set_widget_name(name);
    b.set_halign(gtk::Align::End);
    b.add_css_class("suggested-action");
    b
}
fn short(text: String) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(40).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}
fn title(rule: &Rule) -> String {
    match &rule.output {
        Output::Fallback => "Any Other Monitor".into(),
        output => {
            let name = hyprland_editor_core::source::display_path_bytes(output.text().as_bytes());
            if name.is_empty() {
                "Unnamed Monitor".into()
            } else {
                name
            }
        }
    }
}
fn summary(rule: &Rule) -> String {
    let mut parts = Vec::new();
    if let Some(op) = rule.legacy_operation {
        parts.push(op.label().to_owned());
    }
    for key in ["mode", "position", "scale"] {
        if let Some(v) = rule.fields.get(key) {
            parts.push(short(presentation::value_text(v)));
        }
    }
    if matches!(rule.fields.get("disabled"), Some(Value::Bool(true))) {
        parts.push("Disabled".into());
    }
    if parts.is_empty() {
        parts.push(match rule.fields.len() {
            0 => "Changes nothing yet".into(),
            1 => "1 setting".into(),
            n => format!("{n} settings"),
        });
    }
    parts.join(" · ")
}
/// Everything a monitor page needs from the window.
struct Page<'a> {
    window: &'a adw::Window,
    state: &'a Shared,
    status: &'a gtk::Label,
    feedback: &'a gtk::Label,
    provider: super::detected_outputs::Provider,
    /// Setting rows open before a rebuild, opened again after it.
    open: Rc<RefCell<std::collections::BTreeSet<String>>>,
    rebuild: Rc<dyn Fn()>,
    list_changed: Rc<dyn Fn()>,
}
/// The page for one monitor rule: which output it matches, its operation
/// (imported .conf rules) and one switchable row per setting.
fn details(host: &gtk::Box, rule: &Rule, page: Page<'_>) -> Flush {
    let version = page.state.borrow().draft.version.clone();
    let id = rule.id.clone();
    let rules = current(page.state);
    let group = adw::PreferencesGroup::builder()
        .title(gtk::glib::markup_escape_text(&title(rule)))
        .build();
    group.set_widget_name("monitor-details");
    host.append(&group);
    let target_row = adw::ExpanderRow::builder()
        .title("Which Monitor")
        .subtitle(match &rule.output {
            Output::Fallback => "Monitors no other rule names".to_owned(),
            Output::Connector(_) => "By connector name".to_owned(),
            Output::Description(_) => "By description".to_owned(),
        })
        .build();
    target_row.set_widget_name("monitor-target-section");
    let target = inset();
    let target_type = choices(
        &target,
        &[
            "Fallback (unspecified outputs)",
            "Connector Name",
            "Description",
        ],
        match &rule.output {
            Output::Fallback => 0,
            Output::Connector(_) => 1,
            Output::Description(_) => 2,
        },
    );
    target_type.set_widget_name("monitor-target-kind");
    let target_name = gtk::Entry::new();
    target_name.set_widget_name("monitor-target");
    if rule.output != Output::Fallback {
        target_name.set_text(&rule.output.text());
    }
    target_name.set_sensitive(target_type.selected() != 0);
    target.append(&target_name);
    {
        let entry = target_name.downgrade();
        target_type.connect_selected_notify(move |picker| {
            if let Some(entry) = entry.upgrade() {
                entry.set_sensitive(picker.selected() != 0);
            }
        });
    }
    let target_save = action_button("Update Output Match", "monitor-target-apply");
    target.append(&target_save);
    target_row.add_row(&target);
    group.add(&target_row);
    let operation = rule.legacy_operation.map(|op| {
        let row = adw::ExpanderRow::builder()
            .title("Operation")
            .subtitle(op.label())
            .build();
        row.set_widget_name("monitor-operation-section");
        let body = inset();
        let pick = choices(
            &body,
            &LegacyOperation::ALL.map(LegacyOperation::label),
            LegacyOperation::ALL
                .iter()
                .position(|v| *v == op)
                .unwrap_or(0) as u32,
        );
        pick.set_widget_name("monitor-legacy-operation");
        let help = label("Changing the operation keeps compatible settings; Undo restores the rest. Transform and reserved-space lines change an existing rule; a monitor line replaces its configuration. Monitor blocks come after classic lines, and repeated blocks combine.");
        help.add_css_class("dim-label");
        body.append(&help);
        let save = action_button("Change Monitor Operation", "monitor-legacy-operation-save");
        body.append(&save);
        row.add_row(&body);
        group.add(&row);
        (pick, save)
    });

    // Settings the operation accepts, one switchable row each.
    let fields_group = adw::PreferencesGroup::builder()
        .title("Settings")
        .description("Switch a setting on to write it for this monitor. Unset settings keep what Hyprland already uses.")
        .build();
    fields_group.set_widget_name("monitor-fields");
    host.append(&fields_group);
    let catalogue = monitor::catalogue(&version);
    let forms: Rc<RefCell<Vec<Rc<FieldForm>>>> = Rc::default();
    for setting in catalogue.iter().filter(|s| {
        rule.legacy_operation
            .is_none_or(|op| op.accepts(&s.lua_key))
    }) {
        let key = setting.lua_key.clone();
        let set = rule.fields.get(&key);
        let row = adw::ExpanderRow::builder()
            .title(presentation::setting_name(&setting.id))
            .subtitle(gtk::glib::markup_escape_text(&match set {
                Some(v) => short(presentation::value_text(v)),
                None => "Not set".to_owned(),
            }))
            .show_enable_switch(true)
            .enable_expansion(set.is_some())
            .build();
        row.set_widget_name(&format!("monitor-field-{key}"));
        fields_group.add(&row);
        forms.borrow_mut().push(Rc::new(FieldForm {
            key,
            row: row.downgrade(),
            get: RefCell::new(None),
        }));
    }

    // Read the match form and every built, switched-on setting into the draft.
    let edit: Rc<EditFn> = {
        let (state, status, forms, id, version) = (
            page.state.clone(),
            page.status.clone(),
            forms.clone(),
            id.clone(),
            version.clone(),
        );
        let (kind, name) = (target_type.downgrade(), target_name.downgrade());
        Rc::new(move |own, remove| {
            if state.borrow().draft.version != version {
                return Err("The selected version changed. Reopen the monitor editor.".into());
            }
            let mut rules = current(&state);
            let rule = rules
                .iter_mut()
                .find(|r| r.id == id)
                .ok_or("Monitor rule was removed")?;
            if let (Some(kind), Some(name)) = (kind.upgrade(), name.upgrade()) {
                rule.output = match kind.selected() {
                    1 => Output::Connector(name.text().into()),
                    2 => Output::Description(name.text().into()),
                    _ => Output::Fallback,
                };
            }
            for form in forms.borrow().iter() {
                if own != Some(form.key.as_str()) && !form.on() {
                    continue;
                }
                if let Some(value) = form.get.borrow().as_ref().map(|g| g()) {
                    rule.fields.insert(form.key.clone(), value?);
                }
            }
            if let Some(key) = remove {
                rule.fields.remove(key);
            }
            state.borrow_mut().replace_monitors(rules)?;
            super::summary(&state, &status);
            Ok(())
        })
    };
    let act: Rc<ActFn> = {
        let (edit, feedback, rebuild, open, forms) = (
            edit.clone(),
            page.feedback.clone(),
            page.rebuild.clone(),
            page.open.clone(),
            forms.clone(),
        );
        Rc::new(move |own, remove| match edit(own, remove) {
            Ok(()) => {
                feedback.set_text("");
                *open.borrow_mut() = forms
                    .borrow()
                    .iter()
                    .filter(|f| f.row.upgrade().is_some_and(|r| r.is_expanded()))
                    .map(|f| f.key.clone())
                    .collect();
                rebuild();
            }
            Err(e) => feedback.set_text(&e),
        })
    };
    // The match changes without rebuilding the page, so a detected output
    // and its modes stay listed for "Use Mode".
    {
        let (edit, feedback, list_changed) = (
            edit.clone(),
            page.feedback.clone(),
            page.list_changed.clone(),
        );
        target_save.connect_clicked(move |_| match edit(None, None) {
            Ok(()) => {
                feedback.set_text("");
                list_changed();
            }
            Err(e) => feedback.set_text(&e),
        });
    }
    if let Some((pick, save)) = &operation {
        let (edit, state, status, feedback, rebuild, id) = (
            edit.clone(),
            page.state.clone(),
            page.status.clone(),
            page.feedback.clone(),
            page.rebuild.clone(),
            id.clone(),
        );
        let pick = pick.downgrade();
        save.connect_clicked(move |_| {
            let Some(op) = pick
                .upgrade()
                .and_then(|p| LegacyOperation::ALL.get(p.selected() as usize).copied())
            else {
                return;
            };
            let result = edit(None, None).and_then(|()| {
                let mut rules = current(&state);
                let rule = rules
                    .iter_mut()
                    .find(|r| r.id == id)
                    .ok_or("Monitor rule was removed")?;
                rule.legacy_operation = Some(op);
                rule.fields.retain(|key, _| op.accepts(key));
                match op {
                    LegacyOperation::Disable => {
                        rule.fields.insert("disabled".into(), Value::Bool(true));
                    }
                    LegacyOperation::Transform => {
                        rule.fields
                            .entry("transform".into())
                            .or_insert(Value::Int(0));
                    }
                    LegacyOperation::Reserved => {
                        if !rule.fields.contains_key("reserved_area") {
                            rule.fields
                                .entry("reserved".into())
                                .or_insert(Value::CssGap([0; 4]));
                        }
                    }
                    LegacyOperation::Replace | LegacyOperation::Block => {}
                }
                state.borrow_mut().replace_monitors(rules)?;
                super::summary(&state, &status);
                Ok(())
            });
            match result {
                Ok(()) => {
                    feedback.set_text("Monitor operation updated. Incompatible settings were removed; Undo restores them.");
                    rebuild();
                }
                Err(e) => feedback.set_text(&e),
            }
        });
    }
    let build: Rc<dyn Fn(&FieldForm)> = {
        let (window, state, act, id) = (
            page.window.downgrade(),
            page.state.clone(),
            act.clone(),
            id.clone(),
        );
        let outputs: Vec<Output> = rules.iter().map(|r| r.output.clone()).collect();
        Rc::new(move |form: &FieldForm| {
            if form.get.borrow().is_some() {
                return;
            }
            let (Some(window), Some(row), Some(setting)) = (
                window.upgrade(),
                form.row.upgrade(),
                catalogue.iter().find(|s| s.lua_key == form.key),
            ) else {
                return;
            };
            let value = current(&state)
                .into_iter()
                .find(|r| r.id == id)
                .and_then(|r| r.fields.get(&form.key).cloned());
            let body = inset();
            let get = builder(setting, value, &body, &window, &outputs);
            let help = label(&format!(
                "{} · default {}",
                setting.lua_key, setting.default_expression
            ));
            help.add_css_class("dim-label");
            body.append(&help);
            let apply = action_button("Apply", &format!("monitor-field-apply-{}", form.key));
            {
                let (act, key) = (act.clone(), form.key.clone());
                apply.connect_clicked(move |_| act(Some(&key), None));
            }
            body.append(&apply);
            row.add_row(&body);
            *form.get.borrow_mut() = Some(get);
        })
    };
    for form in forms.borrow().iter() {
        let Some(row) = form.row.upgrade() else {
            continue;
        };
        if page.open.borrow().contains(&form.key) && row.enables_expansion() {
            build(form);
            row.set_expanded(true);
        }
        {
            let (build, weak) = (build.clone(), Rc::downgrade(form));
            row.connect_expanded_notify(move |row| {
                if row.is_expanded() {
                    if let Some(form) = weak.upgrade() {
                        build(&form);
                    }
                }
            });
        }
        {
            let (build, act, weak) = (build.clone(), act.clone(), Rc::downgrade(form));
            row.connect_enable_expansion_notify(move |row| {
                let Some(form) = weak.upgrade() else { return };
                if row.enables_expansion() {
                    build(&form);
                    row.set_expanded(true);
                    act(Some(&form.key), None);
                } else {
                    act(None, Some(&form.key));
                }
            });
        }
    }
    // A reported mode goes into this rule once its match names that output.
    {
        let (state, status, id, version, rebuild) = (
            page.state.clone(),
            page.status.clone(),
            id.clone(),
            version.clone(),
            page.rebuild.clone(),
        );
        super::detected_outputs::append(
            &target,
            page.window,
            page.state,
            (&target_type, &target_name),
            page.provider.clone(),
            move |connector, mode| {
                if state.borrow().draft.version != version {
                    return Err("The selected version changed. Reopen the monitor editor before editing this draft.".into());
                }
                let mut rules = current(&state);
                let rule = rules
                    .iter_mut()
                    .find(|r| r.id == id)
                    .ok_or("Add a monitor rule, then choose its output match first.")?;
                if rule.output != Output::Connector(connector.into()) {
                    return Err(format!(
                        "Update this rule's output match to {connector} before using its reported mode."
                    ));
                }
                rule.fields
                    .insert("mode".into(), Value::String(mode.into()));
                state.borrow_mut().replace_monitors(rules)?;
                super::summary(&state, &status);
                rebuild();
                Ok(())
            },
        );
    }
    // Keep the detected-outputs section under the match fields, above Update.
    target.reorder_child_after(&target_save, target.last_child().as_ref());
    let list_changed = page.list_changed.clone();
    Rc::new(move || {
        edit(None, None)?;
        list_changed();
        Ok(())
    })
}
pub(super) fn connect(
    button: &gtk::Button,
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
) {
    let win = window.downgrade();
    let state = state.clone();
    let status = status.clone();
    button.connect_clicked(move |_| {
        if let Some(win) = win.upgrade() {
            show(&win, &state, &status);
        }
    });
}
pub(super) fn show(
    window: &impl IsA<gtk::Window>,
    state: &Shared,
    status: &gtk::Label,
) -> adw::Window {
    show_with_outputs(
        window,
        state,
        status,
        std::sync::Arc::new(hyprland_editor_discovery::current_session_monitors),
    )
}
fn show_with_outputs(
    window: &impl IsA<gtk::Window>,
    state: &Shared,
    status: &gtk::Label,
    provider: super::detected_outputs::Provider,
) -> adw::Window {
    let (dialog, root, content) = super::controls::editor_window(window, "Monitors", 820);
    let intro = label("Where each monitor sits, its resolution and scale. Drag a monitor on the map to move it; pick one below to edit it. Your displays are not changed.");
    intro.add_css_class("dim-label");
    content.append(&intro);
    let canvas = gtk::DrawingArea::builder()
        .content_height(180)
        .hexpand(true)
        .build();
    canvas.set_widget_name("monitor-map");
    content.append(&canvas);
    let list = adw::PreferencesGroup::builder().title("Monitors").build();
    list.set_widget_name("monitor-list");
    let undo = icon("edit-undo-symbolic", "Undo the last change", true);
    undo.set_widget_name("monitor-undo");
    list.set_header_suffix(Some(&undo));
    content.append(&list);
    let host = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.append(&host);
    let feedback = label("");
    feedback.set_widget_name("monitor-feedback");
    content.append(&feedback);
    let legacy = state
        .borrow()
        .legacy_sources
        .contains_key(&state.borrow().draft.version);
    let actions = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(1)
        .max_children_per_line(2)
        .column_spacing(6)
        .row_spacing(6)
        .build();
    let review = gtk::Button::with_label(if legacy {
        "Review Monitor Config"
    } else {
        "Review Monitor Lua"
    });
    let save = gtk::Button::with_label("Save Draft");
    save.set_visible(window.as_ref().is::<adw::ApplicationWindow>());
    actions.insert(&review, -1);
    actions.insert(&save, -1);
    content.append(&actions);
    root.append(
        &gtk::ScrolledWindow::builder()
            .child(
                &adw::Clamp::builder()
                    .maximum_size(860)
                    .child(&content)
                    .build(),
            )
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build(),
    );
    dialog.set_content(Some(&root));

    let selected = Rc::new(Cell::new(0usize));
    let open: Rc<RefCell<std::collections::BTreeSet<String>>> = Rc::default();
    let commit = Rc::new(RefCell::new(None::<Flush>));
    let flush: Flush = Rc::new({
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
        let (win, open, provider, canvas) = (
            dialog.downgrade(),
            open.clone(),
            provider.clone(),
            canvas.downgrade(),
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
            let rules = current(&state);
            if selected.get() >= rules.len() {
                selected.set(rules.len().saturating_sub(1));
            }
            let len = rules.len();
            if let Some(canvas) = canvas.upgrade() {
                let op = rules.get(selected.get()).and_then(|r| r.legacy_operation);
                canvas.set_visible(op.is_none_or(|op| {
                    op == LegacyOperation::Replace
                        || (op == LegacyOperation::Block
                            && rules
                                .get(selected.get())
                                .is_some_and(|rule| rule.logical_size().is_some()))
                }));
                canvas.queue_draw();
            }
            let change = {
                let (state, status, feedback, selected, again, flush, open) = (
                    state.clone(),
                    status.clone(),
                    feedback.clone(),
                    selected.clone(),
                    again.clone(),
                    flush.clone(),
                    open.clone(),
                );
                Rc::new(move |op: u8, index: usize| {
                    if op != 2 {
                        if let Err(e) = flush() {
                            feedback.set_text(&e);
                            return;
                        }
                    }
                    let mut rules = current(&state);
                    let fresh = || {
                        (0..)
                            .map(|n| format!("monitor-{n}"))
                            .find(|id| !rules.iter().any(|r| r.id == *id))
                            .unwrap()
                    };
                    let target = match op {
                        0 | 1 if rules.len() >= monitor::MAX_RULES => {
                            feedback.set_text("The monitor draft already has 64 rules.");
                            return;
                        }
                        0 => {
                            let mut rule = Rule::new(&fresh());
                            if legacy {
                                rule.legacy_operation = Some(LegacyOperation::Replace);
                            }
                            rules.push(rule);
                            rules.len() - 1
                        }
                        1 if index < rules.len() => {
                            let mut rule = rules[index].clone();
                            rule.id = fresh();
                            rules.insert(index + 1, rule);
                            index + 1
                        }
                        2 if index < rules.len() => {
                            rules.remove(index);
                            index.min(rules.len().saturating_sub(1))
                        }
                        3 if index > 0 && index < rules.len() => {
                            rules.swap(index, index - 1);
                            index - 1
                        }
                        4 if index + 1 < rules.len() => {
                            rules.swap(index, index + 1);
                            index + 1
                        }
                        _ => return,
                    };
                    let result = state.borrow_mut().replace_monitors(rules);
                    match result {
                        Ok(()) => {
                            feedback.set_text("");
                            super::summary(&state, &status);
                            selected.set(target);
                            open.borrow_mut().clear();
                            let again = again.clone();
                            gtk::glib::idle_add_local_once(move || again(true));
                        }
                        Err(e) => feedback.set_text(&e),
                    }
                })
            };
            for (i, rule) in rules.iter().enumerate() {
                let row = adw::ActionRow::builder()
                    .title(gtk::glib::markup_escape_text(&title(rule)))
                    .subtitle(gtk::glib::markup_escape_text(&summary(rule)))
                    .activatable(true)
                    .build();
                row.set_widget_name(&format!("monitor-row-{i}"));
                let mark = gtk::Image::from_icon_name("object-select-symbolic");
                mark.set_opacity(if i == selected.get() { 1. } else { 0. });
                row.add_prefix(&mark);
                if i == selected.get() {
                    row.add_css_class("selected-rule");
                }
                for (op, name, tip, enabled) in [
                    (3u8, "go-up-symbolic", "Move up", i > 0),
                    (4, "go-down-symbolic", "Move down", i + 1 < len),
                    (1, "edit-copy-symbolic", "Duplicate", true),
                    (2, "user-trash-symbolic", "Remove", true),
                ] {
                    let b = icon(name, tip, enabled);
                    let change = change.clone();
                    b.connect_clicked(move |_| change(op, i));
                    row.add_suffix(&b);
                }
                {
                    let (selected, feedback, again, flush, open) = (
                        selected.clone(),
                        feedback.clone(),
                        again.clone(),
                        flush.clone(),
                        open.clone(),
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
                        open.borrow_mut().clear();
                        let again = again.clone();
                        gtk::glib::idle_add_local_once(move || again(true));
                    });
                }
                list.add(&row);
                rows.borrow_mut().push(row.upcast());
            }
            let add = adw::ActionRow::builder()
                .title("Add Monitor")
                .activatable(true)
                .build();
            add.set_widget_name("monitor-add");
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
            let Some(window) = win.upgrade() else { return };
            let rebuild: Rc<dyn Fn()> = {
                let again = again.clone();
                Rc::new(move || {
                    let again = again.clone();
                    gtk::glib::idle_add_local_once(move || again(true));
                })
            };
            let list_changed: Rc<dyn Fn()> = {
                let again = again.clone();
                Rc::new(move || again(false))
            };
            *commit.borrow_mut() = rules.get(selected.get()).map(|rule| {
                details(
                    &host,
                    rule,
                    Page {
                        window: &window,
                        state: &state,
                        status: &status,
                        feedback: &feedback,
                        provider: provider.clone(),
                        open: open.clone(),
                        rebuild,
                        list_changed,
                    },
                )
            });
            if rules.is_empty() {
                let empty = label("No monitor rules yet. Add one to set a monitor's resolution, position or scale.");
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
        dialog.connect_destroy(move |_| {
            cell.borrow_mut().take();
            commit.borrow_mut().take();
        });
    }
    {
        let (flush, feedback) = (flush.clone(), feedback.clone());
        let parent = window.as_ref().downgrade();
        save.connect_clicked(move |_| {
            if let Err(e) = flush() {
                feedback.set_text(&e);
                return;
            }
            if let Some(parent) = parent.upgrade() {
                if let Some(action) = parent
                    .downcast_ref::<adw::ApplicationWindow>()
                    .and_then(|w| w.lookup_action("save-draft"))
                {
                    action.activate(None);
                }
            }
        });
    }
    {
        let (state, flush, feedback) = (state.clone(), flush.clone(), feedback.clone());
        let win = dialog.downgrade();
        review.connect_clicked(move |_| {
            if let Err(e) = flush() {
                feedback.set_text(&e);
                return;
            }
            let s = state.borrow();
            let rules = s
                .monitors
                .get(&s.draft.version)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let text = match if legacy {
                hyprland_editor_core::legacy_monitor::export(rules)
            } else {
                monitor::export_lua(rules, &s.draft.version)
            } {
                Ok(text) => text,
                Err(error) => {
                    if let Some(win) = win.upgrade() {
                        let d = adw::MessageDialog::new(
                            Some(&win),
                            Some("Invalid monitor draft"),
                            Some(&error),
                        );
                        d.add_response("close", "Close");
                        d.present();
                    }
                    return;
                }
            };
            let Some(win) = win.upgrade() else { return };
            let review = adw::Window::builder()
                .title(if legacy {
                    "Review Monitor Config"
                } else {
                    "Review Monitor Lua"
                })
                .transient_for(&win)
                .modal(true)
                .default_width(680)
                .default_height(500)
                .build();
            let box_ = gtk::Box::new(gtk::Orientation::Vertical, 12);
            box_.append(&label("These are ordered draft monitor declarations. Copying does not apply them. They must not replace a full configuration."));
            let view = gtk::TextView::builder()
                .editable(false)
                .monospace(true)
                .wrap_mode(gtk::WrapMode::WordChar)
                .build();
            view.buffer().set_text(&text);
            box_.append(
                &gtk::ScrolledWindow::builder()
                    .child(&view)
                    .vexpand(true)
                    .build(),
            );
            let copy = gtk::Button::with_label(if legacy {
                "Copy Reviewed Monitor Config"
            } else {
                "Copy Reviewed Monitor Lua"
            });
            box_.append(&copy);
            let target = review.downgrade();
            copy.connect_clicked(move |_| {
                if let Some(win) = target.upgrade() {
                    win.clipboard().set_text(&text);
                }
            });
            review.set_content(Some(&box_));
            review.present();
        });
    }
    let geometry = Rc::new(RefCell::new(Vec::<Placed>::new()));
    {
        let (state, geometry) = (state.clone(), geometry.clone());
        canvas.set_draw_func(move |_, context, width, height| {
            draw_map(&current(&state), &geometry, context, width, height);
        });
    }
    let drag = gtk::GestureDrag::new();
    let dragging = Rc::new(RefCell::new(None::<(String, f64, i32, i32)>));
    {
        let (g, state, d) = (geometry.clone(), state.clone(), dragging.clone());
        drag.connect_drag_begin(move |_, x, y| {
            *d.borrow_mut() = g
                .borrow()
                .iter()
                .rev()
                .find(|(_, px, py, w, h, _)| x >= *px && x <= px + w && y >= *py && y <= py + h)
                .map(|(id, _, _, _, _, scale)| {
                    let coords = current(&state)
                        .iter()
                        .find(|r| r.id == *id)
                        .and_then(Rule::coordinates)
                        .unwrap_or((0, 0));
                    (id.clone(), *scale, coords.0, coords.1)
                });
        });
    }
    {
        let (state, status, feedback, cell, flush) = (
            state.clone(),
            status.clone(),
            feedback.clone(),
            fill_cell.clone(),
            flush.clone(),
        );
        drag.connect_drag_end(move |_, dx, dy| {
            let Some((id, scale, x, y)) = dragging.borrow_mut().take() else {
                return;
            };
            if let Err(e) = flush() {
                feedback.set_text(&e);
                return;
            }
            let mut rules = current(&state);
            let Some(rule) = rules.iter_mut().find(|r| r.id == id) else {
                return;
            };
            let x = (f64::from(x) + dx / scale).round();
            let y = (f64::from(y) + dy / scale).round();
            if x < f64::from(i32::MIN)
                || x > f64::from(i32::MAX)
                || y < f64::from(i32::MIN)
                || y > f64::from(i32::MAX)
            {
                feedback.set_text("Dragged coordinates exceed the supported range.");
                return;
            }
            rule.fields.insert(
                "position".into(),
                Value::String(Position::Point(x as i32, y as i32).encode()),
            );
            let result = state.borrow_mut().replace_monitors(rules);
            match result {
                Ok(()) => {
                    super::summary(&state, &status);
                    if let Some(fill) = cell.borrow().clone() {
                        fill(true);
                    }
                }
                Err(e) => feedback.set_text(&e),
            }
        });
    }
    canvas.add_controller(drag);
    super::controls::confirm_discard_on_close(&dialog, {
        let flush = flush.clone();
        move || flush()
    });
    fill(true);
    drop(fill);
    dialog.present();
    dialog
}
/// Draw every rule's box on the layout map; remember the draggable ones.
fn draw_map(
    rules: &[Rule],
    geometry: &RefCell<Vec<Placed>>,
    context: &gtk::cairo::Context,
    width: i32,
    height: i32,
) {
    geometry.borrow_mut().clear();
    if rules.is_empty() {
        context.set_source_rgb(0.6, 0.6, 0.6);
        context.move_to(16., 30.);
        let _ = context.show_text("Add a monitor rule to see its layout.");
        return;
    }
    let mut boxes = vec![];
    let mut auto_x = 0.;
    for rule in rules {
        let (w, h) = rule.logical_size().unwrap_or((800., 600.));
        let (x, y) = rule
            .coordinates()
            .map(|(x, y)| (f64::from(x), f64::from(y)))
            .unwrap_or_else(|| {
                let x = auto_x;
                auto_x += w + 100.;
                (x, 0.)
            });
        boxes.push((rule, x, y, w, h));
    }
    let min_x = boxes
        .iter()
        .map(|(_, x, _, _, _)| *x)
        .fold(f64::INFINITY, f64::min);
    let min_y = boxes
        .iter()
        .map(|(_, _, y, _, _)| *y)
        .fold(f64::INFINITY, f64::min);
    let max_x = boxes
        .iter()
        .map(|(_, x, _, w, _)| x + w)
        .fold(f64::NEG_INFINITY, f64::max);
    let max_y = boxes
        .iter()
        .map(|(_, _, y, _, h)| y + h)
        .fold(f64::NEG_INFINITY, f64::max);
    let scale = ((f64::from(width) - 32.) / (max_x - min_x).max(1.))
        .min((f64::from(height) - 32.) / (max_y - min_y).max(1.))
        .max(0.00000001);
    for (rule, x, y, w, h) in boxes {
        let (px, py, pw, ph) = (
            16. + (x - min_x) * scale,
            16. + (y - min_y) * scale,
            (w * scale).max(8.),
            (h * scale).max(8.),
        );
        context.set_source_rgba(
            0.35,
            0.45,
            0.65,
            if matches!(rule.fields.get("disabled"), Some(Value::Bool(true))) {
                0.25
            } else {
                0.7
            },
        );
        context.rectangle(px, py, pw, ph);
        let _ = context.fill();
        context.set_source_rgb(0.9, 0.9, 0.9);
        context.move_to(px + 6., py + 20.);
        context.set_font_size(12.);
        let name: String = title(rule).chars().take(24).collect();
        let _ = context.show_text(&name);
        if rule.logical_size().is_some() && rule.coordinates().is_some() {
            geometry
                .borrow_mut()
                .push((rule.id.clone(), px, py, pw, ph, scale));
        }
    }
}

#[cfg(test)]
pub(super) fn test_detected_outputs(parent: &adw::ApplicationWindow) {
    use hyprland_editor_discovery::{MonitorSnapshot, SessionIdentity};
    fn named(widget: &gtk::Widget, name: &str) -> gtk::Widget {
        fn find(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
            if widget.widget_name() == name {
                return Some(widget.clone());
            }
            if let Some(expander) = widget.downcast_ref::<gtk::Expander>() {
                if let Some(found) = expander.child().and_then(|child| find(&child, name)) {
                    return Some(found);
                }
            }
            let mut child = widget.first_child();
            while let Some(widget) = child {
                if let Some(found) = find(&widget, name) {
                    return Some(found);
                }
                child = widget.next_sibling();
            }
            None
        }
        find(widget, name).unwrap_or_else(|| panic!("Widget {name}"))
    }
    fn click(window: &adw::Window, name: &str) {
        named(window.upcast_ref(), name)
            .downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
    }
    fn wait(button: &gtk::Button) {
        let context = gtk::glib::MainContext::default();
        let started = std::time::Instant::now();
        while !button.is_sensitive() {
            while context.pending() {
                context.iteration(false);
            }
            assert!(started.elapsed() < std::time::Duration::from_secs(6));
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    let provider: super::detected_outputs::Provider = std::sync::Arc::new(|| {
        Ok(MonitorSnapshot {
        identity: SessionIdentity {signature:"private-ui-fixture".into(),pid:std::process::id(),uid:unsafe{libc::geteuid()},start_ticks:1,boot_id:"fixture".into(),binary_sha256:"0".repeat(64)},
        commit:"unmapped-fixture".into(),version:None,sampled_unix_ms:0,duration_ms:1,
        monitors:serde_json::from_str(r#"[{"name":"DP-1","description":"Fixture display","width":2560,"height":1440,"refreshRate":143.97,"disabled":false,"availableModes":["2560x1440@143.97Hz","2560x1440@143.97Hz","unmodeled-format","1920x1080@60.00Hz"]},{"name":"HDMI-A-1","disabled":true}]"#).unwrap(),
    })
    });
    let state = super::initial_state();
    state
        .borrow_mut()
        .replace_monitors(vec![Rule::new("detected-test")])
        .unwrap();
    let status = label("");
    let window = show_with_outputs(parent, &state, &status, provider);
    named(window.upcast_ref(), "monitor-target-section")
        .downcast::<adw::ExpanderRow>()
        .unwrap()
        .set_expanded(true);
    named(window.upcast_ref(), "monitor-detected-section")
        .downcast::<gtk::Expander>()
        .unwrap()
        .set_expanded(true);
    let refresh = named(window.upcast_ref(), "monitor-detect-refresh")
        .downcast::<gtk::Button>()
        .unwrap();
    let generation = state.borrow().generation;
    click(&window, "monitor-detect-refresh");
    wait(&refresh);
    assert_eq!(state.borrow().generation, generation);
    assert_eq!(current(&state)[0].output, Output::Fallback);
    let outputs = named(window.upcast_ref(), "monitor-detected-output")
        .downcast::<gtk::DropDown>()
        .unwrap();
    assert_eq!(outputs.model().unwrap().n_items(), 3);
    assert_eq!(outputs.selected(), 0, "Refresh keeps the prompt selected");
    let target_kind = named(window.upcast_ref(), "monitor-target-kind")
        .downcast::<gtk::DropDown>()
        .unwrap();
    let target_name = named(window.upcast_ref(), "monitor-target")
        .downcast::<gtk::Entry>()
        .unwrap();
    assert!(target_name.text().is_empty());
    assert_eq!(target_kind.selected(), 0);
    outputs.set_selected(1);
    assert_eq!(target_name.text(), "DP-1");
    assert_eq!(target_kind.selected(), 1);
    assert_eq!(current(&state)[0].output, Output::Fallback);
    let modes = named(window.upcast_ref(), "monitor-detected-mode")
        .downcast::<gtk::DropDown>()
        .unwrap();
    assert_eq!(modes.model().unwrap().n_items(), 3);
    assert_eq!(
        modes.selected(),
        0,
        "Reported modes require explicit selection"
    );
    modes.set_selected(1);
    click(&window, "monitor-use-detected-mode");
    assert_eq!(
        state.borrow().generation,
        generation,
        "An unmatched output cannot receive its reported mode"
    );
    // The existing update action is deliberately required before keeping a mode.
    fn button_with_label(widget: &gtk::Widget, label: &str) -> Option<gtk::Button> {
        if let Some(button) = widget
            .downcast_ref::<gtk::Button>()
            .filter(|button| button.label().as_deref() == Some(label))
        {
            return Some(button.clone());
        }
        if let Some(expander) = widget.downcast_ref::<gtk::Expander>() {
            if let Some(found) = expander
                .child()
                .and_then(|child| button_with_label(&child, label))
            {
                return Some(found);
            }
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            if let Some(button) = button_with_label(&widget, label) {
                return Some(button);
            }
            child = widget.next_sibling();
        }
        None
    }
    button_with_label(window.upcast_ref(), "Update Output Match")
        .unwrap()
        .emit_clicked();
    assert_eq!(current(&state)[0].output, Output::Connector("DP-1".into()));
    click(&window, "monitor-use-detected-mode");
    assert_eq!(
        current(&state)[0].fields["mode"],
        Value::String("2560x1440@143.97".into())
    );
    state.borrow_mut().undo_last();
    assert!(!current(&state)[0].fields.contains_key("mode"));
    // Using a mode rebuilds the page from the draft.
    let context = gtk::glib::MainContext::default();
    for _ in 0..5 {
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    named(window.upcast_ref(), "monitor-detected-section")
        .downcast::<gtk::Expander>()
        .unwrap()
        .set_expanded(true);
    let refresh = named(window.upcast_ref(), "monitor-detect-refresh")
        .downcast::<gtk::Button>()
        .unwrap();
    let outputs = named(window.upcast_ref(), "monitor-detected-output")
        .downcast::<gtk::DropDown>()
        .unwrap();
    click(&window, "monitor-detect-refresh");
    state.borrow_mut().generation += 1;
    wait(&refresh);
    assert_eq!(outputs.model().unwrap().n_items(), 1);
    assert!(named(window.upcast_ref(), "monitor-detected-status")
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .contains("changed"));
    let (minimum, _, _, _) = window
        .content()
        .unwrap()
        .measure(gtk::Orientation::Horizontal, -1);
    assert!(minimum <= 350, "Detected-output UI needs {minimum}px");
    click(&window, "monitor-detect-refresh");
    window.destroy();
    wait(&refresh);
    while context.pending() {
        context.iteration(false);
    }
    assert_eq!(
        outputs.model().unwrap().n_items(),
        1,
        "Closed windows cannot receive discovery results"
    );
    let error_window = show_with_outputs(
        parent,
        &state,
        &status,
        std::sync::Arc::new(|| Err("fixture unavailable".into())),
    );
    let refresh = named(error_window.upcast_ref(), "monitor-detect-refresh")
        .downcast::<gtk::Button>()
        .unwrap();
    let generation = state.borrow().generation;
    click(&error_window, "monitor-detect-refresh");
    wait(&refresh);
    assert_eq!(state.borrow().generation, generation);
    assert!(named(error_window.upcast_ref(), "monitor-detected-status")
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .contains("fixture unavailable"));
    error_window.destroy();
}

#[cfg(test)]
pub(super) fn test_editor(window: &adw::ApplicationWindow) {
    use super::test_support::descendants;
    fn click(win: &adw::Window, name: &str) {
        descendants(win.upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.label().as_deref() == Some(name))
            .unwrap_or_else(|| panic!("button {name}"))
            .emit_clicked();
    }
    fn named<T: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>, name: &str) -> T {
        descendants(root.upcast_ref())
            .into_iter()
            .find(|w| w.widget_name() == name)
            .unwrap_or_else(|| panic!("{name}"))
            .downcast()
            .unwrap_or_else(|_| panic!("{name} type"))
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
    let row = |win: &adw::Window, key: &str| -> adw::ExpanderRow {
        named(win, &format!("monitor-field-{key}"))
    };
    let activate = |win: &adw::Window, name: &str| {
        named::<adw::ActionRow>(win, name).emit_by_name::<()>("activated", &[]);
        settle();
    };
    let tip = |win: &adw::Window, row: &str, tip: &str| {
        descendants(named::<gtk::Widget>(win, row).upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.tooltip_text().as_deref() == Some(tip))
            .unwrap_or_else(|| panic!("{tip}"))
            .emit_clicked();
        settle();
    };
    let feedback = |win: &adw::Window| named::<gtk::Label>(win, "monitor-feedback").text();
    let state = super::initial_state();
    let status = label("");
    let win = show(window, &state, &status);
    activate(&win, "monitor-add");
    assert_eq!(current(&state).len(), 1);
    assert!(state.borrow().dirty());
    named::<adw::ExpanderRow>(&win, "monitor-target-section").set_expanded(true);
    named::<gtk::DropDown>(&win, "monitor-target-kind").set_selected(1);
    named::<gtk::Entry>(&win, "monitor-target").set_text("DP-1");
    click(&win, "Update Output Match");
    settle();
    assert_eq!(current(&state)[0].output, Output::Connector("DP-1".into()));
    assert_eq!(
        named::<adw::ActionRow>(&win, "monitor-row-0").title(),
        "DP-1"
    );
    // A setting's switch puts its form's value into the draft.
    let fields = monitor::catalogue(&state.borrow().draft.version);
    for setting in &fields {
        if setting.lua_key == "icc" {
            continue;
        }
        if setting.lua_key == "reserved_area" {
            row(&win, "reserved").set_enable_expansion(false);
            settle();
        }
        row(&win, &setting.lua_key).set_enable_expansion(true);
        settle();
        assert!(
            current(&state)[0].fields.contains_key(&setting.lua_key),
            "{}: {}",
            setting.lua_key,
            feedback(&win)
        );
        row(&win, &setting.lua_key).set_expanded(false);
    }
    tip(&win, "monitor-row-0", "Duplicate");
    assert_eq!(current(&state).len(), 2);
    tip(&win, "monitor-row-1", "Move up");
    assert!(named::<adw::ActionRow>(&win, "monitor-row-0").has_css_class("selected-rule"));
    let after = current(&state);
    tip(&win, "monitor-row-0", "Remove");
    assert_eq!(current(&state).len(), 1);
    named::<gtk::Button>(&win, "monitor-undo").emit_clicked();
    settle();
    assert_eq!(current(&state), after);
    click(&win, "Review Monitor Lua");
    let review = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| w.title().as_deref() == Some("Review Monitor Lua"))
        .unwrap();
    let text = descendants(review.upcast_ref())
        .into_iter()
        .find_map(|w| w.downcast::<gtk::TextView>().ok())
        .unwrap();
    let buffer = text.buffer();
    let source = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
    assert_eq!(
        hyprland_editor_core::lua::parse(
            &source,
            &state.borrow().draft.version,
            &state.borrow().catalogue
        )
        .unwrap()
        .monitors
        .len(),
        2
    );
    review.destroy();
    if std::env::var_os("HYPRLAND_EDITOR_TEST_EXACT_RESIZE").is_some() {
        win.set_default_size(360, 760);
        settle();
        for setting in &fields {
            let r = row(&win, &setting.lua_key);
            r.set_expanded(true);
            settle();
            assert!(
                win.width() <= 360,
                "{} forced {}px",
                setting.id,
                win.width()
            );
            let (min, _, _, _) = win
                .content()
                .unwrap()
                .measure(gtk::Orientation::Horizontal, -1);
            assert!(min <= 340, "{} needs {min}px", setting.id);
            r.set_expanded(false);
        }
    }
    // Show explicit geometry in the captured fixture; it is not a hardware preview.
    let mut rules = current(&state);
    rules[0]
        .fields
        .insert("mode".into(), Value::String("2560x1440@144".into()));
    rules[0]
        .fields
        .insert("scale".into(), Value::String("1.25".into()));
    rules[0]
        .fields
        .insert("position".into(), Value::String("0x0".into()));
    rules[1].output = Output::Connector("HDMI-A-1".into());
    rules[1]
        .fields
        .insert("mode".into(), Value::String("1920x1080@60".into()));
    rules[1]
        .fields
        .insert("scale".into(), Value::String("1".into()));
    rules[1]
        .fields
        .insert("position".into(), Value::String("2048x0".into()));
    // Changed behind the open page: reopen instead of committing its forms.
    win.destroy();
    drop(win);
    settle();
    state.borrow_mut().replace_monitors(rules).unwrap();
    let win = show(window, &state, &status);
    settle();
    row(&win, "mode").set_expanded(true);
    win.set_default_size(820, 760);
    settle();
    let canvas: gtk::DrawingArea = named(&win, "monitor-map");
    let controllers = canvas.observe_controllers();
    let drag = (0..controllers.n_items())
        .find_map(|i| controllers.item(i).and_downcast::<gtk::GestureDrag>())
        .unwrap();
    let before_drag = current(&state);
    drag.emit_by_name::<()>("drag-begin", &[&30_f64, &30_f64]);
    drag.emit_by_name::<()>("drag-end", &[&20_f64, &10_f64]);
    assert_ne!(
        current(&state)[0].coordinates(),
        before_drag[0].coordinates()
    );
    named::<gtk::Button>(&win, "monitor-undo").emit_clicked();
    settle();
    assert_eq!(current(&state), before_drag);
    row(&win, "mode").set_expanded(true);
    settle();
    super::test_support::capture(&win, ".monitors.png");
    let weak = named::<gtk::Widget>(&win, "monitor-details").downgrade();
    drop(controllers);
    drop(drag);
    drop(canvas);
    win.destroy();
    drop(win);
    settle();
    assert!(
        weak.upgrade().is_none(),
        "Monitor controls leaked after closing"
    );
}
