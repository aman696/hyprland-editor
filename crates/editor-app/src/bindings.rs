//! Focused bindings/submaps editor; actions are data and are never dispatched by the editor.
use super::{bind_forms, label, Shared};
use adw::prelude::*;
use hyprland_editor_core::{
    action::{self, Action},
    binding::{self, Bind, DeviceFilter, Draft, Submap},
    AUDITED_MAIN,
};
use std::{cell::RefCell, rc::Rc};
type Submit = Rc<dyn Fn() -> Result<(), String>>;
type ActionGetter = Box<dyn Fn() -> Result<Action, String>>;
pub(super) fn action_name(name: &str) -> String {
    match name {
        "exec_cmd" => "Run Command".into(),
        "exec_raw" => "Run Raw Command".into(),
        "no_op" => "Do Nothing".into(),
        "submap" => "Switch Submap".into(),
        _ => super::presentation::setting_name(name),
    }
}
fn current(state: &Shared) -> Draft {
    let s = state.borrow();
    s.bindings
        .get(&s.draft.version)
        .cloned()
        .unwrap_or_default()
}
fn unique(draft: &Draft, prefix: &str) -> String {
    (0..)
        .map(|n| format!("{prefix}-{n}"))
        .find(|id| !draft.order.contains(id))
        .unwrap()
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
    parent: &impl IsA<gtk::Window>,
    state: &Shared,
    status: &gtk::Label,
) -> adw::Window {
    let legacy = {
        let s = state.borrow();
        s.legacy_sources.contains_key(&s.draft.version)
    };
    if legacy {
        return super::legacy_binding_editor::show(parent, state, status);
    }
    show_lua(parent, state, status)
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

/// An "Apply" button for a form without change signals.
fn apply_button(text: &str, name: &str) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.set_widget_name(name);
    b.set_halign(gtk::Align::End);
    b.add_css_class("suggested-action");
    b
}

/// One line about what a bind does, for its list row.
fn bind_summary(bind: &Bind, draft: &Draft) -> String {
    let mut parts: Vec<String> = bind
        .actions
        .iter()
        .map(|a| action_name(&a.constructor))
        .collect();
    if parts.is_empty() {
        parts.push("No action".into());
    }
    if let Some(map) = bind
        .submap
        .as_deref()
        .and_then(|id| draft.submaps.iter().find(|m| m.id == id))
    {
        parts.push(format!("in {}", map.name));
    }
    if let Some(d) = &bind.description {
        parts.insert(0, d.clone());
    }
    parts.join(" · ")
}

/// Scope choices: Global, then every submap.
fn scope_choices(draft: &Draft) -> (Vec<Option<String>>, Vec<String>) {
    let mut ids = vec![None];
    let mut names = vec!["Global".to_string()];
    for m in &draft.submaps {
        ids.push(Some(m.id.clone()));
        names.push(m.name.clone());
    }
    (ids, names)
}

type Report = Rc<dyn Fn(Result<(), String>)>;

/// Change the draft and report; `true` when it was accepted.
fn change(
    state: &Shared,
    status: &gtk::Label,
    report: &Report,
    f: impl FnOnce(&mut Draft) -> Result<(), String>,
) -> bool {
    let mut draft = current(state);
    if let Err(e) = f(&mut draft) {
        report(Err(e));
        return false;
    }
    let result = state.borrow_mut().replace_bindings(draft);
    let ok = result.is_ok();
    if ok {
        super::summary(state, status);
    }
    report(result);
    ok
}

pub(super) fn show_lua(
    parent: &impl IsA<gtk::Window>,
    state: &Shared,
    status: &gtk::Label,
) -> adw::Window {
    let (win, root, content) = super::controls::editor_window(parent, "Shortcuts", 780);
    let intro = label("Your shortcuts and submaps. Pick one to edit it; changes go into your draft at once. Nothing runs while you edit.");
    intro.add_css_class("dim-label");
    content.append(&intro);
    let list = adw::PreferencesGroup::builder()
        .title("Shortcuts and Submaps")
        .build();
    list.set_widget_name("binding-list");
    let undo = icon("edit-undo-symbolic", "Undo the last change", true);
    undo.set_widget_name("binding-undo");
    list.set_header_suffix(Some(&undo));
    content.append(&list);
    let host = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.append(&host);
    let feedback = label("");
    feedback.set_widget_name("binding-feedback");
    content.append(&feedback);
    // Wraps onto more lines in a narrow window.
    let actions_row = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .column_spacing(6)
        .row_spacing(6)
        .max_children_per_line(3)
        .homogeneous(false)
        .halign(gtk::Align::Start)
        .build();
    let check = gtk::Button::with_label("Check for Conflicts");
    let review = gtk::Button::with_label("Review Lua");
    let save = gtk::Button::with_label("Save Draft");
    save.set_visible(
        parent
            .upcast_ref::<gtk::Window>()
            .is::<adw::ApplicationWindow>(),
    );
    for b in [&check, &review, &save] {
        actions_row.insert(b, -1);
    }
    content.append(&actions_row);
    root.append(
        &gtk::ScrolledWindow::builder()
            .child(
                &adw::Clamp::builder()
                    .maximum_size(820)
                    .child(&content)
                    .build(),
            )
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build(),
    );
    win.set_content(Some(&root));

    let report: Report = {
        let feedback = feedback.clone();
        Rc::new(move |r| match r {
            Ok(()) => feedback.set_text(""),
            Err(e) => feedback.set_text(&e),
        })
    };
    let selected = Rc::new(RefCell::new(None::<String>));
    let pending = Rc::new(RefCell::new(None::<Submit>));
    let flush: Submit = {
        let pending = pending.clone();
        Rc::new(move || match pending.borrow().as_ref() {
            Some(p) => p(),
            None => Ok(()),
        })
    };
    let rows: Rc<RefCell<Vec<gtk::Widget>>> = Rc::default();
    type Fill = Rc<RefCell<Option<Rc<dyn Fn(bool)>>>>;
    let cell: Fill = Rc::default();
    let again: Rc<dyn Fn(bool)> = {
        let cell = cell.clone();
        Rc::new(move |all| {
            if let Some(f) = cell.borrow().clone() {
                f(all)
            }
        })
    };
    let fill: Rc<dyn Fn(bool)> = {
        let (state, status, report, list, host, selected, pending, rows, again, flush) = (
            state.clone(),
            status.clone(),
            report.clone(),
            list.clone(),
            host.clone(),
            selected.clone(),
            pending.clone(),
            rows.clone(),
            again.clone(),
            flush.clone(),
        );
        Rc::new(move |all| {
            for row in rows.borrow_mut().drain(..) {
                list.remove(&row);
            }
            let draft = current(&state);
            {
                let mut sel = selected.borrow_mut();
                if !sel.as_ref().is_some_and(|id| draft.order.contains(id)) {
                    *sel = draft.order.first().cloned();
                }
            }
            let chosen = selected.borrow().clone();
            let len = draft.order.len();
            // Reorder, duplicate or remove the entry at `index`, then select `next`.
            let op = {
                let (state, status, report, selected, again, flush) = (
                    state.clone(),
                    status.clone(),
                    report.clone(),
                    selected.clone(),
                    again.clone(),
                    flush.clone(),
                );
                Rc::new(move |op: u8, index: usize| {
                    if op != 2 {
                        if let Err(e) = flush() {
                            report(Err(e));
                            return;
                        }
                    }
                    let version = state.borrow().draft.version.clone();
                    let mut next = None;
                    let ok = change(&state, &status, &report, |draft| {
                        let id = draft.order.get(index).cloned();
                        match op {
                            0 => {
                                let id = unique(draft, "bind");
                                let action = Action::new(action::find("no_op", &version).unwrap());
                                draft.binds.push(Bind {
                                    id: id.clone(),
                                    chord: binding::Chord::parse("SUPER + Q"),
                                    actions: vec![action],
                                    flags: Default::default(),
                                    description: None,
                                    description_alias: false,
                                    device: None,
                                    submap: None,
                                });
                                draft.order.push(id.clone());
                                next = Some(id);
                            }
                            1 => {
                                let id = unique(draft, "map");
                                let name = (0..)
                                    .map(|n| format!("submap-{n}"))
                                    .find(|name| draft.submaps.iter().all(|m| m.name != *name))
                                    .unwrap();
                                draft.submaps.push(Submap {
                                    id: id.clone(),
                                    name,
                                    parent: None,
                                    reset: None,
                                });
                                draft.order.push(id.clone());
                                next = Some(id);
                            }
                            2 => {
                                let id = id.ok_or("Nothing to remove")?;
                                if draft.binds.iter().any(|b| b.submap.as_deref() == Some(&id))
                                    || draft
                                        .submaps
                                        .iter()
                                        .any(|m| m.parent.as_deref() == Some(&id))
                                {
                                    return Err("Move or remove this submap's shortcuts and submaps first; they are not discarded with it.".into());
                                }
                                draft.binds.retain(|b| b.id != id);
                                draft.submaps.retain(|m| m.id != id);
                                draft.order.retain(|i| *i != id);
                                next = draft
                                    .order
                                    .get(index.min(draft.order.len().saturating_sub(1)))
                                    .cloned();
                            }
                            3 if index > 0 => {
                                draft.order.swap(index, index - 1);
                                next = id;
                            }
                            4 if index + 1 < draft.order.len() => {
                                draft.order.swap(index, index + 1);
                                next = id;
                            }
                            5 => {
                                let id = id.ok_or("Nothing to duplicate")?;
                                if let Some(b) = draft.binds.iter().find(|b| b.id == id) {
                                    let mut b = b.clone();
                                    b.id = unique(draft, "bind");
                                    next = Some(b.id.clone());
                                    let at = draft
                                        .order
                                        .iter()
                                        .position(|i| *i == id)
                                        .map_or(draft.order.len(), |p| p + 1);
                                    draft.order.insert(at, b.id.clone());
                                    draft.binds.push(b);
                                } else {
                                    next = Some(draft.duplicate_submap(&id, &version)?);
                                }
                            }
                            _ => return Err(String::new()),
                        }
                        Ok(())
                    });
                    if ok {
                        if next.is_some() {
                            *selected.borrow_mut() = next;
                        }
                        let again = again.clone();
                        gtk::glib::idle_add_local_once(move || again(true));
                    }
                })
            };
            for (i, id) in draft.order.iter().enumerate() {
                let (title, subtitle) = if let Some(b) = draft.binds.iter().find(|b| b.id == *id) {
                    (b.chord.text(), bind_summary(b, &draft))
                } else if let Some(m) = draft.submaps.iter().find(|m| m.id == *id) {
                    let count = draft
                        .binds
                        .iter()
                        .filter(|b| b.submap.as_deref() == Some(id))
                        .count();
                    (
                        format!("Submap {}", m.name),
                        format!("{count} shortcut{}", if count == 1 { "" } else { "s" }),
                    )
                } else {
                    continue;
                };
                let row = adw::ActionRow::builder()
                    .title(gtk::glib::markup_escape_text(&title))
                    .subtitle(gtk::glib::markup_escape_text(&subtitle))
                    .activatable(true)
                    .build();
                row.set_widget_name(&format!("binding-row-{i}"));
                let is_chosen = chosen.as_deref() == Some(id.as_str());
                let mark = gtk::Image::from_icon_name("object-select-symbolic");
                mark.set_opacity(if is_chosen { 1. } else { 0. });
                row.add_prefix(&mark);
                if is_chosen {
                    row.add_css_class("selected-rule");
                }
                for (code, name, tip, enabled) in [
                    (3u8, "go-up-symbolic", "Move up", i > 0),
                    (4, "go-down-symbolic", "Move down", i + 1 < len),
                    (5, "edit-copy-symbolic", "Duplicate", true),
                    (2, "user-trash-symbolic", "Remove", true),
                ] {
                    let b = icon(name, tip, enabled);
                    let op = op.clone();
                    b.connect_clicked(move |_| op(code, i));
                    row.add_suffix(&b);
                }
                {
                    let (selected, report, again, flush, id) = (
                        selected.clone(),
                        report.clone(),
                        again.clone(),
                        flush.clone(),
                        id.clone(),
                    );
                    row.connect_activated(move |_| {
                        if selected.borrow().as_deref() == Some(id.as_str()) {
                            return;
                        }
                        if let Err(e) = flush() {
                            report(Err(format!("Fix or apply the current shortcut first: {e}")));
                            return;
                        }
                        *selected.borrow_mut() = Some(id.clone());
                        let again = again.clone();
                        gtk::glib::idle_add_local_once(move || again(true));
                    });
                }
                list.add(&row);
                rows.borrow_mut().push(row.upcast());
            }
            for (code, title, name) in [
                (0u8, "Add Shortcut", "binding-add"),
                (1, "Add Submap", "binding-add-submap"),
            ] {
                let add = adw::ActionRow::builder()
                    .title(title)
                    .activatable(true)
                    .build();
                add.set_widget_name(name);
                add.add_prefix(&gtk::Image::from_icon_name("list-add-symbolic"));
                let op = op.clone();
                add.connect_activated(move |_| op(code, 0));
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
            let whole: Rc<dyn Fn()> = {
                let again = again.clone();
                Rc::new(move || {
                    let again = again.clone();
                    gtk::glib::idle_add_local_once(move || again(true));
                })
            };
            *pending.borrow_mut() = None;
            let Some(id) = chosen else {
                let empty = label("No shortcuts yet. Add one to begin.");
                empty.add_css_class("dim-label");
                host.append(&empty);
                return;
            };
            let ctx = Ctx {
                state: state.clone(),
                status: status.clone(),
                report: report.clone(),
                list_changed: only_list,
                rebuild: whole,
            };
            if let Some(bind) = draft.binds.iter().find(|b| b.id == id) {
                *pending.borrow_mut() = Some(edit_bind(&host, &ctx, bind));
            } else if let Some(map) = draft.submaps.iter().find(|m| m.id == id) {
                *pending.borrow_mut() = Some(edit_map(&host, &ctx, map));
            }
        })
    };
    *cell.borrow_mut() = Some(fill.clone());
    {
        let (state, status, again) = (state.clone(), status.clone(), again.clone());
        undo.connect_clicked(move |_| {
            state.borrow_mut().undo_last();
            super::summary(&state, &status);
            again(true);
        });
    }
    {
        let (state, report, flush) = (state.clone(), report.clone(), flush.clone());
        let feedback = feedback.clone();
        check.connect_clicked(move |_| {
            if let Err(e) = flush() {
                report(Err(e));
                return;
            }
            let findings = current(&state).findings();
            feedback.set_text(&if findings.is_empty() {
                "No conflicts found in the draft. How keys reach programs is only checked live."
                    .into()
            } else {
                format!("Found in the draft (up to 256):\n{}", findings.join("\n"))
            });
        });
    }
    {
        let (flush, report) = (flush.clone(), report.clone());
        let parent = parent.downgrade();
        save.connect_clicked(move |_| {
            if let Err(e) = flush() {
                report(Err(e));
                return;
            }
            if let Some(parent) = parent.upgrade() {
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
    {
        let (state, flush, report) = (state.clone(), flush.clone(), report.clone());
        let win_c = win.downgrade();
        review.connect_clicked(move |_| {
            if let Err(e) = flush() {
                report(Err(e));
                return;
            }
            let mut lua_draft = current(&state);
            lua_draft.legacy = None;
            let Ok(text) = lua_draft.export_lua(&state.borrow().draft.version) else {
                return;
            };
            let Some(parent) = win_c.upgrade() else {
                return;
            };
            let review = adw::Window::builder()
                .title("Review Shortcuts Lua")
                .transient_for(&parent)
                .modal(true)
                .default_width(720)
                .default_height(560)
                .build();
            let box_ = gtk::Box::new(gtk::Orientation::Vertical, 12);
            box_.append(&label(
                "A fragment with only your shortcuts. It is not a full configuration.",
            ));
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
            let copy = gtk::Button::with_label("Copy");
            box_.append(&copy);
            let w = review.downgrade();
            copy.connect_clicked(move |_| {
                if let Some(w) = w.upgrade() {
                    w.clipboard().set_text(&text);
                }
            });
            review.set_content(Some(&super::controls::titled(&box_)));
            review.present();
        });
    }
    {
        let (cell, pending) = (cell.clone(), pending.clone());
        win.connect_destroy(move |_| {
            cell.borrow_mut().take();
            pending.borrow_mut().take();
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

/// What a detail page needs from the editor.
struct Ctx {
    state: Shared,
    status: gtk::Label,
    report: Report,
    /// Redraw the list (summaries) but keep the page.
    list_changed: Rc<dyn Fn()>,
    /// Rebuild the list and the page, after the current signal.
    rebuild: Rc<dyn Fn()>,
}

fn edit_map(host: &gtk::Box, ctx: &Ctx, map: &Submap) -> Submit {
    let draft = current(&ctx.state);
    let group = adw::PreferencesGroup::builder()
        .title(format!("Submap {}", map.name))
        .description("A set of shortcuts that only work after you enter it. Names are global; nesting does not prefix them.")
        .build();
    group.set_widget_name("submap-details");
    host.append(&group);
    let name = adw::EntryRow::builder()
        .title("Name")
        .text(&map.name)
        .show_apply_button(true)
        .build();
    name.set_widget_name("submap-name");
    group.add(&name);
    let id = map.id.clone();
    {
        let (state, status, report, rebuild, id) = (
            ctx.state.clone(),
            ctx.status.clone(),
            ctx.report.clone(),
            ctx.rebuild.clone(),
            id.clone(),
        );
        name.connect_apply(move |r| {
            let text = r.text().to_string();
            if change(&state, &status, &report, |d| {
                d.rename_submap(&id, &text).map(|_| ())
            }) {
                rebuild();
            }
        });
    }
    let (ids, names) = scope_choices(&draft);
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let parent = adw::ComboRow::builder()
        .title("Inside")
        .model(&gtk::StringList::new(&refs))
        .selected(
            ids.iter()
                .position(|i| i.as_deref() == map.parent.as_deref())
                .unwrap_or(0) as u32,
        )
        .build();
    parent.set_widget_name("submap-parent");
    {
        let (state, status, report, changed, id) = (
            ctx.state.clone(),
            ctx.status.clone(),
            ctx.report.clone(),
            ctx.list_changed.clone(),
            id.clone(),
        );
        parent.connect_selected_notify(move |r| {
            let value = ids.get(r.selected() as usize).cloned().flatten();
            change(&state, &status, &report, |d| {
                let m = d
                    .submaps
                    .iter_mut()
                    .find(|m| m.id == id)
                    .ok_or("Submap was removed")?;
                m.parent = value;
                Ok(())
            });
            changed();
        });
    }
    group.add(&parent);
    // After any shortcut in it: stay, or go to a submap (reset = global).
    let mut destinations = vec!["Stay in this submap".to_string(), "reset".to_string()];
    for m in &draft.submaps {
        if !destinations.contains(&m.name) {
            destinations.push(m.name.clone());
        }
    }
    if let Some(r) = &map.reset {
        if !destinations.contains(r) {
            destinations.push(r.clone());
        }
    }
    let refs: Vec<&str> = destinations.iter().map(String::as_str).collect();
    let after = adw::ComboRow::builder()
        .title("After a Shortcut, Go To")
        .subtitle("reset returns to your global shortcuts")
        .model(&gtk::StringList::new(&refs))
        .selected(match &map.reset {
            None => 0,
            Some(r) => destinations.iter().position(|d| d == r).unwrap_or(0) as u32,
        })
        .build();
    after.set_widget_name("submap-reset");
    {
        let (state, status, report, changed, id) = (
            ctx.state.clone(),
            ctx.status.clone(),
            ctx.report.clone(),
            ctx.list_changed.clone(),
            id.clone(),
        );
        after.connect_selected_notify(move |r| {
            let i = r.selected() as usize;
            let value = (i > 0).then(|| destinations.get(i).cloned()).flatten();
            change(&state, &status, &report, |d| {
                let m = d
                    .submaps
                    .iter_mut()
                    .find(|m| m.id == id)
                    .ok_or("Submap was removed")?;
                m.reset = value;
                Ok(())
            });
            changed();
        });
    }
    group.add(&after);
    let escape = adw::ActionRow::builder()
        .title("Add an Escape Shortcut")
        .subtitle("Escape returns to your global shortcuts")
        .activatable(true)
        .build();
    escape.set_widget_name("submap-escape");
    escape.add_prefix(&gtk::Image::from_icon_name("list-add-symbolic"));
    {
        let (state, status, report, changed, id) = (
            ctx.state.clone(),
            ctx.status.clone(),
            ctx.report.clone(),
            ctx.list_changed.clone(),
            id.clone(),
        );
        escape.connect_activated(move |_| {
            let version = state.borrow().draft.version.clone();
            change(&state, &status, &report, |d| {
                let bind_id = unique(d, "bind");
                let mut action = Action::new(action::find("submap", &version).unwrap());
                action.fields.insert(
                    "argument".into(),
                    hyprland_editor_core::Value::String("reset".into()),
                );
                d.binds.push(Bind {
                    id: bind_id.clone(),
                    chord: binding::Chord::parse("Escape"),
                    actions: vec![action],
                    flags: Default::default(),
                    description: Some("Return to global shortcuts".into()),
                    description_alias: false,
                    device: None,
                    submap: Some(id.clone()),
                });
                d.order.push(bind_id);
                Ok(())
            });
            changed();
        });
    }
    group.add(&escape);
    // The name only changes with its apply button; pending text is applied
    // before switching or closing.
    let (state, status, report) = (ctx.state.clone(), ctx.status.clone(), ctx.report.clone());
    let old = map.name.clone();
    Rc::new(move || {
        let text = name.text().to_string();
        if text == old {
            return Ok(());
        }
        let mut d = current(&state);
        d.rename_submap(&id, &text)?;
        state.borrow_mut().replace_bindings(d)?;
        super::summary(&state, &status);
        report(Ok(()));
        Ok(())
    })
}

fn edit_bind(host: &gtk::Box, ctx: &Ctx, bind: &Bind) -> Submit {
    let version = ctx.state.borrow().draft.version.clone();
    let draft = current(&ctx.state);
    let id = bind.id.clone();
    // Change this bind in the draft.
    let update = {
        let (state, status, report, id) = (
            ctx.state.clone(),
            ctx.status.clone(),
            ctx.report.clone(),
            id.clone(),
        );
        Rc::new(move |f: &dyn Fn(&mut Bind) -> Result<(), String>| {
            change(&state, &status, &report, |d| {
                let b = d
                    .binds
                    .iter_mut()
                    .find(|b| b.id == id)
                    .ok_or("Shortcut was removed")?;
                f(b)
            })
        })
    };

    // Keys and scope.
    let group = adw::PreferencesGroup::builder()
        .title(bind.chord.text())
        .build();
    group.set_widget_name("binding-details");
    host.append(&group);
    let keys = adw::ExpanderRow::builder()
        .title("Keys")
        .subtitle(gtk::glib::markup_escape_text(&bind.chord.text()))
        .build();
    keys.set_widget_name("binding-keys");
    let body = inset();
    let chord = bind_forms::chord(&body, &bind.chord, &version);
    let apply_keys = apply_button("Apply Keys", "binding-keys-apply");
    body.append(&apply_keys);
    keys.add_row(&body);
    group.add(&keys);
    let (scope_ids, scope_names) = scope_choices(&draft);
    let refs: Vec<&str> = scope_names.iter().map(String::as_str).collect();
    let scope = adw::ComboRow::builder()
        .title("Works In")
        .model(&gtk::StringList::new(&refs))
        .selected(
            scope_ids
                .iter()
                .position(|i| i.as_deref() == bind.submap.as_deref())
                .unwrap_or(0) as u32,
        )
        .build();
    scope.set_widget_name("binding-scope");
    {
        let (update, changed) = (update.clone(), ctx.list_changed.clone());
        scope.connect_selected_notify(move |r| {
            let value = scope_ids.get(r.selected() as usize).cloned().flatten();
            update(&|b| {
                b.submap = value.clone();
                Ok(())
            });
            changed();
        });
    }
    group.add(&scope);

    // Actions, in order. Each is a row with its form; the type changes at once.
    let actions = adw::PreferencesGroup::builder()
        .title("Does")
        .description("Actions run in order when the keys are pressed.")
        .build();
    actions.set_widget_name("binding-actions");
    host.append(&actions);
    let defs = action::catalogue(&version);
    let def_names: Vec<String> = defs.iter().map(|d| action_name(&d.name)).collect();
    let getters: Rc<RefCell<Vec<ActionGetter>>> = Rc::default();
    let count = bind.actions.len();
    for (i, a) in bind.actions.iter().enumerate() {
        let row = adw::ExpanderRow::builder()
            .title(format!("{} · {}", i + 1, action_name(&a.constructor)))
            .subtitle(
                match a.definition(&version).ok().map(|d| d.effect.as_str()) {
                    Some("external-command") => "Runs a command",
                    Some("session-or-power") => "Can change session or power state",
                    Some("input-or-capture") => "Can send or route input",
                    Some("process-termination-or-signal") => {
                        "Can close a window or signal a process"
                    }
                    Some("external-or-layout") => {
                        "Can call an external action or change layout state"
                    }
                    Some("inert") => "Does nothing",
                    _ => "Changes window, workspace or cursor state",
                },
            )
            .expanded(count == 1)
            .build();
        row.set_widget_name(&format!("binding-action-{i}"));
        // An expander row stacks suffixes right to left, so add them reversed.
        for (code, name, tip, enabled) in [
            (2u8, "user-trash-symbolic", "Remove action", count > 1),
            (1, "go-down-symbolic", "Run later", i + 1 < count),
            (0, "go-up-symbolic", "Run earlier", i > 0),
        ] {
            let b = icon(name, tip, enabled);
            let (update, rebuild, getters) = (update.clone(), ctx.rebuild.clone(), getters.clone());
            b.connect_clicked(move |_| {
                // Keep edits in the other action forms.
                let edited: Result<Vec<Action>, String> =
                    getters.borrow().iter().map(|g| g()).collect();
                let Ok(mut list) = edited else { return };
                match code {
                    0 => list.swap(i, i - 1),
                    1 => list.swap(i, i + 1),
                    _ => {
                        list.remove(i);
                    }
                }
                if update(&|b| {
                    b.actions = list.clone();
                    Ok(())
                }) {
                    rebuild();
                }
            });
            row.add_suffix(&b);
        }
        let body = inset();
        let refs: Vec<&str> = def_names.iter().map(String::as_str).collect();
        let kind = gtk::DropDown::from_strings(&refs);
        kind.set_selected(
            defs.iter()
                .position(|d| d.name == a.constructor)
                .unwrap_or(0) as u32,
        );
        kind.set_widget_name("binding-constructor");
        super::monitors::compact(&kind);
        body.append(&label("Action"));
        body.append(&kind);
        {
            let (update, rebuild, getters, defs) = (
                update.clone(),
                ctx.rebuild.clone(),
                getters.clone(),
                defs.clone(),
            );
            kind.connect_selected_notify(move |k| {
                let Some(def) = defs.get(k.selected() as usize) else {
                    return;
                };
                let mut list: Vec<Action> = getters
                    .borrow()
                    .iter()
                    .map(|g| g().unwrap_or_else(|_| Action::new(def)))
                    .collect();
                if let Some(slot) = list.get_mut(i) {
                    *slot = Action::new(def);
                }
                if update(&|b| {
                    b.actions = list.clone();
                    Ok(())
                }) {
                    rebuild();
                }
            });
        }
        getters
            .borrow_mut()
            .push(bind_forms::action(&body, a, &version));
        let apply = apply_button("Apply", &format!("binding-action-apply-{i}"));
        body.append(&apply);
        row.add_row(&body);
        apply.set_tooltip_text(Some("Put this action's values into the draft"));
        actions.add(&row);
    }
    let add_action = adw::ActionRow::builder()
        .title("Add Action")
        .activatable(true)
        .build();
    add_action.set_widget_name("binding-add-action");
    add_action.add_prefix(&gtk::Image::from_icon_name("list-add-symbolic"));
    {
        let (update, rebuild, getters, defs) = (
            update.clone(),
            ctx.rebuild.clone(),
            getters.clone(),
            defs.clone(),
        );
        add_action.connect_activated(move |_| {
            let edited: Result<Vec<Action>, String> =
                getters.borrow().iter().map(|g| g()).collect();
            let Ok(mut list) = edited else { return };
            if list.len() >= 64 {
                return;
            }
            list.push(Action::new(
                defs.iter().find(|d| d.name == "no_op").unwrap(),
            ));
            if update(&|b| {
                b.actions = list.clone();
                Ok(())
            }) {
                rebuild();
            }
        });
    }
    actions.add(&add_action);

    // Options: flags and the description change at once; the device list with its button.
    let options = adw::PreferencesGroup::builder().title("Options").build();
    options.set_widget_name("binding-options");
    host.append(&options);
    for flag in binding::FLAGS
        .iter()
        .filter(|flag| **flag != "mouse" || version == AUDITED_MAIN)
    {
        let row = adw::SwitchRow::builder()
            .title(super::presentation::setting_name(flag))
            .active(bind.flags.contains(*flag))
            .build();
        row.set_widget_name(&format!("binding-flag-{flag}"));
        let (update, flag) = (update.clone(), (*flag).to_owned());
        row.connect_active_notify(move |r| {
            let on = r.is_active();
            update(&|b| {
                if on {
                    b.flags.insert(flag.clone());
                } else {
                    b.flags.remove(&flag);
                }
                Ok(())
            });
        });
        options.add(&row);
    }
    let description = adw::EntryRow::builder()
        .title("Description")
        .text(bind.description.as_deref().unwrap_or(""))
        .show_apply_button(true)
        .build();
    description.set_widget_name("binding-description");
    {
        let (update, changed) = (update.clone(), ctx.list_changed.clone());
        description.connect_apply(move |r| {
            let text = r.text().to_string();
            update(&|b| {
                b.description = (!text.is_empty()).then(|| text.clone());
                Ok(())
            });
            changed();
        });
    }
    options.add(&description);
    let alias = adw::SwitchRow::builder()
        .title("Write the Description as desc")
        .active(bind.description_alias)
        .build();
    alias.set_widget_name("binding-alias");
    {
        let update = update.clone();
        alias.connect_active_notify(move |r| {
            let on = r.is_active();
            update(&|b| {
                b.description_alias = on;
                Ok(())
            });
        });
    }
    options.add(&alias);
    let devices = adw::ExpanderRow::builder()
        .title("Only for Some Devices")
        .subtitle("Device names or tags, one per line")
        .show_enable_switch(true)
        .enable_expansion(bind.device.is_some())
        .build();
    devices.set_widget_name("binding-devices");
    let body = inset();
    let mode = gtk::DropDown::from_strings(&["Only these", "All but these"]);
    mode.set_selected(u32::from(
        bind.device.as_ref().is_some_and(|d| !d.inclusive),
    ));
    body.append(&mode);
    let items = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .build();
    items.buffer().set_text(
        &bind
            .device
            .as_ref()
            .map(|d| d.items.join("\n"))
            .unwrap_or_default(),
    );
    body.append(
        &gtk::ScrolledWindow::builder()
            .child(&items)
            .min_content_height(80)
            .build(),
    );
    let apply_devices = apply_button("Apply Devices", "binding-devices-apply");
    body.append(&apply_devices);
    devices.add_row(&body);
    options.add(&devices);
    let device_filter = {
        let (devices, mode, items) = (devices.clone(), mode.clone(), items.clone());
        move || {
            let buffer = items.buffer();
            devices.enables_expansion().then(|| DeviceFilter {
                inclusive: mode.selected() == 0,
                items: buffer
                    .text(&buffer.start_iter(), &buffer.end_iter(), true)
                    .lines()
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect(),
            })
        }
    };
    {
        let (update, device_filter) = (update.clone(), device_filter.clone());
        devices.connect_enable_expansion_notify(move |r| {
            if r.enables_expansion() && device_filter().is_some_and(|d| d.items.is_empty()) {
                // Turned on with no names yet: wait for the list.
                return;
            }
            let value = device_filter();
            update(&|b| {
                b.device = value.clone();
                Ok(())
            });
        });
    }

    // Everything typed into the forms (keys, action values, device list) is
    // applied by its button, and before switching or closing.
    let commit: Submit = {
        let (update, getters, changed) =
            (update.clone(), getters.clone(), ctx.list_changed.clone());
        Rc::new(move || {
            let c = chord()?;
            let list: Vec<Action> = getters
                .borrow()
                .iter()
                .map(|g| g())
                .collect::<Result<_, _>>()?;
            let device = device_filter();
            let ok = update(&|b| {
                b.chord = c.clone();
                b.actions = list.clone();
                b.device = device.clone();
                Ok(())
            });
            changed();
            if ok {
                Ok(())
            } else {
                Err("The shortcut was not updated".into())
            }
        })
    };
    let buttons: Vec<gtk::Button> = descendants_buttons(host);
    for b in buttons {
        let commit = commit.clone();
        let (report, rebuild) = (ctx.report.clone(), ctx.rebuild.clone());
        let keys = b.widget_name() == "binding-keys-apply";
        b.connect_clicked(move |_| match commit() {
            Ok(()) => {
                if keys {
                    rebuild();
                }
            }
            Err(e) => report(Err(e)),
        });
    }
    commit
}

/// The Apply buttons of a bind page (keys, each action, devices).
fn descendants_buttons(host: &gtk::Box) -> Vec<gtk::Button> {
    let mut out = Vec::new();
    let mut stack: Vec<gtk::Widget> = vec![host.clone().upcast()];
    while let Some(w) = stack.pop() {
        let mut child = w.first_child();
        while let Some(c) = child {
            child = c.next_sibling();
            if let Ok(b) = c.clone().downcast::<gtk::Button>() {
                let name = b.widget_name();
                if name.starts_with("binding-keys-apply")
                    || name.starts_with("binding-action-apply-")
                    || name == "binding-devices-apply"
                {
                    out.push(b);
                    continue;
                }
            }
            stack.push(c);
        }
    }
    out
}

#[cfg(test)]
pub(super) fn test_editor(window: &adw::ApplicationWindow) {
    use super::test_support::descendants;
    use hyprland_editor_core::{Value, BASELINE};
    fn named<T: IsA<gtk::Widget>>(win: &impl IsA<gtk::Widget>, name: &str) -> T {
        descendants(win.upcast_ref())
            .into_iter()
            .find(|w| w.widget_name() == name)
            .unwrap_or_else(|| panic!("{name}"))
            .downcast()
            .unwrap_or_else(|_| panic!("{name} type"))
    }
    fn activate(win: &adw::Window, name: &str) {
        named::<adw::ActionRow>(win, name).emit_by_name::<()>("activated", &[]);
    }
    fn tip(win: &adw::Window, row: &str, tip: &str) {
        let row: gtk::Widget = named(win, row);
        descendants(&row)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.tooltip_text().as_deref() == Some(tip))
            .unwrap_or_else(|| panic!("{tip}"))
            .emit_clicked();
    }
    let context = gtk::glib::MainContext::default();
    let settle = || {
        for _ in 0..4 {
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let state = super::initial_state();
    let status = label("");
    let win = show(window, &state, &status);
    activate(&win, "binding-add");
    settle();
    assert_eq!(current(&state).binds.len(), 1);
    named::<gtk::DropDown>(&win, "bind-token-kind").set_selected(3);
    named::<gtk::DropDown>(&win, "bind-wheel").set_selected(2);
    named::<gtk::Button>(&win, "binding-keys-apply").emit_clicked();
    assert_eq!(current(&state).binds[0].chord.text(), "SUPER + mouse_left");
    settle();
    // The action type changes at once; its values with Apply.
    let defs = action::catalogue(BASELINE);
    let exec = defs.iter().position(|d| d.name == "exec_cmd").unwrap() as u32;
    named::<gtk::DropDown>(&win, "binding-constructor").set_selected(exec);
    settle();
    assert_eq!(current(&state).binds[0].actions[0].constructor, "exec_cmd");
    let action_row: gtk::Widget = named(&win, "binding-action-0");
    let command = descendants(&action_row)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::Entry>().ok())
        .unwrap();
    command.set_text("printf 'draft only'");
    named::<gtk::Button>(&win, "binding-action-apply-0").emit_clicked();
    assert!(current(&state)
        .export_lua(BASELINE)
        .unwrap()
        .contains("draft only"));
    activate(&win, "binding-add-action");
    settle();
    assert_eq!(current(&state).binds[0].actions.len(), 2);
    assert!(current(&state)
        .export_lua(BASELINE)
        .unwrap()
        .contains("draft only"));
    // Flags change at once.
    named::<adw::SwitchRow>(&win, "binding-flag-repeating").set_active(true);
    assert!(current(&state).binds[0].flags.contains("repeating"));
    tip(&win, "binding-row-0", "Duplicate");
    settle();
    assert_eq!(current(&state).binds.len(), 2);
    named::<gtk::Button>(&win, "binding-undo").emit_clicked();
    settle();
    assert_eq!(current(&state).binds.len(), 1);
    activate(&win, "binding-add-submap");
    settle();
    let name: adw::EntryRow = named(&win, "submap-name");
    name.set_text("resize");
    name.emit_by_name::<()>("apply", &[]);
    settle();
    assert_eq!(current(&state).submaps[0].name, "resize");
    activate(&win, "submap-escape");
    settle();
    assert_eq!(current(&state).binds.len(), 2);
    assert!(current(&state)
        .findings()
        .iter()
        .all(|w| !w.contains("no visible literal transition")));
    // Order: the bind, the submap, the escape bind.
    tip(&win, "binding-row-1", "Duplicate");
    settle();
    assert_eq!(current(&state).submaps.len(), 2);
    assert_eq!(current(&state).binds.len(), 3);
    named::<gtk::Button>(&win, "binding-undo").emit_clicked();
    settle();
    assert_eq!(current(&state).submaps.len(), 1);
    assert_eq!(current(&state).binds.len(), 2);
    let before = current(&state);
    tip(&win, "binding-row-1", "Remove");
    settle();
    assert_eq!(
        current(&state),
        before,
        "submap children must not be discarded"
    );
    tip(&win, "binding-row-2", "Remove");
    settle();
    assert_eq!(current(&state).binds.len(), 1);
    tip(&win, "binding-row-1", "Remove");
    settle();
    assert!(current(&state).submaps.is_empty());
    named::<gtk::Button>(&win, "binding-undo").emit_clicked();
    settle();
    assert_eq!(current(&state).submaps.len(), 1);
    named::<gtk::Button>(&win, "binding-undo").emit_clicked();
    settle();
    assert_eq!(current(&state).binds.len(), 2);
    let text = current(&state).export_lua(BASELINE).unwrap();
    let parsed =
        hyprland_editor_core::lua::parse(&text, BASELINE, &hyprland_editor_core::catalogue())
            .unwrap();
    assert!(!parsed.opaque_effects, "{:?}", parsed.diagnostics);
    let workspace = hyprland_editor_core::workspace::Workspace::new(state.borrow().draft.clone())
        .with_bindings(current(&state));
    let saved = workspace
        .to_json(&hyprland_editor_core::catalogue())
        .unwrap();
    let loaded = hyprland_editor_core::workspace::Workspace::from_json(
        std::str::from_utf8(&saved).unwrap(),
        &hyprland_editor_core::catalogue(),
    )
    .unwrap();
    assert_eq!(loaded.bindings, current(&state));
    // Exercise every reviewed constructor/variant form, including optional fields,
    // with the actual GTK controls; this does not execute or certify dispatchers.
    let forms = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let forms_win = adw::Window::builder()
        .default_width(360)
        .default_height(720)
        .build();
    forms_win.set_content(Some(
        &gtk::ScrolledWindow::builder()
            .child(&forms)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build(),
    ));
    forms_win.present();
    let context = gtk::glib::MainContext::default();
    let settle = || {
        for _ in 0..4 {
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    for version in [BASELINE, AUDITED_MAIN] {
        for def in action::catalogue(version) {
            for variant in &def.variants {
                while let Some(child) = forms.first_child() {
                    forms.remove(&child);
                }
                let fields = variant
                    .fields
                    .iter()
                    .map(|f| {
                        let mut v = f.initial();
                        if !f.choices.is_empty() {
                            v = Value::String(f.choices[0].clone());
                        }
                        (f.name.clone(), v)
                    })
                    .collect();
                let initial = Action {
                    constructor: def.name.clone(),
                    variant: variant.id.clone(),
                    at_load: false,
                    fields,
                };
                let get = bind_forms::action(&forms, &initial, version);
                assert_eq!(
                    get().unwrap_or_else(|e| panic!("{} {}: {e}", def.name, variant.id)),
                    initial
                );
                settle();
                let (min, _, _, _) = forms.measure(gtk::Orientation::Horizontal, -1);
                assert!(min <= 328, "{} {} needs {min}px", def.name, variant.id);
            }
        }
    }
    // Preserve numeric-selector types, large integers and values above generic scalar limits.
    for v in [
        Value::Int(i64::MAX),
        Value::Float(1.5),
        Value::String("name:work".into()),
    ] {
        let field = action::find("focus", BASELINE)
            .unwrap()
            .variants
            .iter()
            .find(|v| v.id == "workspace")
            .unwrap()
            .fields[0]
            .clone();
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let get = super::bind_forms::test_field(&box_, &field, v.clone());
        assert_eq!(get().unwrap(), v);
    }
    let number = action::find("cursor.move", BASELINE).unwrap().variants[0].fields[0].clone();
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let get = super::bind_forms::test_field(&box_, &number, Value::Float(1e20));
    assert_eq!(get().unwrap(), Value::Float(1e20));
    let string = action::find("exec_cmd", BASELINE).unwrap().variants[0].fields[0].clone();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let v = Value::String("printf 'line\nquote\"\t'".into());
    let get = super::bind_forms::test_field(&body, &string, v.clone());
    assert_eq!(get().unwrap(), v);
    super::bind_forms::test_recording();
    forms_win.destroy();
    activate(&win, "binding-row-0");
    settle();
    win.set_default_size(360, 760);
    settle();
    let (min, _, _, _) = win
        .content()
        .unwrap()
        .measure(gtk::Orientation::Horizontal, -1);
    assert!(min <= 350, "The shortcut page needs {min}px");
    win.set_default_size(780, 760);
    settle();
    super::test_support::capture(&win, ".bindings.png");
    let weak = named::<gtk::Widget>(&win, "binding-constructor").downgrade();
    win.destroy();
    drop(win);
    settle();
    assert!(
        weak.upgrade().is_none(),
        "Binding editor retained action controls after closure"
    );
}
