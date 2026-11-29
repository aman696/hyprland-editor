//! Ordered environment, command and permission drafts; no host effects.
use super::{label, worker, workflow, Shared};
use adw::prelude::*;
use hyprland_editor_core::session::{Draft, Entry, PermissionMode, PermissionType, Trigger};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
fn current(state: &Shared) -> Draft {
    let s = state.borrow();
    s.session.get(&s.draft.version).cloned().unwrap_or_default()
}
fn field(panel: &gtk::Box, title: &str, value: &str, name: &str) -> gtk::Entry {
    panel.append(&label(title));
    let entry = gtk::Entry::builder().text(value).max_length(16384).build();
    entry.set_widget_name(name);
    entry.update_property(&[gtk::accessible::Property::Label(title)]);
    panel.append(&entry);
    entry
}
fn select(panel: &gtk::Box, title: &str, items: &[&str], index: u32, name: &str) -> gtk::DropDown {
    panel.append(&label(title));
    let choice = gtk::DropDown::from_strings(items);
    choice.set_selected(index);
    choice.set_widget_name(name);
    choice.update_property(&[gtk::accessible::Property::Label(title)]);
    panel.append(&choice);
    choice
}
// Recognize only patterns reproduced byte-for-byte by our literal builders.
// Other regular expressions stay editable as their original pattern.
fn literal_input(pattern: &str) -> Option<String> {
    let mut chars = pattern.chars();
    let mut text = String::new();
    while let Some(c) = chars.next() {
        if c == '\\' {
            let next = chars.next()?;
            if !"\\.+*?()|[]{}^$".contains(next) {
                return None;
            }
            text.push(next);
        } else if "\\.+*?()|[]{}^$".contains(c) {
            return None;
        } else {
            text.push(c);
        }
    }
    Some(text)
}
fn permission_input(pattern: &str) -> (u32, String) {
    let shapes = [
        pattern.strip_prefix('^').and_then(|p| p.strip_suffix('$')),
        pattern.strip_prefix('^').and_then(|p| p.strip_suffix(".*")),
        pattern.strip_prefix(".*").and_then(|p| p.strip_suffix('$')),
        pattern
            .strip_prefix(".*")
            .and_then(|p| p.strip_suffix(".*")),
    ];
    for (index, shape) in shapes.into_iter().enumerate() {
        if let Some(text) = shape.and_then(literal_input) {
            return (index as u32, text);
        }
    }
    (4, pattern.into())
}
type GetEntry = Box<dyn Fn() -> Result<Entry, String>>;
fn form(panel: &gtk::Box, entry: &Entry, legacy: bool) -> GetEntry {
    match entry {
        Entry::Environment { name, value, dbus } => {
            let name = field(panel, "Variable name", name, "session-env-name");
            panel.append(&label("Value (an empty value is preserved)"));
            let value_view = gtk::TextView::builder()
                .wrap_mode(gtk::WrapMode::WordChar)
                .height_request(80)
                .build();
            value_view.set_widget_name("session-env-value");
            value_view.buffer().set_text(value);
            value_view.update_property(&[gtk::accessible::Property::Label("Environment value")]);
            panel.append(
                &gtk::ScrolledWindow::builder()
                    .child(&value_view)
                    .min_content_height(80)
                    .build(),
            );
            let activation = select(
                panel,
                "Also update activation services",
                &["Unspecified", "No", "Yes"],
                match dbus {
                    None => 0,
                    Some(false) => 1,
                    Some(true) => 2,
                },
                "session-env-dbus",
            );
            panel.append(&label("This stages the declaration only. Existing applications may require a new session; activation-service propagation is an external effect."));
            Box::new(move || {
                let buffer = value_view.buffer();
                Ok(Entry::Environment {
                    name: name.text().into(),
                    value: buffer
                        .text(&buffer.start_iter(), &buffer.end_iter(), false)
                        .into(),
                    dbus: match activation.selected() {
                        1 => Some(false),
                        2 => Some(true),
                        _ => None,
                    },
                })
            })
        }
        Entry::Command { command, trigger }
        | Entry::LegacyCommand {
            command, trigger, ..
        } => {
            let legacy = legacy || matches!(entry, Entry::LegacyCommand { .. });
            let raw = match entry {
                Entry::LegacyCommand { raw, .. } => *raw,
                _ => true,
            };
            let command = field(panel, "Command", command, "session-command");
            let trigger = select(
                panel,
                "Run when",
                &Trigger::ALL.map(Trigger::label),
                Trigger::ALL.iter().position(|v| v == trigger).unwrap() as u32,
                "session-command-trigger",
            );
            let mode = legacy.then(|| {
                select(
                    panel,
                    "Legacy launch mode",
                    &["Parse inline launch rules", "Raw command"],
                    u32::from(raw),
                    "session-command-legacy-mode",
                )
            });
            panel.append(&label(if legacy{"Legacy launches keep their raw/inline-rule mode. Reload-only and raw shutdown have no matching directive. Commands are staged without execution."}else{"Commands are stored and exported without running them. Choose Session starts for a startup-only hook. Actual application effects cannot be undone by restoring a configuration."}));
            Box::new(move || {
                let command = command.text().into();
                let trigger = Trigger::ALL[trigger.selected() as usize];
                Ok(if let Some(mode) = &mode {
                    Entry::LegacyCommand {
                        command,
                        trigger,
                        raw: mode.selected() == 1,
                    }
                } else {
                    Entry::Command { command, trigger }
                })
            })
        }
        Entry::Permission {
            binary,
            permission,
            mode,
        } => {
            let (match_mode, input) = permission_input(binary);
            let matching = select(
                panel,
                "Application matching",
                &[
                    "Exact path or text",
                    "Starts with",
                    "Ends with",
                    "Contains",
                    "Existing regular expression",
                ],
                match_mode,
                "session-permission-match",
            );
            let binary = field(
                panel,
                "Application path or pattern",
                &input,
                "session-permission-binary",
            );
            let permission = select(
                panel,
                "Capability",
                &[
                    "Screen capture",
                    "Cursor position",
                    "Native plugin",
                    "Keyboard input",
                    "Input capture",
                ],
                PermissionType::ALL
                    .iter()
                    .position(|v| v == permission)
                    .unwrap() as u32,
                "session-permission-type",
            );
            let mode = select(
                panel,
                "Decision",
                &["Ask", "Allow", "Deny"],
                PermissionMode::ALL.iter().position(|v| v == mode).unwrap() as u32,
                "session-permission-mode",
            );
            panel.append(&label("Permission rules take effect at session startup. Editing does not enable enforcement or change current permissions. Check the separate enforcement setting before relying on a rule."));
            Box::new(move || {
                let text = binary.text();
                let literal = hyprland_editor_core::regex::literal(&text);
                let binary = match matching.selected() {
                    0 => format!("^{literal}$"),
                    1 => format!("^{literal}.*"),
                    2 => format!(".*{literal}$"),
                    3 => format!(".*{literal}.*"),
                    _ => text.into(),
                };
                Ok(Entry::Permission {
                    binary,
                    permission: PermissionType::ALL[permission.selected() as usize],
                    mode: PermissionMode::ALL[mode.selected() as usize],
                })
            })
        }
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
/// A new entry of the kind picked from the Add rows.
fn template(kind: u8, legacy: bool) -> Entry {
    match kind {
        0 => Entry::Environment {
            name: "NEW_VARIABLE".into(),
            value: String::new(),
            dbus: None,
        },
        1 if legacy => Entry::LegacyCommand {
            command: "application".into(),
            trigger: Trigger::Start,
            raw: false,
        },
        1 => Entry::Command {
            command: "application".into(),
            trigger: Trigger::Start,
        },
        _ => Entry::Permission {
            binary: "^/usr/bin/application$".into(),
            permission: PermissionType::Screencopy,
            mode: PermissionMode::Ask,
        },
    }
}
/// The page for one entry: its form and Update Entry, which checks the entry
/// in the worker before it goes into the draft.
fn details(
    host: &gtk::Box,
    window: &adw::Window,
    state: &Shared,
    index: usize,
    entry: &Entry,
    labels: (&gtk::Label, &gtk::Label),
    redraw: Rc<dyn Fn()>,
) {
    let (status, feedback) = labels;
    let legacy = {
        let s = state.borrow();
        s.legacy_sources.contains_key(&s.draft.version)
    };
    let group = adw::PreferencesGroup::builder()
        .title(gtk::glib::markup_escape_text(&entry.label()))
        .build();
    group.set_widget_name("session-details");
    host.append(&group);
    let row = adw::ExpanderRow::builder()
        .title(match entry {
            Entry::Environment { .. } => "Environment Variable",
            Entry::Command { .. } | Entry::LegacyCommand { .. } => "Startup Command",
            Entry::Permission { .. } => "Permission Rule",
        })
        .subtitle("Nothing runs and no permission changes while editing")
        .expanded(true)
        .build();
    row.set_widget_name("session-entry");
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
    panel.set_margin_top(10);
    panel.set_margin_bottom(12);
    panel.set_margin_start(12);
    panel.set_margin_end(12);
    let getter = form(&panel, entry, legacy);
    let update = gtk::Button::with_label("Update Entry");
    update.set_widget_name("session-update");
    update.set_halign(gtk::Align::End);
    update.add_css_class("suggested-action");
    panel.append(&update);
    row.add_row(&panel);
    group.add(&row);
    let state = state.clone();
    let win = window.downgrade();
    let panel = panel.downgrade();
    let status = status.downgrade();
    let feedback = feedback.downgrade();
    update.connect_clicked(move |button| {
        let proposed = match getter().and_then(|e| {
            e.validate()?;
            Ok(e)
        }) {
            Ok(entry) => entry,
            Err(error) => {
                if let Some(feedback) = feedback.upgrade() {
                    feedback.set_text(&error);
                }
                return;
            }
        };
        let entry_request = proposed.clone();
        let epoch = state.borrow().generation;
        let version = state.borrow().draft.version.clone();
        button.set_sensitive(false);
        if let Some(panel) = panel.upgrade() {
            panel.set_sensitive(false);
        }
        let (win, state, panel, status, feedback, redraw) = (
            win.clone(),
            state.clone(),
            panel.clone(),
            status.clone(),
            feedback.clone(),
            redraw.clone(),
        );
        let button = button.downgrade();
        workflow::background(
            move || {
                worker::run(worker::Request::ValidateSessionEntry {
                    entry: entry_request,
                    version,
                })
            },
            move |result| {
                if let Some(button) = button.upgrade() {
                    button.set_sensitive(true);
                }
                if let Some(panel) = panel.upgrade() {
                    panel.set_sensitive(true);
                }
                let (Some(window), Some(status), Some(feedback)) =
                    (win.upgrade(), status.upgrade(), feedback.upgrade())
                else {
                    return;
                };
                if !window.is_visible() {
                    return;
                }
                // The page is gone once another entry was picked.
                if state.borrow().generation != epoch || button.upgrade().is_none() {
                    feedback.set_text("The draft or selection changed. Review this entry again.");
                    redraw();
                    return;
                }
                match result {
                    Ok(worker::Response::SessionEntry(entry)) if entry == proposed => {
                        let mut draft = current(&state);
                        let Some(entry) = draft.entries.get_mut(index) else {
                            feedback
                                .set_text("This entry is no longer available. Select it again.");
                            redraw();
                            return;
                        };
                        *entry = proposed;
                        match state.borrow_mut().replace_session(draft) {
                            Ok(()) => feedback.set_text("Entry updated in the draft."),
                            Err(error) => feedback.set_text(&error),
                        }
                        super::summary(&state, &status);
                        redraw();
                    }
                    Ok(_) => feedback.set_text("Unexpected validation response."),
                    Err(error) => feedback.set_text(&error),
                }
            },
        );
    });
}
pub(super) fn show(
    parent: &impl IsA<gtk::Window>,
    state: &Shared,
    status: &gtk::Label,
) -> adw::Window {
    let (window, root, content) =
        super::controls::editor_window(parent, "Environment and Startup", 620);
    let intro = label("Environment variables, startup commands and permission rules, in order. Nothing runs or changes permissions while editing.");
    intro.add_css_class("dim-label");
    content.append(&intro);
    let list = adw::PreferencesGroup::builder().title("Entries").build();
    list.set_widget_name("session-entries");
    let undo = icon("edit-undo-symbolic", "Undo the last change", true);
    undo.set_widget_name("session-undo");
    list.set_header_suffix(Some(&undo));
    content.append(&list);
    let host = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.append(&host);
    let feedback = label("");
    feedback.set_widget_name("session-editor-status");
    content.append(&feedback);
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
    window.set_content(Some(&root));
    let legacy = {
        let s = state.borrow();
        s.legacy_sources.contains_key(&s.draft.version)
    };
    let selected = Rc::new(Cell::new(0usize));
    let rows: Rc<RefCell<Vec<gtk::Widget>>> = Rc::default();
    type Fill = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let fill_cell: Fill = Rc::default();
    let fill: Rc<dyn Fn()> = {
        let (state, status, feedback, list, host, selected, rows, fill_cell) = (
            state.clone(),
            status.clone(),
            feedback.clone(),
            list.clone(),
            host.clone(),
            selected.clone(),
            rows.clone(),
            fill_cell.clone(),
        );
        let win = window.downgrade();
        Rc::new(move || {
            let again: Rc<dyn Fn()> = {
                let cell = fill_cell.clone();
                Rc::new(move || {
                    let cell = cell.clone();
                    gtk::glib::idle_add_local_once(move || {
                        if let Some(f) = cell.borrow().clone() {
                            f()
                        }
                    });
                })
            };
            for row in rows.borrow_mut().drain(..) {
                list.remove(&row);
            }
            let draft = current(&state);
            let len = draft.entries.len();
            if selected.get() >= len {
                selected.set(len.saturating_sub(1));
            }
            // 0–2 add (environment, command, permission), 3 duplicate,
            // 4 remove, 5 up, 6 down.
            let change = {
                let (state, status, feedback, selected, again) = (
                    state.clone(),
                    status.clone(),
                    feedback.clone(),
                    selected.clone(),
                    again.clone(),
                );
                Rc::new(move |op: u8, index: usize| {
                    let mut draft = current(&state);
                    let n = draft.entries.len();
                    let target = match op {
                        0..=2 => {
                            draft.entries.push(template(op, legacy));
                            n
                        }
                        3 if index < n => {
                            let entry = draft.entries[index].clone();
                            draft.entries.insert(index + 1, entry);
                            index + 1
                        }
                        4 if index < n => {
                            draft.entries.remove(index);
                            index.saturating_sub(1)
                        }
                        5 if index > 0 && index < n => {
                            draft.entries.swap(index, index - 1);
                            index - 1
                        }
                        6 if index + 1 < n => {
                            draft.entries.swap(index, index + 1);
                            index + 1
                        }
                        _ => return,
                    };
                    let result = state.borrow_mut().replace_session(draft);
                    match result {
                        Ok(()) => {
                            super::summary(&state, &status);
                            feedback.set_text("");
                            selected.set(target);
                            again();
                        }
                        Err(error) => feedback.set_text(&error),
                    }
                })
            };
            for (i, entry) in draft.entries.iter().enumerate() {
                let row = adw::ActionRow::builder()
                    .title(gtk::glib::markup_escape_text(&entry.label()))
                    .activatable(true)
                    .build();
                row.set_widget_name(&format!("session-row-{i}"));
                row.set_title_lines(2);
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
                    let (selected, again) = (selected.clone(), again.clone());
                    row.connect_activated(move |_| {
                        if selected.get() != i {
                            selected.set(i);
                            again();
                        }
                    });
                }
                list.add(&row);
                rows.borrow_mut().push(row.upcast());
            }
            for (op, title, name) in [
                (0u8, "Add Environment Variable", "session-add-environment"),
                (1, "Add Startup Command", "session-add-command"),
                (2, "Add Permission Rule", "session-add-permission"),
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
            while let Some(child) = host.first_child() {
                host.remove(&child);
            }
            let Some(window) = win.upgrade() else { return };
            if let Some(entry) = draft.entries.get(selected.get()) {
                details(
                    &host,
                    &window,
                    &state,
                    selected.get(),
                    entry,
                    (&status, &feedback),
                    again.clone(),
                );
            } else {
                let empty = label("No entries yet. Add an environment variable, a command to run at startup, or a permission rule.");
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
                fill();
            }
        });
    }
    {
        let cell = fill_cell.clone();
        window.connect_destroy(move |_| {
            cell.borrow_mut().take();
        });
    }
    fill();
    drop(fill);
    window.present();
    window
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

#[cfg(test)]
pub(super) fn test_editor(parent: &adw::ApplicationWindow) {
    fn widgets(root: &gtk::Widget) -> Vec<gtk::Widget> {
        let mut out = vec![root.clone()];
        let mut child = root.first_child();
        while let Some(w) = child {
            out.extend(widgets(&w));
            child = w.next_sibling();
        }
        out
    }
    fn named<
        T: gtk::glib::object::IsA<gtk::Widget>
            + gtk::glib::object::IsA<gtk::glib::Object>
            + Clone
            + gtk::prelude::StaticType,
    >(
        window: &adw::Window,
        name: &str,
    ) -> T {
        widgets(window.upcast_ref())
            .into_iter()
            .find(|w| w.widget_name() == name)
            .unwrap()
            .downcast()
            .ok()
            .unwrap()
    }
    fn button(window: &adw::Window, name: &str) -> gtk::Button {
        widgets(window.upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.label().as_deref() == Some(name))
            .unwrap()
    }
    fn wait(test: impl Fn() -> bool) {
        let start = std::time::Instant::now();
        while !test() {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            assert!(start.elapsed() < std::time::Duration::from_secs(12));
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    let state = super::initial_state();
    let status = gtk::Label::new(None);
    let version = state.borrow().draft.version.clone();
    let root = super::test_support::TempDir::new("session-ui");
    let original = root.path().join("original.lua");
    let source="hl.env('GTK_THEME','Old',false);hl.on('hyprland.start',function()hl.exec_cmd('old command')end);hl.permission{binary='^/usr/bin/application$',type='screencopy',mode='ask'}";
    std::fs::write(&original, source).unwrap();
    let captured = hyprland_editor_core::storage::read_source(&original).unwrap();
    let document =
        workflow::parse_source(captured.content, version.clone(), &state.borrow().catalogue)
            .unwrap();
    assert!(document.report.diagnostics.is_empty());
    {
        let mut s = state.borrow_mut();
        s.session
            .insert(version.clone(), document.report.session.clone());
        s.sources
            .insert(version.clone(), std::sync::Arc::new(document));
        s.source_origins.insert(version.clone(), captured.identity);
    }
    std::fs::remove_file(&original).unwrap();
    let initial = current(&state);
    let window = show(parent, &state, &status);
    let settle = || {
        for _ in 0..5 {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let pick = |i: usize| {
        named::<adw::ActionRow>(&window, &format!("session-row-{i}"))
            .emit_by_name::<()>("activated", &[]);
        settle();
    };
    let tip = |i: usize, tip: &str| {
        widgets(named::<gtk::Widget>(&window, &format!("session-row-{i}")).upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.tooltip_text().as_deref() == Some(tip))
            .unwrap_or_else(|| panic!("{tip}"))
            .emit_clicked();
        settle();
    };
    let name: gtk::Entry = named(&window, "session-env-name");
    name.set_text("GUI_THEME");
    let value: gtk::TextView = named(&window, "session-env-value");
    value.buffer().set_text("");
    let dbus: gtk::DropDown = named(&window, "session-env-dbus");
    dbus.set_selected(2);
    let update = button(&window, "Update Entry");
    let generation = state.borrow().generation;
    update.emit_clicked();
    wait(|| state.borrow().generation != generation);
    assert_eq!(
        current(&state).entries[0],
        Entry::Environment {
            name: "GUI_THEME".into(),
            value: String::new(),
            dbus: Some(true)
        }
    );
    assert!(state.borrow().dirty_version(&version));
    state.borrow_mut().undo_last();
    assert_eq!(current(&state), initial);
    pick(1);
    let command: gtk::Entry = named(&window, "session-command");
    command.set_text("printf 'GUI_COMMAND_NEVER_RUN'");
    let trigger: gtk::DropDown = named(&window, "session-command-trigger");
    trigger.set_selected(3);
    let generation = state.borrow().generation;
    button(&window, "Update Entry").emit_clicked();
    wait(|| state.borrow().generation != generation);
    settle();
    pick(2);
    let matching: gtk::DropDown = named(&window, "session-permission-match");
    assert_eq!(
        matching.selected(),
        0,
        "Literal permission path must stay graphical"
    );
    matching.set_selected(4);
    let invalid: gtk::Entry = named(&window, "session-permission-binary");
    invalid.set_text("(");
    let bad_update = button(&window, "Update Entry");
    let before = state.borrow().generation;
    bad_update.emit_clicked();
    wait(|| bad_update.is_sensitive());
    assert_eq!(state.borrow().generation, before);
    assert_eq!(
        invalid.text(),
        "(",
        "Validation errors must retain entered text"
    );
    matching.set_selected(0);
    let binary: gtk::Entry = named(&window, "session-permission-binary");
    binary.set_text("/usr/bin/application+literal");
    let mode: gtk::DropDown = named(&window, "session-permission-mode");
    mode.set_selected(2);
    let generation = state.borrow().generation;
    button(&window, "Update Entry").emit_clicked();
    wait(|| state.borrow().generation != generation);
    assert!(
        matches!(&current(&state).entries[2],Entry::Permission{binary,mode:PermissionMode::Deny,..}if binary=="^/usr/bin/application\\+literal$")
    );
    settle();
    let count = current(&state).entries.len();
    tip(2, "Duplicate");
    assert_eq!(current(&state).entries.len(), count + 1);
    tip(3, "Move up");
    tip(2, "Move down");
    tip(3, "Remove");
    assert_eq!(current(&state).entries.len(), count);
    let snapshot = super::project_save::Snapshot::capture(&state.borrow()).unwrap();
    let saved = root.path().join("session.hye");
    std::fs::write(
        &saved,
        snapshot
            .workspace
            .to_json(&state.borrow().catalogue)
            .unwrap(),
    )
    .unwrap();
    assert!(snapshot.mark_saved(&state));
    assert!(!state.borrow().dirty_version(&version));
    let checked = workflow::check_workspace(saved).unwrap();
    assert_eq!(checked["session_declarations"], 3);
    let workspace = workflow::captured_workspace(&state.borrow()).unwrap();
    let worker::Response::Copy(copy) = worker::run(worker::Request::CopyWorkspace {
        workspace: Box::new(workspace),
    })
    .unwrap() else {
        panic!("wrong copy response")
    };
    assert!(
        copy.contains("GUI_COMMAND_NEVER_RUN")
            && copy.contains("hyprland.shutdown")
            && copy.contains("deny")
    );
    let (minimum, _, _, _) = window
        .content()
        .unwrap()
        .measure(gtk::Orientation::Horizontal, -1);
    assert!(minimum <= 350, "Session editor needs {minimum}px");
    window.set_default_size(360, 760);
    window.present();
    wait(|| (350..=360).contains(&window.width()));
    for _ in 0..25 {
        let context = gtk::glib::MainContext::default();
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if let Some(path) = std::env::var_os("HYPRLAND_EDITOR_TEST_CAPTURE") {
        let paintable = gtk::WidgetPaintable::new(Some(&window));
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(&snapshot, window.width() as f64, window.height() as f64);
        window
            .renderer()
            .unwrap()
            .render_texture(snapshot.to_node().expect("session editor frame"), None)
            .save_to_png(format!(
                "{}.session.png",
                std::path::Path::new(&path).display()
            ))
            .unwrap();
    }
    window.destroy();
}
