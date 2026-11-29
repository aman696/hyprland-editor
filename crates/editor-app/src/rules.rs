//! Focused private rule declarations; no compositor mutation or expression execution.
use super::{label, monitors::choices, Shared};
use adw::prelude::*;
use hyprland_editor_core::{
    rule::{self, Effect, EffectValue, Geometry, Kind, MatchKind, Predicate, Rule},
    Setting, Value,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
mod native;
type Getter = Rc<dyn Fn() -> Result<(), String>>;
type ValueGetter = Box<dyn Fn() -> Result<EffectValue, String>>;
fn current(state: &Shared) -> Vec<Rule> {
    let s = state.borrow();
    s.rules.get(&s.draft.version).cloned().unwrap_or_default()
}
fn unique(rules: &[Rule]) -> String {
    (0..)
        .map(|n| format!("rule-{n}"))
        .find(|id| rules.iter().all(|r| r.id != *id))
        .unwrap()
}
fn text(panel: &gtk::Box, title: &str, initial: &str) -> gtk::Entry {
    panel.append(&label(title));
    let e = gtk::Entry::builder()
        .text(initial)
        .max_length(16384)
        .build();
    panel.append(&e);
    e
}
fn literal(
    panel: &gtk::Box,
    setting: &Setting,
    value: Option<Value>,
) -> Box<dyn Fn() -> Result<Value, String>> {
    let initial = value.or_else(|| setting.known_default());
    if ["Int", "Float"].contains(&setting.kind.as_str()) {
        let raw = initial.as_ref().map_or("0".into(), Value::lua);
        let e = text(panel, "Value", &raw);
        let integer = setting.kind == "Int";
        return Box::new(move || {
            if integer {
                e.text()
                    .parse::<i64>()
                    .map(Value::Int)
                    .map_err(|_| "Enter a whole number".into())
            } else {
                e.text()
                    .parse::<f64>()
                    .map(Value::Float)
                    .map_err(|_| "Enter a finite number".into())
            }
        });
    }
    let original = initial.clone();
    let get = super::controls::form(setting, initial, panel);
    let shown = get().ok();
    Box::new(move || {
        let value = get()?;
        if Some(&value) == shown.as_ref() {
            if let Some(original) = &original {
                return Ok(original.clone());
            }
        }
        Ok(value)
    })
}
fn effect_form(
    panel: &gtk::Box,
    setting: &Setting,
    value: Option<EffectValue>,
    version: &str,
) -> ValueGetter {
    if setting.lua_key == "border_color" {
        return super::rule_forms::border(panel, value, version);
    }
    if setting.kind == "String" {
        let raw = match &value {
            Some(EffectValue::Literal(Value::String(s))) => Some(s.clone()),
            _ => None,
        };
        if let Some(form) = super::rule_forms::string(panel, &setting.lua_key, raw) {
            return form;
        }
    }
    if setting.kind == "ExpressionVec2" {
        let geometry = match value {
            Some(EffectValue::Geometry(g)) => g,
            _ => Geometry::Axes([Value::String("0".into()), Value::String("0".into())]),
        };
        panel.append(&label(
            "Expressions are stored in your draft and are not evaluated here.",
        ));
        let mode = choices(
            panel,
            &["Two Axes", "Combined Expression", "Clear Geometry"],
            match &geometry {
                Geometry::Axes(_) => 0,
                Geometry::Text(s) if s.is_empty() => 2,
                _ => 1,
            },
        );
        let axes = match &geometry {
            Geometry::Axes(v) => v.clone(),
            Geometry::Text(_) => [Value::String("0".into()), Value::String("0".into())],
        };
        let display = |v: &Value| match v {
            Value::String(s) => s.clone(),
            v => v.lua(),
        };
        let two_axes = gtk::Box::new(gtk::Orientation::Vertical, 8);
        panel.append(&two_axes);
        let combined = gtk::Box::new(gtk::Orientation::Vertical, 8);
        panel.append(&combined);
        let x = text(&two_axes, "X / Width Expression", &display(&axes[0]));
        let y = text(&two_axes, "Y / Height Expression", &display(&axes[1]));
        let raw = text(
            &combined,
            "Combined Expression",
            match &geometry {
                Geometry::Text(s) => s,
                _ => "",
            },
        );
        let axes_box = two_axes.downgrade();
        let raw_box = combined.downgrade();
        let update = move |mode: &gtk::DropDown| {
            if let (Some(axes), Some(raw)) = (axes_box.upgrade(), raw_box.upgrade()) {
                axes.set_visible(mode.selected() == 0);
                raw.set_visible(mode.selected() == 1);
            }
        };
        update(&mode);
        mode.connect_selected_notify(update);
        return Box::new(move || {
            Ok(EffectValue::Geometry(match mode.selected() {
                0 => {
                    let values = [x.text().to_string(), y.text().to_string()];
                    let keep = |i: usize| {
                        if values[i] == display(&axes[i]) {
                            axes[i].clone()
                        } else {
                            Value::String(values[i].clone())
                        }
                    };
                    Geometry::Axes([keep(0), keep(1)])
                }
                1 => Geometry::Text(raw.text().into()),
                _ => Geometry::Text(String::new()),
            }))
        });
    }
    let initial = if let Some(EffectValue::Literal(v)) = value {
        Some(v)
    } else {
        None
    };
    if setting.kind == "String" {
        panel.append(&label("Literal effect text is retained. Specialized action/selector/style builders and runtime interpretation remain in progress."));
    }
    let get = literal(panel, setting, initial);
    Box::new(move || get().map(EffectValue::Literal))
}
fn predicate_form(
    panel: &gtk::Box,
    kind: Kind,
    property: &str,
    value: Option<Value>,
) -> Box<dyn Fn() -> Result<Value, String>> {
    let authoring = value.is_none();
    let engine = rule::match_kind(kind, property).expect("audited predicate");
    let initial = value.unwrap_or_else(|| match engine {
        MatchKind::Bool => Value::Bool(false),
        MatchKind::Int => Value::Int(0),
        _ => Value::String(String::new()),
    });
    if let Value::Bool(b) = initial {
        let switch = gtk::Switch::builder()
            .active(b)
            .halign(gtk::Align::Start)
            .build();
        panel.append(&switch);
        return Box::new(move || Ok(Value::Bool(switch.is_active())));
    }
    if let Value::Int(n) = initial {
        let e = text(panel, "Whole Number", &n.to_string());
        return Box::new(move || {
            e.text()
                .parse()
                .map(Value::Int)
                .map_err(|_| "Enter a whole number".into())
        });
    }
    let Value::String(raw) = initial else {
        unreachable!()
    };
    let (pattern, negated) = if engine == MatchKind::Regex {
        raw.strip_prefix("negative:")
            .map_or((raw.as_str(), false), |s| (s, true))
    } else {
        (raw.as_str(), false)
    };
    let mode = if engine == MatchKind::Regex {
        let mode = choices(
            panel,
            &["Exact Text", "Regular Expression"],
            u32::from(!authoring),
        );
        mode.set_widget_name("rule-pattern-mode");
        Some(mode)
    } else {
        None
    };
    let negative = gtk::CheckButton::with_label("Does Not Match");
    negative.set_active(negated);
    if engine == MatchKind::Regex {
        panel.append(&negative);
    }
    let e = text(
        panel,
        if engine == MatchKind::Regex {
            "Text or Pattern"
        } else {
            "Match Value"
        },
        pattern,
    );
    let get_pattern: Rc<dyn Fn() -> String> = Rc::new({
        let e = e.clone();
        let mode = mode.clone();
        let negative = negative.clone();
        move || {
            if mode.as_ref().is_some_and(|m| m.selected() == 0) {
                hyprland_editor_core::regex::rule_literal(&e.text(), negative.is_active())
            } else if mode.is_some() && negative.is_active() {
                format!("negative:{}", e.text())
            } else {
                e.text().into()
            }
        }
    });
    if engine == MatchKind::Regex {
        panel.append(&label(
            "Matches the whole sample. Sample checks do not detect live windows or layers.",
        ));
        let sample = text(panel, "Sample Text", "");
        sample.set_max_length(65536);
        let button = gtk::Button::with_label("Check Sample");
        panel.append(&button);
        let result = label("");
        panel.append(&result);
        let get_sample_pattern = get_pattern.clone();
        let sample = sample.downgrade();
        let result = result.downgrade();
        button.connect_clicked(move |button| {
            let (Some(sample), Some(result)) = (sample.upgrade(), result.upgrade()) else {
                return;
            };
            let pattern_value = get_sample_pattern();
            let sample_value = sample.text().to_string();
            let (expression, negated) = pattern_value
                .strip_prefix("negative:")
                .map_or((pattern_value.as_str(), false), |s| (s, true));
            let request = hyprland_editor_core::regex::Sample {
                pattern: expression.into(),
                text: sample_value.clone(),
                negated,
            };
            let (send, receive) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = send.send(super::worker::run(super::worker::Request::CheckRegex(
                    request,
                )));
            });
            button.set_sensitive(false);
            result.set_text("Checking isolated sample…");
            let get_sample_pattern = get_sample_pattern.clone();
            let sample = sample.downgrade();
            let result = result.downgrade();
            let button = button.downgrade();
            gtk::glib::timeout_add_local(std::time::Duration::from_millis(30), move || {
                let (Some(sample), Some(result), Some(button)) =
                    (sample.upgrade(), result.upgrade(), button.upgrade())
                else {
                    return gtk::glib::ControlFlow::Break;
                };
                if button.root().is_none() {
                    return gtk::glib::ControlFlow::Break;
                }
                match receive.try_recv() {
                    Ok(response) => {
                        button.set_sensitive(true);
                        if get_sample_pattern() != pattern_value || sample.text() != sample_value {
                            result.set_text("Inputs changed; check the current sample again.");
                        } else {
                            let message = match response {
                                Ok(super::worker::Response::RegexMatch(true)) => {
                                    "Sample matches".into()
                                }
                                Ok(super::worker::Response::RegexMatch(false)) => {
                                    "Sample does not match".into()
                                }
                                Ok(_) => "Unexpected sample response".into(),
                                Err(e) => format!("Pattern check failed: {e}"),
                            };
                            result.set_text(&message);
                        }
                        gtk::glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
                    Err(_) => {
                        button.set_sensitive(true);
                        result.set_text("Sample worker stopped");
                        gtk::glib::ControlFlow::Break
                    }
                }
            });
        });
    }
    Box::new(move || Ok(Value::String(get_pattern())))
}
fn properties(kind: Kind) -> Vec<&'static str> {
    match kind {
        Kind::Window => vec![
            "class",
            "title",
            "initial_class",
            "initial_title",
            "float",
            "tag",
            "xwayland",
            "fullscreen",
            "pin",
            "focus",
            "group",
            "modal",
            "fullscreen_state_internal",
            "fullscreen_state_client",
            "workspace",
            "content",
            "xdg_tag",
        ],
        Kind::Layer => vec!["namespace"],
    }
}

/// Short text for a value shown in a row subtitle.
fn short(text: String) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(40).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}
fn effect_text(value: &EffectValue) -> String {
    use super::presentation::value_text;
    short(match value {
        EffectValue::Literal(v) => value_text(v),
        EffectValue::Geometry(Geometry::Text(s)) if s.is_empty() => "cleared".into(),
        EffectValue::Geometry(Geometry::Text(s)) | EffectValue::BorderText(s) => s.clone(),
        EffectValue::Geometry(Geometry::Axes([x, y])) => {
            format!("{} {}", value_text(x), value_text(y))
        }
    })
}
fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Window => "Window",
        Kind::Layer => "Layer",
    }
}
/// The list title of a rule: its name, or what it is.
fn title(rule: &Rule) -> String {
    match rule.name.as_deref().filter(|n| !n.is_empty()) {
        Some(name) => format!("{} Rule {name}", kind_name(rule.kind)),
        None => format!("Unnamed {} Rule", kind_name(rule.kind)),
    }
}
/// What a rule matches and does, for its list row.
fn summary(rule: &Rule) -> String {
    let mut parts: Vec<String> = Vec::new();
    if rule.legacy.is_some() {
        parts.push("Imported".into());
    }
    if rule.enabled == Some(false) {
        parts.push("Disabled".into());
    }
    if rule.predicates.is_empty() {
        parts.push(format!("Every {}", kind_name(rule.kind).to_lowercase()));
    } else {
        parts.extend(rule.predicates.iter().map(|p| {
            format!(
                "{} {}",
                super::human_name(&p.property).to_lowercase(),
                short(super::presentation::value_text(&p.value))
            )
        }));
    }
    if rule.effects.is_empty() {
        parts.push("Changes nothing yet".into());
    } else {
        parts.push(format!(
            "→ {}",
            rule.effects
                .iter()
                .map(|e| super::human_name(&e.key).to_lowercase())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    parts.join(" · ")
}
/// The value a new effect starts with: what its form shows untouched.
fn default_effect(setting: &Setting, native: bool, version: &str) -> Result<EffectValue, String> {
    let scratch = gtk::Box::new(gtk::Orientation::Vertical, 0);
    if native {
        native::effect(&scratch, setting, None, version)()
    } else {
        effect_form(&scratch, setting, None, version)()
    }
}
/// The value a new condition starts with: what its form shows untouched.
fn default_predicate(kind: Kind, property: &str, native: bool) -> Result<Value, String> {
    let scratch = gtk::Box::new(gtk::Orientation::Vertical, 0);
    if native {
        match native::predicate(&scratch, kind, property, None)()? {
            EffectValue::Literal(v) => Ok(v),
            _ => Err("Native condition needs literal text".into()),
        }
    } else {
        predicate_form(&scratch, kind, property, None)()
    }
}
/// Split a named rule into one declaration per effect, in the shown order.
fn split_effects(rules: &mut Vec<Rule>, index: usize) -> Result<(), String> {
    let mut first = rules.get(index).cloned().ok_or("Rule was removed")?;
    if first.legacy.is_some() {
        return Err("Native block effect order is determined by the loader; inline effects already retain their written order.".into());
    }
    if first.name.as_ref().is_none_or(|n| n.is_empty()) {
        return Err("Give the rule a name before ordering its effects.".into());
    }
    if first.effects.len() < 2 {
        return Err("This rule has at most one effect.".into());
    }
    let effects = std::mem::take(&mut first.effects);
    let (name, kind, enabled) = (first.name.clone(), first.kind, first.enabled);
    first.effects.push(effects[0].clone());
    rules[index] = first;
    for (n, effect) in effects.into_iter().enumerate().skip(1) {
        let mut next = Rule::new(&unique(rules), kind);
        next.name = name.clone();
        next.enabled = enabled;
        next.effects.push(effect);
        rules.insert(index + n, next);
    }
    Ok(())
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
    b.set_tooltip_text(Some("Put these values into the draft"));
    b
}
/// The page's own buttons (Apply, remove, move), not those inside forms.
fn page_buttons(host: &gtk::Box) -> Vec<gtk::Button> {
    let mut out = Vec::new();
    let mut stack: Vec<gtk::Widget> = vec![host.clone().upcast()];
    while let Some(w) = stack.pop() {
        let mut child = w.first_child();
        while let Some(c) = child {
            child = c.next_sibling();
            if let Ok(b) = c.clone().downcast::<gtk::Button>() {
                if b.widget_name().starts_with("rule-") {
                    out.push(b);
                    continue;
                }
            }
            stack.push(c);
        }
    }
    out
}
type PredicateGetter = Box<dyn Fn() -> Result<Value, String>>;
type Change<'a> = &'a dyn Fn(&mut Rule) -> Result<(), String>;
type Edit = Rc<dyn Fn(Change) -> Result<(), String>>;
/// The page for one rule: name and enabled state, its conditions and its
/// effects, each a row with its form. The forms have no change signals, so
/// every Apply (and switching rules or closing) commits all of them together.
fn details(
    host: &gtk::Box,
    state: &Shared,
    rule: &Rule,
    status: &gtk::Label,
    feedback: &gtk::Label,
    list_changed: &Rc<dyn Fn()>,
    rebuild: &Rc<dyn Fn()>,
) -> Getter {
    let version = state.borrow().draft.version.clone();
    let id = rule.id.clone();
    let kind = rule.kind;
    let native_rule = rule.legacy.is_some();
    let report = {
        let feedback = feedback.clone();
        move |r: Result<(), String>| match r {
            Ok(()) => feedback.set_text(""),
            Err(e) => feedback.set_text(&e),
        }
    };
    let group = adw::PreferencesGroup::builder()
        .title(gtk::glib::markup_escape_text(&title(rule)))
        .build();
    group.set_widget_name("rule-details");
    if native_rule {
        group.set_description(Some("Imported .conf rule. Review Source Copy includes these edits. Repeated block names can supply earlier values; inline effects keep their order."));
    }
    host.append(&group);
    let name = adw::EntryRow::builder()
        .title(if native_rule {
            "Name (named rules are written as blocks)"
        } else {
            "Name (optional)"
        })
        .text(rule.name.as_deref().unwrap_or(""))
        .show_apply_button(true)
        .build();
    name.set_widget_name("rule-name");
    group.add(&name);
    let enabled = adw::ComboRow::builder()
        .title("Rule")
        .model(&gtk::StringList::new(&[
            "Enabled (Default)",
            "Explicitly Enabled",
            "Disabled",
        ]))
        .selected(match rule.enabled {
            None => 0,
            Some(true) => 1,
            Some(false) => 2,
        })
        .visible(!native_rule)
        .build();
    enabled.set_widget_name("rule-enabled");
    group.add(&enabled);
    // A named native block's enable integer: the pinned loader disables
    // window blocks on 0, but layer blocks on nonzero.
    let native_enable = rule.legacy.as_ref().filter(|n| n.block).map(|n| {
        let row = adw::ExpanderRow::builder()
            .title("Block Enable")
            .subtitle(match n.enable {
                None => "Not written".to_owned(),
                Some(v) => format!("enable = {v}"),
            })
            .build();
        row.set_widget_name("rule-native-enable-row");
        let body = inset();
        let hint = label("Window blocks are disabled on 0, layer blocks on nonzero.");
        hint.add_css_class("dim-label");
        body.append(&hint);
        let mode = choices(
            &body,
            &[
                "Unspecified",
                "Enabled by loader",
                "Disabled by loader",
                "Native integer",
            ],
            match n.enable {
                None => 0,
                Some(v) if v == 0 || v == 1 => {
                    if (kind == Kind::Window && v != 0) || (kind == Kind::Layer && v == 0) {
                        1
                    } else {
                        2
                    }
                }
                Some(_) => 3,
            },
        );
        mode.set_widget_name("rule-native-enable-mode");
        let raw = text(
            &body,
            "Native enable integer",
            &n.enable.unwrap_or(1).to_string(),
        );
        raw.set_widget_name("rule-native-enable");
        let apply = apply_button("rule-native-enable-apply");
        body.append(&apply);
        row.add_row(&body);
        group.add(&row);
        (mode, raw)
    });

    // Conditions: one row per set property, with its form.
    let matches = adw::PreferencesGroup::builder()
        .title("Applies To")
        .description(if rule.predicates.is_empty() {
            format!(
                "No conditions: every {} matches.",
                kind_name(kind).to_lowercase()
            )
        } else {
            format!("{}s matching every condition.", kind_name(kind))
        })
        .build();
    matches.set_widget_name("rule-conditions");
    host.append(&matches);
    let predicates: Rc<RefCell<Vec<(String, PredicateGetter)>>> = Rc::default();
    for (i, p) in rule.predicates.iter().enumerate() {
        let row = adw::ExpanderRow::builder()
            .title(gtk::glib::markup_escape_text(&super::human_name(
                &p.property,
            )))
            .subtitle(gtk::glib::markup_escape_text(&short(
                super::presentation::value_text(&p.value),
            )))
            .build();
        row.set_widget_name(&format!("rule-condition-{i}"));
        row.add_suffix(&{
            let b = icon("user-trash-symbolic", "Remove condition", true);
            b.set_widget_name(&format!("rule-condition-remove-{i}"));
            b
        });
        let body = inset();
        let get: PredicateGetter = if native_rule {
            let get = native::predicate(&body, kind, &p.property, Some(p.value.clone()));
            Box::new(move || match get()? {
                EffectValue::Literal(v) => Ok(v),
                _ => Err("Native condition needs literal text".into()),
            })
        } else {
            predicate_form(&body, kind, &p.property, Some(p.value.clone()))
        };
        body.append(&apply_button(&format!("rule-condition-apply-{i}")));
        row.add_row(&body);
        matches.add(&row);
        predicates.borrow_mut().push((p.property.clone(), get));
    }
    let available: Vec<String> = if native_rule {
        hyprland_editor_core::legacy_rule::properties()
            .iter()
            .map(|s| (*s).to_owned())
            .collect::<Vec<_>>()
    } else {
        properties(kind).iter().map(|s| (*s).to_owned()).collect()
    }
    .into_iter()
    .filter(|k| rule.predicates.iter().all(|p| p.property != *k))
    .collect();
    let mut names = vec!["Choose…".to_owned()];
    names.extend(available.iter().map(|k| super::human_name(k)));
    let add_condition = adw::ComboRow::builder()
        .title("Add Condition")
        .model(&gtk::StringList::new(
            &names.iter().map(String::as_str).collect::<Vec<_>>(),
        ))
        .visible(!available.is_empty())
        .build();
    add_condition.set_widget_name("rule-add-condition");
    matches.add(&add_condition);

    // Effects, by position: they may repeat and their order matters.
    let fields = rule::catalogue(kind, &version);
    let effects_group = adw::PreferencesGroup::builder()
        .title("Does")
        .description(if rule.effects.is_empty() {
            "No effects yet."
        } else if native_rule || rule.name.is_none() {
            "Effects apply in the order shown."
        } else {
            "A named rule's effects apply in no fixed order; Order Effects Explicitly fixes it."
        })
        .build();
    effects_group.set_widget_name("rule-effects");
    host.append(&effects_group);
    let effects: Rc<RefCell<Vec<(String, ValueGetter)>>> = Rc::default();
    let count = rule.effects.len();
    for (i, e) in rule.effects.iter().enumerate() {
        let Some(setting) = fields.iter().find(|s| s.lua_key == e.key) else {
            continue;
        };
        let row = adw::ExpanderRow::builder()
            .title(gtk::glib::markup_escape_text(&super::human_name(&e.key)))
            .subtitle(gtk::glib::markup_escape_text(&effect_text(&e.value)))
            .build();
        row.set_widget_name(&format!("rule-effect-{i}"));
        // An expander row stacks suffixes right to left, so add them reversed.
        for (code, icon_name, tip, on) in [
            (2u8, "user-trash-symbolic", "Remove effect", true),
            (1, "go-down-symbolic", "Apply later", i + 1 < count),
            (0, "go-up-symbolic", "Apply earlier", i > 0),
        ] {
            let b = icon(icon_name, tip, on);
            b.set_widget_name(&format!("rule-effect-op-{code}-{i}"));
            row.add_suffix(&b);
        }
        let body = inset();
        let get = if native_rule {
            native::effect(&body, setting, Some(e.value.clone()), &version)
        } else {
            effect_form(&body, setting, Some(e.value.clone()), &version)
        };
        body.append(&apply_button(&format!("rule-effect-apply-{i}")));
        row.add_row(&body);
        effects_group.add(&row);
        effects.borrow_mut().push((e.key.clone(), get));
    }
    let mut names = vec!["Choose…".to_owned()];
    names.extend(fields.iter().map(|s| super::human_name(&s.lua_key)));
    let add_effect = adw::ComboRow::builder()
        .title("Add Effect")
        .model(&gtk::StringList::new(
            &names.iter().map(String::as_str).collect::<Vec<_>>(),
        ))
        .build();
    add_effect.set_widget_name("rule-add-effect");
    effects_group.add(&add_effect);
    let order = adw::ActionRow::builder()
        .title("Order Effects Explicitly")
        .subtitle("Splits this rule into one rule per effect, in the order shown")
        .activatable(true)
        .visible(!native_rule && rule.name.as_ref().is_some_and(|n| !n.is_empty()) && count > 1)
        .build();
    order.set_widget_name("rule-order-effects");
    effects_group.add(&order);

    // Read every form into the rule, change it with `f`, and put it in the draft.
    let edit: Edit = {
        let (state, status, id, version, name, predicates, effects) = (
            state.clone(),
            status.clone(),
            id.clone(),
            version.clone(),
            name.downgrade(),
            predicates.clone(),
            effects.clone(),
        );
        Rc::new(move |f| {
            let mut rules = current(&state);
            let index = rules
                .iter()
                .position(|r| r.id == id)
                .ok_or("Rule was removed")?;
            let mut updated = rules[index].clone();
            // Weak: the name row's apply handler holds this closure.
            let typed = name
                .upgrade()
                .ok_or("The rule page was closed")?
                .text()
                .to_string();
            updated.name = (!typed.is_empty()).then_some(typed);
            updated.predicates = predicates
                .borrow()
                .iter()
                .map(|(property, get)| {
                    Ok(Predicate {
                        property: property.clone(),
                        value: get()?,
                    })
                })
                .collect::<Result<_, String>>()?;
            updated.effects = effects
                .borrow()
                .iter()
                .map(|(key, get)| {
                    Ok(Effect {
                        key: key.clone(),
                        value: get()?,
                    })
                })
                .collect::<Result<_, String>>()?;
            if let Some(n) = &updated.legacy {
                let block = updated.name.is_some();
                let enable = match (&native_enable, block) {
                    (_, false) => None,
                    (None, true) => n.enable,
                    (Some((mode, raw)), true) => match mode.selected() {
                        0 => None,
                        1 => Some(i64::from(updated.kind == Kind::Window)),
                        2 => Some(i64::from(updated.kind != Kind::Window)),
                        _ => Some(
                            raw.text()
                                .parse::<i64>()
                                .map_err(|_| "Enter a native signed enable integer")?,
                        ),
                    },
                };
                updated.legacy = Some(hyprland_editor_core::legacy_rule::Native { block, enable });
                updated.enabled = None;
            }
            f(&mut updated)?;
            updated.validate(&version)?;
            rules[index] = updated;
            state.borrow_mut().replace_rules(rules)?;
            super::summary(&state, &status);
            Ok(())
        })
    };
    // Edit, report, and redraw the page when it worked.
    let act: Rc<dyn Fn(Change)> = {
        let (edit, report, rebuild) = (edit.clone(), report.clone(), rebuild.clone());
        Rc::new(move |f| {
            let result = edit(f);
            let ok = result.is_ok();
            report(result);
            if ok {
                rebuild();
            }
        })
    };
    {
        let act = act.clone();
        name.connect_apply(move |_| act(&|_| Ok(())));
    }
    {
        let (state, status, id, report, list_changed) = (
            state.clone(),
            status.clone(),
            id.clone(),
            report.clone(),
            list_changed.clone(),
        );
        enabled.connect_selected_notify(move |r| {
            let value = match r.selected() {
                0 => None,
                1 => Some(true),
                _ => Some(false),
            };
            let mut rules = current(&state);
            let Some(rule) = rules.iter_mut().find(|r| r.id == id) else {
                return;
            };
            rule.enabled = value;
            let result = state.borrow_mut().replace_rules(rules);
            if result.is_ok() {
                super::summary(&state, &status);
            }
            report(result);
            list_changed();
        });
    }
    for button in page_buttons(host) {
        let n = button.widget_name().to_string();
        let act = act.clone();
        let op: Option<(u8, usize)> = n
            .strip_prefix("rule-effect-op-")
            .and_then(|s| s.split_once('-'))
            .and_then(|(c, i)| Some((c.parse().ok()?, i.parse().ok()?)));
        let removed: Option<usize> = n
            .strip_prefix("rule-condition-remove-")
            .and_then(|i| i.parse().ok());
        button.connect_clicked(move |_| match (op, removed) {
            (Some((code, i)), _) => act(&|r| {
                match code {
                    0 if i > 0 => r.effects.swap(i, i - 1),
                    1 if i + 1 < r.effects.len() => r.effects.swap(i, i + 1),
                    2 if i < r.effects.len() => {
                        r.effects.remove(i);
                    }
                    _ => {}
                }
                Ok(())
            }),
            (None, Some(i)) => act(&|r| {
                if i < r.predicates.len() {
                    r.predicates.remove(i);
                }
                Ok(())
            }),
            _ => act(&|_| Ok(())),
        });
    }
    {
        let (act, report) = (act.clone(), report.clone());
        add_condition.connect_selected_notify(move |row| {
            let Some(key) = row
                .selected()
                .checked_sub(1)
                .and_then(|i| available.get(i as usize))
                .cloned()
            else {
                return;
            };
            match default_predicate(kind, &key, native_rule) {
                Ok(value) => act(&|r| {
                    r.predicates.push(Predicate {
                        property: key.clone(),
                        value: value.clone(),
                    });
                    Ok(())
                }),
                Err(e) => report(Err(e)),
            }
            let row = row.downgrade();
            gtk::glib::idle_add_local_once(move || {
                if let Some(row) = row.upgrade() {
                    row.set_selected(0);
                }
            });
        });
    }
    {
        let (act, report, version) = (act.clone(), report.clone(), version.clone());
        add_effect.connect_selected_notify(move |row| {
            let Some(setting) = row
                .selected()
                .checked_sub(1)
                .and_then(|i| fields.get(i as usize))
            else {
                return;
            };
            match default_effect(setting, native_rule, &version) {
                Ok(value) => act(&|r| {
                    r.effects.push(Effect {
                        key: setting.lua_key.clone(),
                        value: value.clone(),
                    });
                    Ok(())
                }),
                Err(e) => report(Err(e)),
            }
            let row = row.downgrade();
            gtk::glib::idle_add_local_once(move || {
                if let Some(row) = row.upgrade() {
                    row.set_selected(0);
                }
            });
        });
    }
    {
        let (edit, state, status, id, report, rebuild) = (
            edit.clone(),
            state.clone(),
            status.clone(),
            id.clone(),
            report.clone(),
            rebuild.clone(),
        );
        order.connect_activated(move |_| {
            let result = edit(&|_| Ok(())).and_then(|()| {
                let mut rules = current(&state);
                let index = rules
                    .iter()
                    .position(|r| r.id == id)
                    .ok_or("Rule was removed")?;
                split_effects(&mut rules, index)?;
                state.borrow_mut().replace_rules(rules)?;
                super::summary(&state, &status);
                Ok(())
            });
            let ok = result.is_ok();
            report(result);
            if ok {
                rebuild();
            }
        });
    }
    let list_changed = list_changed.clone();
    Rc::new(move || {
        edit(&|_| Ok(()))?;
        list_changed();
        Ok(())
    })
}
pub(super) fn connect(
    button: &gtk::Button,
    parent: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
) {
    let weak = parent.downgrade();
    let state = state.clone();
    let status = status.clone();
    button.connect_clicked(move |_| {
        if let Some(parent) = weak.upgrade() {
            show(&parent, &state, &status);
        }
    });
}
pub(super) fn show(
    parent: &impl IsA<gtk::Window>,
    state: &Shared,
    status: &gtk::Label,
) -> adw::Window {
    let (win, root, content) =
        super::controls::editor_window(parent, "Window and Layer Rules", 700);
    let intro = label("Rules change how some windows or layers look and behave: float them, size them, make them see-through. Pick a rule to edit it; changes go into your draft.");
    intro.add_css_class("dim-label");
    content.append(&intro);
    let list = adw::PreferencesGroup::builder().title("Rules").build();
    list.set_widget_name("rule-list");
    let undo = icon("edit-undo-symbolic", "Undo the last change", true);
    undo.set_widget_name("rule-undo");
    list.set_header_suffix(Some(&undo));
    content.append(&list);
    let host = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.append(&host);
    let feedback = label("");
    feedback.set_widget_name("rule-feedback");
    feedback.add_css_class("error");
    content.append(&feedback);
    // Wraps on narrow windows.
    let actions = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(1)
        .max_children_per_line(2)
        .column_spacing(6)
        .row_spacing(6)
        .build();
    let check = gtk::Button::with_label("Check Rule Relationships");
    check.set_widget_name("rule-check");
    actions.insert(&check, -1);
    let save = gtk::Button::with_label("Save Draft");
    save.set_visible(
        parent
            .upcast_ref::<gtk::Window>()
            .is::<adw::ApplicationWindow>(),
    );
    actions.insert(&save, -1);
    content.append(&actions);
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
    // Rebuild the list; with `all`, the selected rule's page too.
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
            let rules = current(&state);
            if selected.get() >= rules.len() {
                selected.set(rules.len().saturating_sub(1));
            }
            let len = rules.len();
            // Change the rules list and select `target` afterwards.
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
                    let mut rules = current(&state);
                    let target = match op {
                        0 | 5 => {
                            let mut r = Rule::new(
                                &unique(&rules),
                                if op == 5 { Kind::Layer } else { Kind::Window },
                            );
                            if state
                                .borrow()
                                .legacy_sources
                                .contains_key(&state.borrow().draft.version)
                            {
                                r.legacy = Some(hyprland_editor_core::legacy_rule::Native {
                                    block: false,
                                    enable: None,
                                });
                            }
                            rules.push(r);
                            rules.len() - 1
                        }
                        1 if index < rules.len() => {
                            let mut r = rules[index].clone();
                            r.id = unique(&rules);
                            if let Some(base) = r.name.clone().filter(|n| !n.is_empty()) {
                                r.name = (1..).map(|n| format!("{base} copy {n}")).find(|name| {
                                    rules.iter().all(|other| {
                                        other.kind != r.kind || other.name.as_ref() != Some(name)
                                    })
                                });
                            }
                            rules.insert(index + 1, r);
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
                    let result = state.borrow_mut().replace_rules(rules);
                    match result {
                        Ok(()) => {
                            feedback.set_text("");
                            super::summary(&state, &status);
                            selected.set(target);
                            let again = again.clone();
                            // Not inside the clicked row's own signal.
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
                row.set_widget_name(&format!("rule-row-{i}"));
                let mark = gtk::Image::from_icon_name("object-select-symbolic");
                mark.set_opacity(if i == selected.get() { 1. } else { 0. });
                row.add_prefix(&mark);
                if i == selected.get() {
                    row.add_css_class("selected-rule");
                }
                for (op, name, tip, enabled) in [
                    (
                        3u8,
                        "go-up-symbolic",
                        "Move up (earlier rules apply first)",
                        i > 0,
                    ),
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
                (0u8, "Add Window Rule", "rule-add-window"),
                (5, "Add Layer Rule", "rule-add-layer"),
            ] {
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
            let rebuild: Rc<dyn Fn()> = {
                let again = again.clone();
                Rc::new(move || {
                    let again = again.clone();
                    gtk::glib::idle_add_local_once(move || again(true));
                })
            };
            *commit.borrow_mut() = rules
                .get(selected.get())
                .map(|r| details(&host, &state, r, &status, &feedback, &only_list, &rebuild));
            if rules.is_empty() {
                let empty = label("No rules yet. Add a window rule to float, size or style some windows, or a layer rule for bars and launchers.");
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
    // The rebuild closure holds the list and page; drop it with the window so
    // nothing outlives the editor.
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
            let messages = rule::findings(&current(&state));
            feedback.set_text(&if messages.is_empty() {
                "No literal relationship warnings. Runtime matching and activation remain unverified."
                    .into()
            } else {
                messages.join("\n")
            });
        });
    }
    {
        let (flush, feedback) = (flush.clone(), feedback.clone());
        let weak = parent.downgrade();
        save.connect_clicked(move |_| {
            if let Err(e) = flush() {
                feedback.set_text(&e);
                return;
            }
            if let Some(parent) = weak.upgrade() {
                if let Some(a) = parent
                    .upcast_ref::<gtk::Window>()
                    .downcast_ref::<adw::ApplicationWindow>()
                    .and_then(|window| window.lookup_action("save-draft"))
                {
                    a.activate(None);
                }
            }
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
    fn named<T: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>, name: &str) -> T {
        descendants(root.upcast_ref())
            .into_iter()
            .find(|w| w.widget_name() == name)
            .unwrap_or_else(|| panic!("{name}"))
            .downcast()
            .unwrap_or_else(|_| panic!("{name} type"))
    }
    fn within<T: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>) -> Vec<T> {
        descendants(root.upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<T>().ok())
            .collect()
    }
    fn tip(root: &impl IsA<gtk::Widget>, tip: &str) -> gtk::Button {
        within::<gtk::Button>(root)
            .into_iter()
            .find(|b| b.tooltip_text().as_deref() == Some(tip))
            .unwrap_or_else(|| panic!("{tip}"))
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
        named::<adw::ActionRow>(win, name).emit_by_name::<()>("activated", &[]);
        settle();
    };
    let feedback = |win: &adw::Window| named::<gtk::Label>(win, "rule-feedback").text();
    let state = super::initial_state();
    let status = label("");
    let win = show(parent, &state, &status);
    activate(&win, "rule-add-window");
    assert!(state.borrow().dirty());
    assert_eq!(current(&state).len(), 1);
    let name: adw::EntryRow = named(&win, "rule-name");
    name.set_text("test");
    name.emit_by_name::<()>("apply", &[]);
    settle();
    assert_eq!(current(&state)[0].name.as_deref(), Some("test"));
    assert!(named::<adw::ActionRow>(&win, "rule-row-0")
        .title()
        .contains("test"));

    // A condition: added from the combo, its pattern checked against a sample.
    named::<adw::ComboRow>(&win, "rule-add-condition").set_selected(1);
    settle();
    assert_eq!(current(&state)[0].predicates[0].property, "class");
    let condition: adw::ExpanderRow = named(&win, "rule-condition-0");
    named::<gtk::DropDown>(&condition, "rule-pattern-mode").set_selected(1);
    let entries = within::<gtk::Entry>(&condition);
    entries[0].set_text("foo.*");
    entries[1].set_text("foobar");
    settle();
    within::<gtk::Button>(&condition)
        .into_iter()
        .find(|b| b.label().as_deref() == Some("Check Sample"))
        .unwrap()
        .emit_clicked();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !within::<gtk::Label>(&condition)
        .iter()
        .any(|l| l.text() == "Sample matches")
    {
        while context.pending() {
            context.iteration(false);
        }
        assert!(
            std::time::Instant::now() < deadline,
            "Isolated sample did not complete"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    named::<gtk::Button>(&condition, "rule-condition-apply-0").emit_clicked();
    settle();
    assert_eq!(
        current(&state)[0].predicates[0].value,
        Value::String("foo.*".into())
    );
    drop(entries);
    drop(condition);

    // Every effect can be added from the combo.
    let fields = rule::catalogue(Kind::Window, hyprland_editor_core::BASELINE);
    for (i, s) in fields.iter().enumerate() {
        named::<adw::ComboRow>(&win, "rule-add-effect").set_selected(i as u32 + 1);
        settle();
        assert_eq!(
            current(&state)[0].effects.get(i).map(|e| e.key.as_str()),
            Some(s.lua_key.as_str()),
            "{} {}",
            s.id,
            feedback(&win)
        );
    }
    named::<adw::ComboRow>(&win, "rule-enabled").set_selected(2);
    settle();
    assert_eq!(current(&state)[0].enabled, Some(false));
    assert!(named::<adw::ActionRow>(&win, "rule-row-0")
        .subtitle()
        .unwrap()
        .contains("Disabled"));
    // A number effect takes the whole i64 range; invalid text is refused and kept.
    let at = fields
        .iter()
        .position(|s| s.lua_key == "border_size")
        .unwrap();
    let row: adw::ExpanderRow = named(&win, &format!("rule-effect-{at}"));
    let entry = within::<gtk::Entry>(&row).remove(0);
    entry.set_text("9223372036854775807");
    named::<gtk::Button>(&row, &format!("rule-effect-apply-{at}")).emit_clicked();
    settle();
    assert_eq!(
        current(&state)[0].effects[at].value,
        EffectValue::Literal(Value::Int(i64::MAX))
    );
    let row: adw::ExpanderRow = named(&win, &format!("rule-effect-{at}"));
    let entry = within::<gtk::Entry>(&row).remove(0);
    entry.set_text("invalid");
    let before = current(&state);
    named::<gtk::Button>(&row, &format!("rule-effect-apply-{at}")).emit_clicked();
    settle();
    assert!(!feedback(&win).is_empty());
    assert_eq!(current(&state), before);
    assert_eq!(entry.text(), "invalid");
    entry.set_text("9223372036854775807");
    drop(entry);
    drop(row);
    // Effects move and go away by position.
    tip(
        &named::<adw::ExpanderRow>(&win, "rule-effect-1"),
        "Apply earlier",
    )
    .emit_clicked();
    settle();
    assert_eq!(current(&state)[0].effects[0].key, fields[1].lua_key);
    named::<gtk::Button>(&win, "rule-undo").emit_clicked();
    settle();
    assert_eq!(current(&state)[0].effects[0].key, fields[0].lua_key);

    let first: adw::ActionRow = named(&win, "rule-row-0");
    tip(&first, "Duplicate").emit_clicked();
    settle();
    assert_eq!(current(&state)[1].name.as_deref(), Some("test copy 1"));
    assert!(named::<adw::ActionRow>(&win, "rule-row-1").has_css_class("selected-rule"));
    tip(&named::<adw::ActionRow>(&win, "rule-row-1"), "Remove").emit_clicked();
    settle();
    assert_eq!(current(&state).len(), 1);
    drop(first);
    activate(&win, "rule-order-effects");
    assert_eq!(current(&state).len(), fields.len());
    assert!(current(&state)
        .iter()
        .all(|r| r.effects.len() == 1 && r.enabled == Some(false)));
    named::<gtk::Button>(&win, "rule-undo").emit_clicked();
    settle();
    assert_eq!(current(&state).len(), 1);
    activate(&win, "rule-add-layer");
    assert_eq!(current(&state)[1].kind, Kind::Layer);
    let layer_fields = rule::catalogue(Kind::Layer, hyprland_editor_core::BASELINE);
    for (i, s) in layer_fields.iter().enumerate() {
        named::<adw::ComboRow>(&win, "rule-add-effect").set_selected(i as u32 + 1);
        settle();
        assert!(
            current(&state)[1]
                .effects
                .iter()
                .any(|e| e.key == s.lua_key),
            "{} {}",
            s.id,
            feedback(&win)
        );
    }
    let exported = state.borrow().export_lua().unwrap();
    let parsed = hyprland_editor_core::lua::parse(
        &exported,
        hyprland_editor_core::BASELINE,
        &hyprland_editor_core::catalogue(),
    )
    .unwrap();
    assert!(!parsed.opaque_effects, "{:?}", parsed.diagnostics);
    assert!(rule::same_declarations(&current(&state), &parsed.rules));
    // Narrow windows still fit.
    win.set_default_size(360, 760);
    settle();
    let (min, _, _, _) = win
        .content()
        .unwrap()
        .measure(gtk::Orientation::Horizontal, -1);
    assert!(min <= 350, "the editor requires {min}px");
    let weak = named::<gtk::Widget>(&win, "rule-details").downgrade();
    win.destroy();
    drop(win);
    settle();
    assert!(
        weak.upgrade().is_none(),
        "Rule controls leaked after closing"
    );

    // Imported text/number geometry and false conditions survive an untouched commit.
    let source = "hl.window_rule{name='kept',match={class=true,float='off'},move={9223372036854775807,'monitor_h - window_h'},border_color='0xFF000000 45deg 0xFFFFFFFF 90deg'}";
    let rules = hyprland_editor_core::lua::parse(
        source,
        hyprland_editor_core::BASELINE,
        &hyprland_editor_core::catalogue(),
    )
    .unwrap()
    .rules;
    state.borrow_mut().replace_rules(rules.clone()).unwrap();
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let noop: Rc<dyn Fn()> = Rc::new(|| {});
    let commit = details(&panel, &state, &rules[0], &status, &label(""), &noop, &noop);
    commit().unwrap();
    assert_eq!(current(&state), rules);
    drop(commit);
    drop(panel);

    // Every current-only effect form builds and commits untouched.
    let state = super::initial_state();
    let version = hyprland_editor_core::AUDITED_MAIN;
    state.borrow_mut().draft.version = version.into();
    let fields = rule::catalogue(Kind::Window, version);
    let mut all = Rule::new("rule-0", Kind::Window);
    all.effects = fields
        .iter()
        .map(|s| Effect {
            key: s.lua_key.clone(),
            value: default_effect(s, false, version).unwrap(),
        })
        .collect();
    state.borrow_mut().replace_rules(vec![all.clone()]).unwrap();
    let win = show(parent, &state, &status);
    settle();
    for i in 0..fields.len() {
        let _: adw::ExpanderRow = named(&win, &format!("rule-effect-{i}"));
    }
    named::<gtk::Button>(&win, "rule-effect-apply-0").emit_clicked();
    settle();
    assert_eq!(current(&state), vec![all], "{}", feedback(&win));
    for key in ["move", "opacity", "border_color"] {
        let at = fields.iter().position(|s| s.lua_key == key).unwrap();
        named::<adw::ExpanderRow>(&win, &format!("rule-effect-{at}")).set_expanded(true);
    }
    settle();
    super::test_support::capture(&win, ".rules.png");
    win.destroy();
    drop(win);
    settle();
}
