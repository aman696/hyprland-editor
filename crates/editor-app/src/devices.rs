//! Focused, versioned device drafts. Selecting a device category is an author hint, not detection.
#[cfg(not(test))]
use super::worker;
use super::{device_forms, label, monitors::choices, workflow, Shared};
use adw::prelude::*;
use hyprland_editor_core::{
    device::{self, Kind, Spec},
    xkb::Registry,
    Setting,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};
fn read_registry() -> Result<Registry, String> {
    let xml = hyprland_editor_core::storage::read_source(std::path::Path::new(
        "/usr/share/X11/xkb/rules/evdev.xml",
    ))?
    .content;
    #[cfg(not(test))]
    {
        match worker::run(worker::Request::ParseRegistry { xml })? {
            worker::Response::Registry(r) => {
                r.validate()?;
                Ok(r)
            }
            _ => Err("Unexpected keyboard-registry parser response".into()),
        }
    }
    // The unit-test executable is a test harness, not the application's CLI.
    // Real worker isolation/protocol is exercised by tests/parser_worker.rs.
    #[cfg(test)]
    {
        hyprland_editor_core::xkb::parse(&xml)
    }
}
fn current(state: &Shared) -> Vec<Spec> {
    let s = state.borrow();
    s.devices.get(&s.draft.version).cloned().unwrap_or_default()
}
type Flush = Rc<dyn Fn() -> Result<(), String>>;
/// Commit the page; the first key also takes its linked values, the second is removed.
type EditFn = dyn Fn(Option<&str>, Option<&str>) -> Result<(), String>;
type ActFn = dyn Fn(Option<&str>, Option<&str>);
/// One field row's form, built when the row is first opened or switched on.
struct FieldForm {
    key: String,
    /// Weak: the row's own handlers hold the forms.
    row: gtk::glib::WeakRef<adw::ExpanderRow>,
    get: RefCell<Option<device_forms::Getter>>,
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
fn title(spec: &Spec) -> String {
    let name = hyprland_editor_core::source::display_path_bytes(spec.name.as_bytes());
    if name.is_empty() {
        "Unnamed Device".into()
    } else {
        name
    }
}
fn summary(spec: &Spec) -> String {
    let mut parts = vec![spec.kind.label().to_owned()];
    if spec.legacy {
        parts.push("Imported".into());
    }
    parts.push(match spec.fields.len() {
        0 => "Changes nothing yet".into(),
        1 => "1 setting".into(),
        n => format!("{n} settings"),
    });
    parts.join(" · ")
}
/// Everything the page needs from the window.
struct Page<'a> {
    window: &'a adw::Window,
    state: &'a Shared,
    status: &'a gtk::Label,
    feedback: &'a gtk::Label,
    registry: Option<Arc<Registry>>,
    provider: super::detected_devices::Provider,
    /// Field rows open before a rebuild, opened again after it.
    open: Rc<RefCell<std::collections::BTreeSet<String>>>,
    rebuild: Rc<dyn Fn()>,
    list_changed: Rc<dyn Fn()>,
}
/// The page for one device: which device it matches, then one row per
/// setting. A setting's switch adds it to the draft or removes it; its form's
/// values go in with Apply, and before switching devices or closing.
fn details(host: &gtk::Box, spec: &Spec, page: Page<'_>) -> Flush {
    let version = page.state.borrow().draft.version.clone();
    let id = spec.id.clone();
    let group = adw::PreferencesGroup::builder()
        .title(gtk::glib::markup_escape_text(&title(spec)))
        .build();
    group.set_widget_name("device-details");
    let mut notes = Vec::new();
    if spec.legacy {
        notes.push("Imported device block. Review Source Copy includes these edits; hardware and keymap files are unchanged.");
    }
    if spec.legacy
        && current(page.state)
            .iter()
            .filter(|s| s.legacy && s.name == spec.name)
            .count()
            > 1
    {
        notes.push("This name has multiple source blocks. Removing a setting here can expose an earlier override.");
    }
    if !notes.is_empty() {
        group.set_description(Some(&notes.join(" ")));
    }
    host.append(&group);
    let target = adw::ExpanderRow::builder()
        .title("Which Device")
        .subtitle(gtk::glib::markup_escape_text(&format!(
            "{} · {}",
            title(spec),
            spec.kind.label()
        )))
        .build();
    target.set_widget_name("device-target-section");
    let body = inset();
    body.append(&label("Device Name"));
    let name = gtk::Entry::builder()
        .max_length(4096)
        .text(&spec.name)
        .build();
    name.set_widget_name("device-name");
    name.set_placeholder_text(Some("Hyprland device name"));
    body.append(&name);
    let kind = choices(
        &body,
        &Kind::ALL.iter().map(|k| k.label()).collect::<Vec<_>>(),
        Kind::ALL.iter().position(|k| *k == spec.kind).unwrap_or(0) as u32,
    );
    kind.set_widget_name("device-kind");
    let hint = label("The type only sorts the settings below; it is not hardware detection. Names keep their spelling; Hyprland's live lookup can normalize spaces.");
    hint.add_css_class("dim-label");
    body.append(&hint);
    super::detected_devices::append(
        &body,
        page.window,
        page.state,
        (&name, &kind),
        page.provider.clone(),
    );
    let apply_target = gtk::Button::with_label("Update Device Match");
    apply_target.set_widget_name("device-target-apply");
    apply_target.set_halign(gtk::Align::End);
    apply_target.add_css_class("suggested-action");
    body.append(&apply_target);
    target.add_row(&body);
    group.add(&target);
    let findings = spec.findings();
    if !findings.is_empty() {
        let row = adw::ActionRow::builder()
            .title("Check")
            .subtitle(gtk::glib::markup_escape_text(&findings.join("\n")))
            .build();
        row.set_widget_name("device-findings");
        row.add_prefix(&gtk::Image::from_icon_name("dialog-warning-symbolic"));
        group.add(&row);
    }

    // Settings: those that usually belong to this type first.
    let catalogue = device::catalogue(&version);
    let (relevant, other): (Vec<&Setting>, Vec<&Setting>) = catalogue.iter().partition(|s| {
        spec.kind == Kind::Unknown || device::relevance(&s.lua_key).contains(&spec.kind)
    });
    let forms: Rc<RefCell<Vec<Rc<FieldForm>>>> = Rc::default();
    for (settings, heading) in [
        (
            relevant,
            if spec.kind == Kind::Unknown {
                "Settings".to_owned()
            } else {
                format!("{} Settings", spec.kind.label())
            },
        ),
        (other, "Other Settings".to_owned()),
    ] {
        if settings.is_empty() {
            continue;
        }
        let fields = adw::PreferencesGroup::builder()
            .title(heading)
            .description(if spec.legacy {
                "Switch a setting on to write it into this block. Unset settings can reveal earlier blocks or defaults."
            } else {
                "Switch a setting on to override it for this device. Unset settings use your general input settings."
            })
            .build();
        fields.set_widget_name(if forms.borrow().is_empty() {
            "device-fields"
        } else {
            "device-other-fields"
        });
        host.append(&fields);
        for setting in settings {
            let key = setting.lua_key.clone();
            let set = spec.fields.get(&key);
            let row = adw::ExpanderRow::builder()
                .title(super::presentation::setting_name(&setting.id))
                .subtitle(gtk::glib::markup_escape_text(&match set {
                    Some(v) => short(super::presentation::value_text(v)),
                    None => "Not set".to_owned(),
                }))
                .show_enable_switch(true)
                .enable_expansion(set.is_some())
                .build();
            row.set_widget_name(&format!("device-field-{key}"));
            fields.add(&row);
            forms.borrow_mut().push(Rc::new(FieldForm {
                key,
                row: row.downgrade(),
                get: RefCell::new(None),
            }));
        }
    }
    // Read the match form and every built, switched-on setting into the
    // draft. `own` also takes every value its form yields (a layout form sets
    // the variants too); `remove` takes a setting out.
    let edit: Rc<EditFn> = {
        let id = id.clone();
        let (state, status, forms, name, kind) = (
            page.state.clone(),
            page.status.clone(),
            forms.clone(),
            name.clone(),
            kind.clone(),
        );
        Rc::new(move |own, remove| {
            if state.borrow().draft.version != version {
                return Err(
                    "The selected settings version changed; reopen the device editor".into(),
                );
            }
            let mut specs = current(&state);
            let spec = specs
                .iter_mut()
                .find(|s| s.id == id)
                .ok_or("Device declaration was removed")?;
            spec.name = name.text().into();
            spec.kind = *Kind::ALL
                .get(kind.selected() as usize)
                .ok_or("Choose a device type")?;
            let forms = forms.borrow();
            let on = |key: &str| forms.iter().any(|f| f.key == key && f.on());
            for form in forms.iter() {
                let mine = own == Some(form.key.as_str());
                if !mine && !form.on() {
                    continue;
                }
                let Some(get) = form.get.borrow().as_ref().map(|g| g()) else {
                    continue;
                };
                for (key, value) in get? {
                    if mine || key == form.key || on(&key) {
                        spec.fields.insert(key, value);
                    }
                }
            }
            if let Some(key) = remove {
                spec.fields.remove(key);
            }
            state.borrow_mut().replace_devices(specs)?;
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
    // Build a row's form once.
    let build: Rc<dyn Fn(&FieldForm)> = {
        let (window, registry, state) = (
            page.window.downgrade(),
            page.registry.clone(),
            page.state.clone(),
        );
        let (catalogue, act, id) = (catalogue.clone(), act.clone(), id.clone());
        Rc::new(move |form: &FieldForm| {
            if form.get.borrow().is_some() {
                return;
            }
            let (Some(window), Some(setting)) = (
                window.upgrade(),
                catalogue.iter().find(|s| s.lua_key == form.key),
            ) else {
                return;
            };
            let spec = current(&state)
                .into_iter()
                .find(|s| s.id == id)
                .unwrap_or_else(|| Spec::new("removed", ""));
            let body = inset();
            let get = device_forms::form(setting, &spec, &body, &window, registry.clone());
            let help = label(&if spec.legacy {
                format!(
                    "Native field {} · guided baseline {}",
                    hyprland_editor_core::legacy_device::native_key(&setting.lua_key),
                    setting.default_expression
                )
            } else {
                format!(
                    "{} · default {}",
                    setting.lua_key, setting.default_expression
                )
            });
            help.add_css_class("dim-label");
            body.append(&help);
            let apply = gtk::Button::with_label("Apply");
            apply.set_widget_name(&format!("device-field-apply-{}", form.key));
            apply.set_halign(gtk::Align::End);
            apply.add_css_class("suggested-action");
            body.append(&apply);
            {
                let (act, key) = (act.clone(), form.key.clone());
                apply.connect_clicked(move |_| act(Some(&key), None));
            }
            let Some(row) = form.row.upgrade() else {
                return;
            };
            row.add_row(&body);
            *form.get.borrow_mut() = Some(get);
        })
    };
    {
        let act = act.clone();
        apply_target.connect_clicked(move |_| act(None, None));
    }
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
    let list_changed = page.list_changed.clone();
    Rc::new(move || {
        edit(None, None)?;
        list_changed();
        Ok(())
    })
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
            show(&win, &state, &status, None);
        }
    });
}
pub(super) fn show(
    window: &impl IsA<gtk::Window>,
    state: &Shared,
    status: &gtk::Label,
    registry: Option<Arc<Registry>>,
) -> adw::Window {
    show_with_devices(
        window,
        state,
        status,
        registry,
        Arc::new(hyprland_editor_discovery::current_session_devices),
    )
}
fn show_with_devices(
    window: &impl IsA<gtk::Window>,
    state: &Shared,
    status: &gtk::Label,
    registry: Option<Arc<Registry>>,
    provider: super::detected_devices::Provider,
) -> adw::Window {
    let (win, root, content) = super::controls::editor_window(window, "Devices", 720);
    let intro = label("Settings for one keyboard, mouse, touchpad or tablet. Pick a device to edit it; the hardware itself is never changed.");
    intro.add_css_class("dim-label");
    content.append(&intro);
    let list = adw::PreferencesGroup::builder().title("Devices").build();
    list.set_widget_name("device-list");
    let undo = icon("edit-undo-symbolic", "Undo the last change", true);
    undo.set_widget_name("device-undo");
    list.set_header_suffix(Some(&undo));
    content.append(&list);
    let host = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.append(&host);
    let feedback = label("");
    feedback.set_widget_name("device-feedback");
    content.append(&feedback);
    let actions = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(1)
        .max_children_per_line(3)
        .column_spacing(6)
        .row_spacing(6)
        .build();
    let load = gtk::Button::with_label("Load Keyboard Choices");
    load.set_widget_name("device-load-keyboard");
    let native = state
        .borrow()
        .legacy_sources
        .contains_key(&state.borrow().draft.version);
    let review = gtk::Button::with_label(if native {
        "Review Device Config"
    } else {
        "Review Device Lua"
    });
    let save = gtk::Button::with_label("Save Draft");
    save.set_visible(
        window
            .upcast_ref::<gtk::Window>()
            .is::<adw::ApplicationWindow>(),
    );
    for b in [&load, &review, &save] {
        actions.insert(b, -1);
    }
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

    let registry = Rc::new(RefCell::new(registry));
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
    // Rebuild the list; with `all`, the selected device's page too.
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
        let (win, registry, open, provider) = (
            win.downgrade(),
            registry.clone(),
            open.clone(),
            provider.clone(),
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
            let specs = current(&state);
            if selected.get() >= specs.len() {
                selected.set(specs.len().saturating_sub(1));
            }
            let len = specs.len();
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
                    let mut specs = current(&state);
                    let fresh = || {
                        (0..)
                            .map(|n| format!("device-{n}"))
                            .find(|id| !specs.iter().any(|s| s.id == *id))
                            .unwrap()
                    };
                    let target = match op {
                        0 | 1 if specs.len() >= device::MAX_DEVICES => {
                            feedback.set_text("The device draft already has 128 declarations.");
                            return;
                        }
                        0 => {
                            let mut s = Spec::new(&fresh(), "new-device");
                            s.legacy = state
                                .borrow()
                                .legacy_sources
                                .contains_key(&state.borrow().draft.version);
                            specs.push(s);
                            specs.len() - 1
                        }
                        1 if index < specs.len() => {
                            let mut s = specs[index].clone();
                            s.id = fresh();
                            specs.insert(index + 1, s);
                            index + 1
                        }
                        2 if index < specs.len() => {
                            specs.remove(index);
                            index.min(specs.len().saturating_sub(1))
                        }
                        3 if index > 0 && index < specs.len() => {
                            specs.swap(index, index - 1);
                            index - 1
                        }
                        4 if index + 1 < specs.len() => {
                            specs.swap(index, index + 1);
                            index + 1
                        }
                        _ => return,
                    };
                    let result = state.borrow_mut().replace_devices(specs);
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
            for (i, spec) in specs.iter().enumerate() {
                let row = adw::ActionRow::builder()
                    .title(gtk::glib::markup_escape_text(&title(spec)))
                    .subtitle(gtk::glib::markup_escape_text(&summary(spec)))
                    .activatable(true)
                    .build();
                row.set_widget_name(&format!("device-row-{i}"));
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
                .title("Add Device")
                .activatable(true)
                .build();
            add.set_widget_name("device-add");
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
            *commit.borrow_mut() = specs.get(selected.get()).map(|spec| {
                details(
                    &host,
                    spec,
                    Page {
                        window: &window,
                        state: &state,
                        status: &status,
                        feedback: &feedback,
                        registry: registry.borrow().clone(),
                        provider: provider.clone(),
                        open: open.clone(),
                        rebuild,
                        list_changed,
                    },
                )
            });
            if specs.is_empty() {
                let empty = label(
                    "No devices yet. Add one to give a keyboard, mouse or tablet its own settings.",
                );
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
        // Weak: the button lives inside `content`.
        let (flush, feedback, cell, content) = (
            flush.clone(),
            feedback.downgrade(),
            fill_cell.clone(),
            content.downgrade(),
        );
        let win_weak = win.downgrade();
        load.connect_clicked(move |b| {
            let (Some(feedback), Some(content)) = (feedback.upgrade(), content.upgrade()) else {
                return;
            };
            if let Err(e) = flush() {
                feedback.set_text(&e);
                return;
            }
            b.set_sensitive(false);
            content.set_sensitive(false);
            feedback.set_text("Reading installed keyboard metadata…");
            let (button, content, win, feedback, registry, cell) = (
                b.downgrade(),
                content.downgrade(),
                win_weak.clone(),
                feedback.clone(),
                registry.clone(),
                cell.clone(),
            );
            workflow::background(read_registry, move |result: Result<Registry, String>| {
                if win.upgrade().is_none() {
                    return;
                }
                if let Some(b) = button.upgrade() {
                    b.set_sensitive(true);
                }
                if let Some(c) = content.upgrade() {
                    c.set_sensitive(true);
                }
                match result {
                    Ok(r) => {
                        feedback.set_text(&format!(
                            "Loaded {} layouts and {} option groups from installed evdev metadata. Hardware layout was not changed.",
                            r.layouts.len(),
                            r.groups.len()
                        ));
                        *registry.borrow_mut() = Some(Arc::new(r));
                        if let Some(fill) = cell.borrow().clone() {
                            fill(true);
                        }
                    }
                    Err(e) => feedback.set_text(&format!(
                        "Keyboard choices unavailable: {e}. Existing identifiers remain editable."
                    )),
                }
            });
        });
    }
    {
        let (state, flush, feedback) = (state.clone(), flush.clone(), feedback.clone());
        let weak = win.downgrade();
        review.connect_clicked(move |_| {
            if let Err(e) = flush() {
                feedback.set_text(&e);
                return;
            }
            let Some(parent) = weak.upgrade() else { return };
            let s = state.borrow();
            let specs = s
                .devices
                .get(&s.draft.version)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let native = if specs.is_empty() {
                s.legacy_sources.contains_key(&s.draft.version)
            } else {
                specs.iter().all(|s| s.legacy)
            };
            let text = if native {
                hyprland_editor_core::legacy_device::export(specs)
            } else if specs.iter().all(|s| !s.legacy) {
                device::export_lua(specs, &s.draft.version)
            } else {
                Err("Native and separate Lua device drafts need explicit format conversion. Save the project to retain both views.".into())
            };
            drop(s);
            match text {
                Ok(text) => {
                    super::text_export::review(
                        &parent,
                        if native {
                            "Review Device Config"
                        } else {
                            "Review Device Lua"
                        },
                        "Ordered device declaration fragment only. This must not replace a full configuration; reviewing never changes hardware.",
                        if native {
                            "devices-edited.conf"
                        } else {
                            "devices-edited.lua"
                        },
                        text,
                    );
                }
                Err(e) => {
                    let dialog = adw::MessageDialog::new(
                        Some(&parent),
                        Some("Cannot review device configuration"),
                        Some(&e),
                    );
                    dialog.add_response("close", "Close");
                    dialog.present();
                }
            }
        });
    }
    {
        let (flush, feedback) = (flush.clone(), feedback.clone());
        let parent = window.downgrade();
        save.connect_clicked(move |_| {
            if let Err(e) = flush() {
                feedback.set_text(&e);
                return;
            }
            if let Some(parent) = parent.upgrade() {
                if let Some(a) = parent
                    .upcast_ref::<gtk::Window>()
                    .downcast_ref::<adw::ApplicationWindow>()
                    .and_then(|w| w.lookup_action("save-draft"))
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
pub(super) fn test_detected_devices(parent: &adw::ApplicationWindow) {
    use hyprland_editor_discovery::{Device, DeviceCategory, DeviceSnapshot, SessionIdentity};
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
    fn named(window: &adw::Window, name: &str) -> gtk::Widget {
        find(window.upcast_ref(), name).unwrap_or_else(|| panic!("Widget {name}"))
    }
    fn wait(button: &gtk::Button) {
        let context = gtk::glib::MainContext::default();
        let start = std::time::Instant::now();
        while !button.is_sensitive() {
            while context.pending() {
                context.iteration(false);
            }
            assert!(start.elapsed() < std::time::Duration::from_secs(6));
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    let provider: super::detected_devices::Provider = Arc::new(|| {
        let mut devices = vec![];
        for (category, name, role, owner_name) in [
            (DeviceCategory::Keyboard, Some("my-keyboard"), None, None),
            (
                DeviceCategory::Tablet,
                None,
                Some("tabletPad"),
                Some("parent-tablet"),
            ),
            (DeviceCategory::Switch, Some("Lid Switch"), None, None),
            (
                DeviceCategory::Pointer,
                Some("touchpad-shaped-name"),
                None,
                None,
            ),
        ] {
            devices.push(Device {
                category,
                name: name.map(str::to_owned),
                role: role.map(str::to_owned),
                owner_name: owner_name.map(str::to_owned),
                layout: None,
                active_keymap: None,
            });
        }
        Ok(DeviceSnapshot {
            identity: SessionIdentity {
                signature: "private-device-fixture".into(),
                pid: std::process::id(),
                uid: unsafe { libc::geteuid() },
                start_ticks: 1,
                boot_id: "fixture".into(),
                binary_sha256: "0".repeat(64),
            },
            commit: "unmapped-fixture".into(),
            version: None,
            sampled_unix_ms: 0,
            duration_ms: 1,
            devices,
            unreported_categories: vec![],
        })
    });
    let state = super::initial_state();
    state
        .borrow_mut()
        .replace_devices(vec![Spec::new("fixture", "old-name")])
        .unwrap();
    let status = label("");
    let window = show_with_devices(parent, &state, &status, None, provider);
    named(&window, "device-target-section")
        .downcast::<adw::ExpanderRow>()
        .unwrap()
        .set_expanded(true);
    named(&window, "device-detected-section")
        .downcast::<gtk::Expander>()
        .unwrap()
        .set_expanded(true);
    let refresh = named(&window, "device-detect-refresh")
        .downcast::<gtk::Button>()
        .unwrap();
    let picker = named(&window, "device-detected-picker")
        .downcast::<gtk::DropDown>()
        .unwrap();
    let name = named(&window, "device-name")
        .downcast::<gtk::Entry>()
        .unwrap();
    let kind = named(&window, "device-kind")
        .downcast::<gtk::DropDown>()
        .unwrap();
    let generation = state.borrow().generation;
    refresh.emit_clicked();
    wait(&refresh);
    assert_eq!(picker.model().unwrap().n_items(), 5);
    assert_eq!(picker.selected(), 0);
    assert_eq!(name.text(), "old-name");
    assert_eq!(state.borrow().generation, generation);
    picker.set_selected(1);
    assert_eq!(name.text(), "my-keyboard");
    assert_eq!(Kind::ALL[kind.selected() as usize], Kind::Keyboard);
    assert_eq!(current(&state)[0].name, "old-name");
    picker.set_selected(2);
    assert_eq!(
        name.text(),
        "my-keyboard",
        "A parent name cannot become the pad's match"
    );
    picker.set_selected(3);
    assert_eq!(
        name.text(),
        "my-keyboard",
        "A switch is not a device override target"
    );
    picker.set_selected(4);
    assert_eq!(
        Kind::ALL[kind.selected() as usize],
        Kind::Pointer,
        "Do not infer touchpad hardware from its name"
    );
    // Exercise the real editor match action, not a simulated state mutation.
    fn update(widget: &gtk::Widget) -> Option<gtk::Button> {
        if let Some(button) = widget
            .downcast_ref::<gtk::Button>()
            .filter(|button| button.label().as_deref() == Some("Update Device Match"))
        {
            return Some(button.clone());
        }
        if let Some(expander) = widget.downcast_ref::<gtk::Expander>() {
            if let Some(found) = expander.child().and_then(|child| update(&child)) {
                return Some(found);
            }
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            if let Some(button) = update(&widget) {
                return Some(button);
            }
            child = widget.next_sibling();
        }
        None
    }
    update(window.upcast_ref()).unwrap().emit_clicked();
    // The page is rebuilt from the draft afterwards.
    for _ in 0..5 {
        let context = gtk::glib::MainContext::default();
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let refresh = named(&window, "device-detect-refresh")
        .downcast::<gtk::Button>()
        .unwrap();
    let picker = named(&window, "device-detected-picker")
        .downcast::<gtk::DropDown>()
        .unwrap();
    assert_eq!(current(&state)[0].name, "touchpad-shaped-name");
    assert_eq!(current(&state)[0].kind, Kind::Pointer);
    state.borrow_mut().undo_last();
    assert_eq!(current(&state)[0].name, "old-name");
    let (minimum, _, _, _) = window
        .content()
        .unwrap()
        .measure(gtk::Orientation::Horizontal, -1);
    assert!(minimum <= 350, "Detected-device UI needs {minimum}px");
    refresh.emit_clicked();
    state.borrow_mut().generation += 1;
    wait(&refresh);
    assert_eq!(picker.model().unwrap().n_items(), 1);
    assert!(named(&window, "device-detected-status")
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .contains("changed"));
    refresh.emit_clicked();
    window.destroy();
    wait(&refresh);
    assert_eq!(picker.model().unwrap().n_items(), 1);
    let error_window = show_with_devices(
        parent,
        &state,
        &status,
        None,
        Arc::new(|| Err("fixture unavailable".into())),
    );
    let refresh = named(&error_window, "device-detect-refresh")
        .downcast::<gtk::Button>()
        .unwrap();
    let generation = state.borrow().generation;
    refresh.emit_clicked();
    wait(&refresh);
    assert_eq!(state.borrow().generation, generation);
    assert!(named(&error_window, "device-detected-status")
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .contains("fixture unavailable"));
    error_window.destroy();
}

#[cfg(test)]
pub(super) fn test_editor(window: &adw::ApplicationWindow) {
    use super::test_support::descendants;
    fn click(win: &adw::Window, text: &str) {
        descendants(win.upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.label().as_deref() == Some(text))
            .unwrap_or_else(|| panic!("button {text}"))
            .emit_clicked();
    }
    fn click_in(root: &impl IsA<gtk::Widget>, text: &str) {
        descendants(root.upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.label().as_deref() == Some(text))
            .unwrap_or_else(|| panic!("button {text}"))
            .emit_clicked();
    }
    let xml = include_str!("../tests/fixtures/xkb-registry.xml");
    let registry = Arc::new(hyprland_editor_core::xkb::parse(xml).unwrap());
    let setting = device::catalogue(hyprland_editor_core::BASELINE)
        .into_iter()
        .find(|s| s.lua_key == "kb_rules")
        .unwrap();
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let value = hyprland_editor_core::Value::String("x".repeat(16384));
    let get = super::controls::form(&setting, Some(value.clone()), &panel);
    assert_eq!(get().unwrap(), value);
    for (key, value) in [
        (
            "tags",
            std::iter::repeat_n("tag", 129)
                .collect::<Vec<_>>()
                .join(","),
        ),
        (
            "kb_layout",
            std::iter::repeat_n("us", 17).collect::<Vec<_>>().join(","),
        ),
    ] {
        let mut spec = Spec::new("oversized", "keyboard");
        spec.fields
            .insert(key.into(), hyprland_editor_core::Value::String(value));
        let setting = device::catalogue(hyprland_editor_core::BASELINE)
            .into_iter()
            .find(|s| s.lua_key == key)
            .unwrap();
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let parent = adw::Window::new();
        let get = device_forms::form(&setting, &spec, &body, &parent, Some(registry.clone()));
        assert!(get().is_err());
        parent.destroy();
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
    fn within<T: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>, name: &str) -> T {
        descendants(root.upcast_ref())
            .into_iter()
            .find(|w| w.widget_name() == name)
            .unwrap_or_else(|| panic!("{name}"))
            .downcast()
            .unwrap_or_else(|_| panic!("{name} type"))
    }
    let row = |win: &adw::Window, key: &str| -> adw::ExpanderRow {
        within(win, &format!("device-field-{key}"))
    };
    let apply = |win: &adw::Window, key: &str| {
        within::<gtk::Button>(&row(win, key), &format!("device-field-apply-{key}")).emit_clicked();
        settle();
    };
    let feedback = |win: &adw::Window| within::<gtk::Label>(win, "device-feedback").text();
    let state = super::initial_state();
    let status = label("");
    let win = show(window, &state, &status, Some(registry.clone()));
    within::<adw::ActionRow>(&win, "device-add").emit_by_name::<()>("activated", &[]);
    settle();
    assert_eq!(current(&state).len(), 1);
    assert!(state.borrow().dirty());
    within::<adw::ExpanderRow>(&win, "device-target-section").set_expanded(true);
    within::<gtk::Entry>(&win, "device-name").set_text("Example USB keyboard");
    within::<gtk::DropDown>(&win, "device-kind").set_selected(1);
    click(&win, "Update Device Match");
    settle();
    assert_eq!(current(&state)[0].normalized_name(), "Example-USB-keyboard");
    let fields = device::catalogue(&state.borrow().draft.version);
    assert_eq!(fields.len(), 47);
    // A setting's switch puts its form's value into the draft.
    for setting in &fields {
        row(&win, &setting.lua_key).set_enable_expansion(true);
        settle();
        assert!(
            current(&state)[0].fields.contains_key(&setting.lua_key),
            "{}: {}",
            setting.id,
            feedback(&win)
        );
        // Opened rows stay open across the rebuild; close them to keep it small.
        row(&win, &setting.lua_key).set_expanded(false);
    }
    assert!(within::<adw::ActionRow>(&win, "device-row-0")
        .subtitle()
        .unwrap()
        .contains("47 settings"));
    // Newly discovered tablet-tool controls use the same draft/undo path.
    row(&win, "eraser_button_mode").set_expanded(true);
    within::<gtk::DropDown>(&row(&win, "eraser_button_mode"), "device-eraser-mode").set_selected(2);
    within::<gtk::SpinButton>(&row(&win, "eraser_button_mode"), "device-eraser-other-mode")
        .set_value(5.0);
    apply(&win, "eraser_button_mode");
    assert_eq!(
        current(&state)[0].fields["eraser_button_mode"],
        hyprland_editor_core::Value::Int(5)
    );
    within::<gtk::Button>(&win, "device-undo").emit_clicked();
    settle();
    assert_eq!(
        current(&state)[0].fields["eraser_button_mode"],
        hyprland_editor_core::Value::Int(0)
    );
    row(&win, "eraser_button_override").set_expanded(true);
    within::<gtk::DropDown>(&row(&win, "eraser_button_override"), "device-eraser-button")
        .set_selected(1);
    apply(&win, "eraser_button_override");
    assert_eq!(
        current(&state)[0].fields["eraser_button_override"],
        hyprland_editor_core::Value::Int(331)
    );
    row(&win, "pressure_range_min").set_expanded(true);
    within::<gtk::CheckButton>(&row(&win, "pressure_range_min"), "device-pressure-default")
        .set_active(false);
    within::<gtk::SpinButton>(&row(&win, "pressure_range_min"), "device-pressure-value")
        .set_value(0.25);
    apply(&win, "pressure_range_min");
    assert_eq!(
        current(&state)[0].fields["pressure_range_min"],
        hyprland_editor_core::Value::Float(0.25)
    );
    within::<gtk::CheckButton>(&row(&win, "pressure_range_min"), "device-pressure-default")
        .set_active(true);
    apply(&win, "pressure_range_min");
    assert_eq!(
        current(&state)[0].fields["pressure_range_min"],
        hyprland_editor_core::Value::Float(-1.0)
    );
    // Opening a preserved negative sentinel must not normalize it on its own.
    let setting = fields
        .iter()
        .find(|s| s.lua_key == "pressure_range_max")
        .unwrap();
    let mut sentinel = Spec::new("sentinel", "Pen");
    sentinel.fields.insert(
        "pressure_range_max".into(),
        hyprland_editor_core::Value::Float(-0.5),
    );
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let parent = adw::Window::new();
    let get = device_forms::form(setting, &sentinel, &body, &parent, None);
    assert_eq!(
        get().unwrap()["pressure_range_max"],
        hyprland_editor_core::Value::Float(-0.5)
    );
    parent.destroy();
    // The display's six decimal places do not silently round an untouched draft.
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let parent = adw::Window::new();
    sentinel.fields.insert(
        "pressure_range_max".into(),
        hyprland_editor_core::Value::Float(0.123456789),
    );
    let get = device_forms::form(setting, &sentinel, &body, &parent, None);
    assert_eq!(
        get().unwrap()["pressure_range_max"],
        hyprland_editor_core::Value::Float(0.123456789)
    );
    parent.destroy();
    row(&win, "accel_profile").set_expanded(true);
    within::<gtk::DropDown>(&row(&win, "accel_profile"), "device-acceleration-profile")
        .set_selected(3);
    click_in(&row(&win, "accel_profile"), "Add Curve Point");
    apply(&win, "accel_profile");
    assert_eq!(
        current(&state)[0].fields["accel_profile"],
        hyprland_editor_core::Value::String("custom 1 0 1 1".into())
    );
    row(&win, "scroll_points").set_expanded(true);
    within::<gtk::CheckButton>(&row(&win, "scroll_points"), "device-scroll-points")
        .set_active(true);
    apply(&win, "scroll_points");
    assert_eq!(
        current(&state)[0].fields["scroll_points"],
        hyprland_editor_core::Value::String("1 0 1".into())
    );
    row(&win, "tags").set_expanded(true);
    click_in(&row(&win, "tags"), "Add Tag");
    click_in(&row(&win, "tags"), "Add Tag");
    let tags: Vec<_> = descendants(row(&win, "tags").upcast_ref())
        .into_iter()
        .filter(|w| w.widget_name() == "device-tag")
        .map(|w| w.downcast::<gtk::Entry>().unwrap())
        .collect();
    tags[0].set_text("work");
    tags[1].set_text("test,tag");
    drop(tags);
    apply(&win, "tags");
    assert_eq!(
        current(&state)[0].fields["tags"],
        hyprland_editor_core::Value::String("work,test\\,tag".into())
    );
    // Linked layout builder stages both fields and preserves positional variants.
    row(&win, "kb_layout").set_expanded(true);
    click_in(&row(&win, "kb_layout"), "Add Keyboard Layout");
    apply(&win, "kb_layout");
    assert_eq!(
        current(&state)[0].fields["kb_layout"],
        hyprland_editor_core::Value::String("us,us".into())
    );
    assert_eq!(
        current(&state)[0].fields["kb_variant"],
        hyprland_editor_core::Value::String(",".into())
    );
    // Switching a setting off removes it, even when a linked form yields it.
    row(&win, "kb_variant").set_enable_expansion(false);
    settle();
    assert!(!current(&state)[0].fields.contains_key("kb_variant"));
    within::<gtk::Button>(&win, "device-undo").emit_clicked();
    settle();
    assert_eq!(
        current(&state)[0].fields["kb_variant"],
        hyprland_editor_core::Value::String(",".into())
    );
    // Single-selection XKB groups clear the earlier option when the next is selected.
    row(&win, "kb_options").set_expanded(true);
    let group = descendants(row(&win, "kb_options").upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Expander>().ok())
        .find(|e| e.label().as_deref() == Some("Caps Behavior"))
        .unwrap();
    group.set_expanded(true);
    let options: Vec<_> = descendants(group.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
        .collect();
    options[0].set_active(true);
    options[1].set_active(true);
    assert!(!options[0].is_active());
    drop(options);
    group.set_expanded(false);
    assert!(group.child().is_none());
    group.set_expanded(true);
    let reopened: Vec<_> = descendants(group.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
        .collect();
    assert!(!reopened[0].is_active());
    assert!(reopened[1].is_active());
    drop(reopened);
    drop(group);
    apply(&win, "kb_options");
    assert_eq!(
        current(&state)[0].fields["kb_options"],
        hyprland_editor_core::Value::String("caps:ctrl".into())
    );
    let tip = |win: &adw::Window, row: &str, tip: &str| {
        descendants(within::<gtk::Widget>(win, row).upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.tooltip_text().as_deref() == Some(tip))
            .unwrap_or_else(|| panic!("{tip}"))
            .emit_clicked();
        settle();
    };
    tip(&win, "device-row-0", "Duplicate");
    assert_eq!(current(&state).len(), 2);
    tip(&win, "device-row-1", "Move up");
    assert!(within::<adw::ActionRow>(&win, "device-row-0").has_css_class("selected-rule"));
    let before = current(&state);
    tip(&win, "device-row-0", "Remove");
    assert_eq!(current(&state).len(), 1);
    within::<gtk::Button>(&win, "device-undo").emit_clicked();
    settle();
    assert_eq!(current(&state), before);
    click(&win, "Review Device Lua");
    let review = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| w.title().as_deref() == Some("Review Device Lua"))
        .unwrap();
    let text = descendants(review.upcast_ref())
        .into_iter()
        .find_map(|w| w.downcast::<gtk::TextView>().ok())
        .unwrap();
    let buffer = text.buffer();
    let lua = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
    assert_eq!(
        hyprland_editor_core::lua::parse(
            &lua,
            &state.borrow().draft.version,
            &state.borrow().catalogue
        )
        .unwrap()
        .devices
        .len(),
        2
    );
    review.destroy();
    // The actual installed registry path is metadata only and is parsed in the worker.
    if std::path::Path::new("/usr/share/X11/xkb/rules/evdev.xml").is_file() {
        let load: gtk::Button = within(&win, "device-load-keyboard");
        load.emit_clicked();
        let start = std::time::Instant::now();
        while !load.is_sensitive() {
            while context.pending() {
                context.iteration(false);
            }
            assert!(start.elapsed() < std::time::Duration::from_secs(5));
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(feedback(&win).starts_with("Loaded "), "{}", feedback(&win));
        settle();
    }
    for setting in &fields {
        row(&win, &setting.lua_key).set_expanded(false);
    }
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
            assert!(min <= 360, "{} needs {min}px", setting.id);
            r.set_expanded(false);
        }
    }
    win.set_default_size(720, 760);
    row(&win, "kb_layout").set_expanded(true);
    settle();
    super::test_support::capture(&win, ".devices.png");
    row(&win, "kb_layout").set_expanded(false);
    row(&win, "pressure_range_max").set_expanded(true);
    settle();
    super::test_support::capture(&win, ".tablet-tool.png");
    let weak = within::<gtk::Widget>(&win, "device-details").downgrade();
    win.destroy();
    drop(win);
    settle();
    assert!(
        weak.upgrade().is_none(),
        "Device controls leaked after closing"
    );
}
