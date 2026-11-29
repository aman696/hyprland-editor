//! Focused private workspace rule editor. No workspace or empty hook is activated.
use super::{label, selector_forms, Shared};
use adw::prelude::*;
use hyprland_editor_core::{
    workspace_rule::{self, Rule},
    Setting, Value,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
mod options;
type Getter = Rc<dyn Fn() -> Result<(), String>>;
fn current(state: &Shared) -> Vec<Rule> {
    let s = state.borrow();
    s.workspace_rules
        .get(&s.draft.version)
        .cloned()
        .unwrap_or_default()
}
fn unique(rules: &[Rule]) -> String {
    (0..)
        .map(|n| format!("workspace-{n}"))
        .find(|id| rules.iter().all(|r| r.id != *id))
        .unwrap()
}
/// The list title of a rule: its selector, or "All Workspaces".
fn title(rule: &Rule) -> String {
    if rule.selector.is_empty() {
        "All Workspaces".into()
    } else {
        format!("Workspace {}", rule.selector)
    }
}

/// What a rule sets, for its list row.
fn summary(rule: &Rule) -> String {
    let mut parts: Vec<String> = Vec::new();
    if rule.legacy {
        parts.push("Imported".into());
    }
    if !rule.is_enabled() {
        parts.push("Disabled".into());
    }
    let fields: Vec<String> = rule
        .fields
        .iter()
        .map(|(k, v)| {
            format!(
                "{} {}",
                super::presentation::setting_name(k).to_lowercase(),
                super::presentation::value_text(v)
            )
        })
        .collect();
    if fields.is_empty() && rule.layout_options.is_empty() {
        parts.push("Changes nothing yet".into());
    } else {
        parts.extend(fields);
    }
    if !rule.layout_options.is_empty() {
        parts.push(format!("{} layout options", rule.layout_options.len()));
    }
    parts.join(" · ")
}

/// Change the rule `id` in the draft (with undo).
fn update(
    state: &Shared,
    status: &gtk::Label,
    id: &str,
    f: impl FnOnce(&mut Rule),
) -> Result<(), String> {
    let mut rules = current(state);
    let rule = rules
        .iter_mut()
        .find(|r| r.id == id)
        .ok_or("Workspace rule was removed")?;
    f(rule);
    state.borrow_mut().replace_workspaces(rules)?;
    super::summary(state, status);
    Ok(())
}

const LAYOUTS: [&str; 4] = ["dwindle", "master", "scrolling", "monocle"];

/// The page for one rule: which workspaces, enabled, one row per field (each
/// change goes into the draft at once), and layout options. Returns what
/// applies the selection and layout option forms, which have no change signal.
fn details(
    host: &gtk::Box,
    state: &Shared,
    rule: &Rule,
    status: &gtk::Label,
    feedback: &gtk::Label,
    changed: &Rc<dyn Fn()>,
) -> Getter {
    let version = state.borrow().draft.version.clone();
    let id = rule.id.clone();
    let page = adw::PreferencesGroup::builder().title(title(rule)).build();
    page.set_widget_name("workspace-details");
    if rule.legacy {
        page.set_description(Some(
            "Imported .conf rule. Review Source Copy includes these edits; commands are stored as text.",
        ));
    }
    host.append(&page);
    let report = {
        let feedback = feedback.clone();
        move |r: Result<(), String>| match r {
            Ok(()) => feedback.set_text(""),
            Err(e) => feedback.set_text(&e),
        }
    };

    // Which workspaces: the selector form, applied with its button.
    let which = adw::ExpanderRow::builder()
        .title("Which Workspaces")
        .subtitle(if rule.selector.is_empty() {
            "All workspaces".to_owned()
        } else {
            rule.selector.clone()
        })
        .build();
    which.set_widget_name("workspace-selection");
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    for m in [8, 12] {
        body.set_margin_top(m);
        body.set_margin_bottom(m);
    }
    body.set_margin_start(12);
    body.set_margin_end(12);
    let selector = selector_forms::workspace(&body, &rule.selector, &version);
    let apply_selector = gtk::Button::with_label("Apply Selection");
    apply_selector.set_widget_name("workspace-selector-apply");
    apply_selector.set_halign(gtk::Align::End);
    apply_selector.add_css_class("suggested-action");
    body.append(&apply_selector);
    which.add_row(&body);
    page.add(&which);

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
        .visible(!rule.legacy)
        .build();
    enabled.set_widget_name("workspace-enabled");
    {
        let (state, status, id, report, changed) = (
            state.clone(),
            status.clone(),
            id.clone(),
            report.clone(),
            changed.clone(),
        );
        enabled.connect_selected_notify(move |r| {
            let value = match r.selected() {
                0 => None,
                1 => Some(true),
                _ => Some(false),
            };
            report(update(&state, &status, &id, |rule| rule.enabled = value));
            changed();
        });
    }
    page.add(&enabled);

    // One row per field. A reset removes the field, so the workspace follows
    // your settings again.
    let fields = adw::PreferencesGroup::builder()
        .title("What This Rule Sets")
        .description("Only fields you change are written; the rest follow your settings.")
        .build();
    fields.set_widget_name("workspace-fields");
    host.append(&fields);
    for setting in workspace_rule::catalogue(&version)
        .into_iter()
        .filter(|s| !rule.legacy || s.lua_key != "float_gaps")
    {
        let key = setting.lua_key.clone();
        let is_set: Rc<dyn Fn() -> bool> = {
            let (state, id, key) = (state.clone(), id.clone(), key.clone());
            Rc::new(move || {
                current(&state)
                    .iter()
                    .find(|r| r.id == id)
                    .is_some_and(|r| r.fields.contains_key(&key))
            })
        };
        let apply: Rc<dyn Fn(Option<Value>)> = {
            let (state, status, id, key, setting, report, changed) = (
                state.clone(),
                status.clone(),
                id.clone(),
                key.clone(),
                setting.clone(),
                report.clone(),
                changed.clone(),
            );
            Rc::new(move |value: Option<Value>| {
                if let Some(v) = &value {
                    if let Err(e) = setting.validate(v) {
                        report(Err(e));
                        return;
                    }
                }
                let reset = value.is_none();
                report(update(&state, &status, &id, |rule| match value {
                    Some(v) => {
                        rule.fields.insert(key.clone(), v);
                    }
                    None => {
                        rule.fields.remove(&key);
                    }
                }));
                // The list row's summary changes; a reset also redraws the
                // control with the value the workspace falls back to.
                if reset {
                    let changed = changed.clone();
                    gtk::glib::idle_add_local_once(move || changed());
                } else {
                    changed();
                }
            })
        };
        // Unset, a field follows the general setting of the same name.
        let general = {
            let s = state.borrow();
            let id = format!("general:{key}");
            s.draft.values.get(&id).cloned().or_else(|| {
                s.catalogue
                    .iter()
                    .find(|c| c.version == version && c.id == id)
                    .and_then(Setting::known_default)
            })
        };
        let value = rule
            .fields
            .get(&key)
            .cloned()
            .or(general)
            .or_else(|| setting.known_default());
        let name = super::presentation::setting_name(&key);
        let help = if key == "on_created_empty" {
            "Stored as text; never run while editing or previewing".to_owned()
        } else {
            super::pages::short_help(&setting)
        };
        let subtitle_for = move |set: bool| -> String {
            match (set, help.is_empty()) {
                (true, _) => help.clone(),
                (false, true) => "Not set: follows your settings".to_owned(),
                (false, false) => format!("Not set: follows your settings. {help}"),
            }
        };
        let subtitle = subtitle_for(rule.fields.contains_key(&key));
        // The row, once built, so a change can update its subtitle.
        let built: Rc<RefCell<Option<gtk::glib::WeakRef<gtk::Widget>>>> = Rc::default();
        let apply: Rc<dyn Fn(Option<Value>)> = {
            let (apply, built, is_set) = (apply.clone(), built.clone(), is_set.clone());
            Rc::new(move |value| {
                apply(value);
                let Some(row) = built.borrow().as_ref().and_then(|w| w.upgrade()) else {
                    return;
                };
                let text = subtitle_for(is_set());
                if let Some(r) = row.downcast_ref::<adw::ActionRow>() {
                    r.set_subtitle(&text);
                } else if let Some(r) = row.downcast_ref::<adw::ExpanderRow>() {
                    r.set_subtitle(&text);
                }
            })
        };
        let row: gtk::Widget = if key == "layout" {
            let current_layout = match &value {
                Some(Value::String(l)) => l.clone(),
                _ => String::new(),
            };
            let mut names: Vec<String> = LAYOUTS.iter().map(|l| (*l).to_owned()).collect();
            if !current_layout.is_empty() && !names.contains(&current_layout) {
                names.push(current_layout.clone());
            }
            let refs: Vec<&str> = names.iter().map(String::as_str).collect();
            let combo = adw::ComboRow::builder()
                .title(&name)
                .subtitle(&subtitle)
                .model(&gtk::StringList::new(&refs))
                .build();
            combo.set_selected(
                names
                    .iter()
                    .position(|n| *n == current_layout)
                    .map_or(gtk::INVALID_LIST_POSITION, |i| i as u32),
            );
            let reset = gtk::Button::builder()
                .icon_name("edit-undo-symbolic")
                .tooltip_text("Follow your settings (remove from this rule)")
                .valign(gtk::Align::Center)
                .visible(is_set())
                .build();
            reset.add_css_class("flat");
            combo.add_suffix(&reset);
            {
                let apply = apply.clone();
                reset.connect_clicked(move |_| apply(None));
            }
            combo.connect_selected_notify(move |c| {
                if let Some(n) = names.get(c.selected() as usize) {
                    apply(Some(Value::String(n.clone())));
                }
            });
            combo.upcast()
        } else {
            super::pages::control_row(
                &setting,
                &name,
                &subtitle,
                value,
                "Follow your settings (remove from this rule)",
                is_set,
                apply,
            )
        };
        row.set_widget_name(&format!("workspace-field-{key}"));
        *built.borrow_mut() = Some(row.downgrade());
        fields.add(&row);
    }

    // Layout options: free-form keys, applied with their button.
    let layout = adw::PreferencesGroup::new();
    host.append(&layout);
    let options_row = adw::ExpanderRow::builder()
        .title("Layout Options")
        .subtitle(format!("{} set", rule.layout_options.len()))
        .build();
    let opts = gtk::Box::new(gtk::Orientation::Vertical, 8);
    for m in [8, 12] {
        opts.set_margin_top(m);
        opts.set_margin_bottom(m);
    }
    opts.set_margin_start(12);
    opts.set_margin_end(12);
    let get_options = options::form(&opts, &rule.layout_options, rule.legacy);
    let apply_options = gtk::Button::with_label("Apply Options");
    apply_options.set_widget_name("workspace-options-apply");
    apply_options.set_halign(gtk::Align::End);
    apply_options.add_css_class("suggested-action");
    opts.append(&apply_options);
    options_row.add_row(&opts);
    layout.add(&options_row);

    // The two forms without change signals: applied by their buttons, and
    // before switching rules or closing.
    let commit: Getter = {
        let (state, status, id) = (state.clone(), status.clone(), id.clone());
        Rc::new(move || {
            let selector = selector()?;
            let options = get_options()?;
            update(&state, &status, &id, |rule| {
                rule.selector = selector;
                rule.layout_options = options;
            })
        })
    };
    for button in [&apply_selector, &apply_options] {
        let (commit, report, changed) = (commit.clone(), report.clone(), changed.clone());
        button.connect_clicked(move |_| {
            let result = commit();
            let ok = result.is_ok();
            report(result);
            if ok {
                let changed = changed.clone();
                gtk::glib::idle_add_local_once(move || changed());
            }
        });
    }
    commit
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

pub(super) fn show(
    parent: &impl IsA<gtk::Window>,
    state: &Shared,
    status: &gtk::Label,
) -> adw::Window {
    let (win, root, content) = super::controls::editor_window(parent, "Workspace Rules", 700);
    let intro = label("Rules that change some workspaces: their gaps, borders, layout or where they open. Pick a rule to edit it; changes go into your draft at once.");
    intro.add_css_class("dim-label");
    content.append(&intro);
    let list = adw::PreferencesGroup::builder()
        .title("Workspace Rules")
        .build();
    list.set_widget_name("workspace-rules");
    let undo = icon("edit-undo-symbolic", "Undo the last change", true);
    undo.set_widget_name("workspace-undo");
    list.set_header_suffix(Some(&undo));
    content.append(&list);
    let host = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.append(&host);
    let feedback = label("");
    feedback.set_widget_name("workspace-feedback");
    feedback.add_css_class("error");
    content.append(&feedback);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let check = gtk::Button::with_label("Check Rule Order");
    check.set_widget_name("workspace-check");
    actions.append(&check);
    let save = gtk::Button::with_label("Save Draft");
    save.set_visible(
        parent
            .upcast_ref::<gtk::Window>()
            .is::<adw::ApplicationWindow>(),
    );
    actions.append(&save);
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
        move || match commit.borrow().as_ref() {
            Some(commit) => commit(),
            None => Ok(()),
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
                        0 => {
                            let mut r = Rule::new(&unique(&rules));
                            r.legacy = state
                                .borrow()
                                .legacy_sources
                                .contains_key(&state.borrow().draft.version);
                            r.selector = (rules.len() + 1).to_string();
                            rules.push(r);
                            rules.len() - 1
                        }
                        1 if index < rules.len() => {
                            let mut r = rules[index].clone();
                            r.id = unique(&rules);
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
                    let result = state.borrow_mut().replace_workspaces(rules);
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
                    .title(title(rule))
                    .subtitle(summary(rule))
                    .activatable(true)
                    .build();
                row.set_widget_name(&format!("workspace-rule-{i}"));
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
            let add = adw::ActionRow::builder()
                .title("Add Workspace Rule")
                .activatable(true)
                .build();
            add.set_widget_name("workspace-add");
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
            *commit.borrow_mut() = rules
                .get(selected.get())
                .map(|r| details(&host, &state, r, &status, &feedback, &only_list));
            if rules.is_empty() {
                let empty = label("No workspace rules yet. Add one to give some workspaces their own gaps, borders or layout.");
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
            let messages = workspace_rule::findings(&current(&state));
            feedback.set_text(&if messages.is_empty() {
                "No order problems found. How rules match on your monitors is only checked live."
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
    fn named<T: IsA<gtk::Widget>>(win: &impl IsA<gtk::Widget>, name: &str) -> T {
        descendants(win.upcast_ref())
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
    let state = super::initial_state();
    let status = label("");
    let win = show(parent, &state, &status);
    assert!(descendants(win.upcast_ref())
        .iter()
        .all(|w| !w.widget_name().starts_with("workspace-field-")));
    named::<adw::ActionRow>(&win, "workspace-add").emit_by_name::<()>("activated", &[]);
    settle();
    assert_eq!(current(&state).len(), 1);
    assert!(state.borrow().dirty());
    let gaps: adw::SpinRow = named(&win, "workspace-field-gaps_in");
    assert!(gaps.subtitle().unwrap().starts_with("Not set"));
    // Every field is a row that changes the draft at once.
    let fields = workspace_rule::catalogue(&state.borrow().draft.version);
    for s in &fields {
        let row: gtk::Widget = named(&win, &format!("workspace-field-{}", s.lua_key));
        if let Ok(r) = row.clone().downcast::<adw::SwitchRow>() {
            r.set_active(!r.is_active());
        } else if let Ok(r) = row.clone().downcast::<adw::SpinRow>() {
            r.set_value(r.value() + 2.);
        } else if let Ok(r) = row.clone().downcast::<adw::ComboRow>() {
            r.set_selected(1);
        } else if let Ok(r) = row.clone().downcast::<adw::EntryRow>() {
            r.set_text("kitty");
            r.emit_by_name::<()>("apply", &[]);
        } else if let Ok(r) = row.clone().downcast::<adw::ExpanderRow>() {
            descendants(r.upcast_ref())
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.label().as_deref() == Some("Apply"))
                .unwrap()
                .emit_clicked();
        } else {
            panic!("{}: unexpected row {}", s.id, row.type_().name());
        }
        assert!(
            current(&state)[0].fields.contains_key(&s.lua_key),
            "{} {}",
            s.id,
            named::<gtk::Label>(&win, "workspace-feedback").text()
        );
    }
    assert!(!gaps.subtitle().unwrap().starts_with("Not set"));
    settle();
    // A reset removes the field again.
    let border: gtk::Widget = named(&win, "workspace-field-border_size");
    descendants(&border)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.icon_name().as_deref() == Some("edit-undo-symbolic"))
        .unwrap()
        .emit_clicked();
    assert!(!current(&state)[0].fields.contains_key("border_size"));
    settle();
    named::<adw::ComboRow>(&win, "workspace-enabled").set_selected(2);
    assert_eq!(current(&state)[0].enabled, Some(false));
    settle();
    let first: adw::ActionRow = named(&win, "workspace-rule-0");
    assert!(first.subtitle().unwrap().contains("Disabled"));
    let tip = |row: &adw::ActionRow, tip: &str| {
        descendants(row.upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.tooltip_text().as_deref() == Some(tip))
            .unwrap_or_else(|| panic!("{tip}"))
    };
    tip(&first, "Duplicate").emit_clicked();
    settle();
    assert_eq!(current(&state).len(), 2);
    let second: adw::ActionRow = named(&win, "workspace-rule-1");
    assert!(
        second.has_css_class("selected-rule"),
        "the copy is selected"
    );
    named::<gtk::Button>(&win, "workspace-undo").emit_clicked();
    assert_eq!(current(&state).len(), 1);
    let first: adw::ActionRow = named(&win, "workspace-rule-0");
    tip(&first, "Remove").emit_clicked();
    settle();
    assert!(current(&state).is_empty());
    named::<gtk::Button>(&win, "workspace-undo").emit_clicked();
    assert_eq!(current(&state).len(), 1);
    let source = state.borrow().export_lua().unwrap();
    let parsed = hyprland_editor_core::lua::parse(
        &source,
        hyprland_editor_core::BASELINE,
        &hyprland_editor_core::catalogue(),
    )
    .unwrap();
    assert!(!parsed.opaque_effects, "{:?}", parsed.diagnostics);
    assert_eq!(parsed.workspace_rules.len(), 1);
    let stored = hyprland_editor_core::workspace::Workspace::new(state.borrow().draft.clone())
        .with_workspace_rules(current(&state))
        .to_json(&hyprland_editor_core::catalogue())
        .unwrap();
    assert_eq!(
        hyprland_editor_core::workspace::Workspace::from_json(
            std::str::from_utf8(&stored).unwrap(),
            &hyprland_editor_core::catalogue()
        )
        .unwrap()
        .workspace_rules,
        current(&state)
    );
    win.destroy();
    settle();

    // Layout options keep literal types; an invalid edit stays in the form and
    // is not applied.
    let mut retained = Rule::new("retained");
    retained.selector = "name:work".into();
    retained
        .layout_options
        .insert("orientation".into(), Value::Bool(false));
    retained
        .layout_options
        .insert("direction".into(), Value::Int(7));
    retained
        .layout_options
        .insert("custom".into(), Value::Float(1.25));
    state
        .borrow_mut()
        .replace_workspaces(vec![retained.clone()])
        .unwrap();
    let win = show(parent, &state, &status);
    let apply_options: gtk::Button = named(&win, "workspace-options-apply");
    apply_options.emit_clicked();
    assert_eq!(current(&state)[0], retained);
    let option_pick: gtk::DropDown = named(&win, "workspace-option");
    let option_kind: gtk::DropDown = named(&win, "workspace-option-type");
    let option_value: gtk::Entry = named(&win, "workspace-option-value");
    option_kind.set_selected(3);
    option_value.set_text("invalid number");
    option_pick.set_selected(1);
    assert_eq!(option_pick.selected(), 0);
    assert_eq!(option_value.text(), "invalid number");
    apply_options.emit_clicked();
    assert!(!named::<gtk::Label>(&win, "workspace-feedback")
        .text()
        .is_empty());
    assert_eq!(current(&state)[0], retained);
    option_value.set_text("2.5");
    apply_options.emit_clicked();
    assert_eq!(
        current(&state)[0].layout_options["custom"],
        Value::Float(2.5)
    );
    settle();
    // Narrow windows still fit.
    win.set_default_size(360, 760);
    settle();
    let (min, _, _, _) = win
        .content()
        .unwrap()
        .measure(gtk::Orientation::Horizontal, -1);
    assert!(min <= 350, "the editor requires {min}px");
    let samples = [
        "",
        "3",
        "name:work",
        "special",
        "special:notes",
        "r[1-9] s[0] n[1] n[s:work] n[e:dev] m[DP-1] w[fpgv1-3] f[-1]",
        "unknown[opaque]",
    ];
    for version in [
        hyprland_editor_core::BASELINE,
        hyprland_editor_core::AUDITED_MAIN,
    ] {
        for text in samples {
            let panel = gtk::Box::new(gtk::Orientation::Vertical, 6);
            let get = selector_forms::workspace(&panel, text, version);
            assert_eq!(get().unwrap(), text);
            let (min, _, _, _) = panel.measure(gtk::Orientation::Horizontal, -1);
            assert!(min <= 318, "Selector {text} requires {min}px");
        }
    }
    win.set_default_size(700, 760);
    settle();
    super::test_support::capture(&win, ".workspaces.png");
    let weak = named::<gtk::Widget>(&win, "workspace-fields").downgrade();
    let option_weak = option_value.downgrade();
    drop(option_value);
    drop(option_pick);
    drop(option_kind);
    drop(apply_options);
    win.destroy();
    drop(win);
    settle();
    assert!(
        weak.upgrade().is_none(),
        "Workspace controls leaked after closure"
    );
    assert!(
        option_weak.upgrade().is_none(),
        "Layout option controls leaked after closure"
    );
}
