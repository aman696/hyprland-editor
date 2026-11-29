//! "Your Shortcuts": the binds the running Hyprland has, from `j/binds`, with
//! Disable / Restore and Replace… kept in the binding draft as `hl.unbind` and
//! `hl.bind` declarations (written to the overrides file by Replace My Config).
//! Hyprland reports only a Lua bind's dispatcher name, so Replace asks for the
//! new action instead of copying the old one.
use super::{label, monitors::choices, Shared};
use adw::prelude::*;
use hyprland_editor_core::{
    action::{self, Action},
    binding::{Bind, Chord, Draft},
};
use hyprland_editor_discovery::LiveBind;
use std::{cell::RefCell, rc::Rc};

type ActionGetter = Box<dyn Fn() -> Result<Action, String>>;

fn current(state: &Shared) -> Draft {
    let s = state.borrow();
    s.bindings
        .get(&s.draft.version)
        .cloned()
        .unwrap_or_default()
}

fn key(keys: &str) -> String {
    Chord::parse(keys).display_key()
}

/// Disable the config's bind on `keys` (an `hl.unbind`).
pub(super) fn disable(draft: &mut Draft, keys: &str) -> Result<(), String> {
    let chord = Chord::parse(keys);
    chord.validate_unbind()?;
    if !draft
        .unbinds
        .iter()
        .any(|u| u.display_key() == chord.display_key())
    {
        draft.unbinds.push(chord);
    }
    Ok(())
}

/// Undo Disable and Replace on `keys`: the config's own bind applies again.
pub(super) fn restore(draft: &mut Draft, keys: &str) {
    let key = key(keys);
    draft.unbinds.retain(|u| u.display_key() != key);
    let removed: Vec<String> = draft
        .binds
        .iter()
        .filter(|b| b.submap.is_none() && b.chord.display_key() == key)
        .map(|b| b.id.clone())
        .collect();
    draft.binds.retain(|b| !removed.contains(&b.id));
    draft.order.retain(|id| !removed.contains(id));
}

/// Bind `new_keys` to `action` in the overrides, disabling the config's bind
/// on `old_keys` (when replacing one) and any live bind already on `new_keys`.
pub(super) fn replace(
    draft: &mut Draft,
    old_keys: Option<&str>,
    new_keys: &str,
    action: Action,
    description: Option<String>,
    live: &[LiveBind],
    version: &str,
) -> Result<(), String> {
    let chord = Chord::parse(new_keys);
    chord.validate(version, false)?;
    let mut next = draft.clone();
    if let Some(old) = old_keys {
        disable(&mut next, old)?;
    }
    if live
        .iter()
        .any(|b| b.submap.is_empty() && key(&b.keys) == chord.display_key())
    {
        disable(&mut next, new_keys)?;
    }
    // A second replacement on the same keys replaces the first.
    let existing: Vec<String> = next
        .binds
        .iter()
        .filter(|b| b.submap.is_none() && b.chord.display_key() == chord.display_key())
        .map(|b| b.id.clone())
        .collect();
    next.binds.retain(|b| !existing.contains(&b.id));
    next.order.retain(|id| !existing.contains(id));
    let id = (0..)
        .map(|n| format!("override-{n}"))
        .find(|id| !next.order.contains(id))
        .expect("an unused id");
    let bind = Bind {
        id: id.clone(),
        chord,
        actions: vec![action],
        flags: Default::default(),
        description: description.filter(|d| !d.trim().is_empty()),
        description_alias: false,
        device: None,
        submap: None,
    };
    bind.validate(version)?;
    next.binds.push(bind);
    next.order.push(id);
    next.validate(version)?;
    *draft = next;
    Ok(())
}

fn commit(state: &Shared, status: &gtk::Label, draft: Draft) -> Result<(), String> {
    state.borrow_mut().replace_bindings(draft)?;
    super::summary(state, status);
    Ok(())
}

struct View {
    window: adw::Window,
    state: Shared,
    status: gtk::Label,
    message: gtk::Label,
    search: gtk::SearchEntry,
    changes: gtk::ListBox,
    config: gtk::ListBox,
    live: RefCell<Option<Vec<LiveBind>>>,
    /// Overrides mode: Disable and Replace write `hl.unbind`/`hl.bind` to the
    /// overrides file. A config edited directly changes binds in Edit Bindings.
    editable: bool,
}

/// Whether the edited source is this app's overrides file.
pub(super) fn overrides_mode(state: &Shared) -> bool {
    let s = state.borrow();
    s.source_origins
        .get(&s.draft.version)
        .is_some_and(|o| o.display_path().ends_with("/hyprland-editor.lua"))
}

fn row(title: &str, subtitle: &str) -> adw::ActionRow {
    adw::ActionRow::builder()
        .title(gtk::glib::markup_escape_text(title))
        .subtitle(gtk::glib::markup_escape_text(subtitle))
        .subtitle_lines(2)
        .build()
}

fn button(label: &str) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    button.set_valign(gtk::Align::Center);
    button.add_css_class("flat");
    button
}

impl View {
    fn act(self: &Rc<Self>, change: impl FnOnce(&mut Draft) -> Result<(), String>) {
        let mut draft = current(&self.state);
        let result = change(&mut draft).and_then(|()| commit(&self.state, &self.status, draft));
        if let Err(e) = result {
            self.message.set_text(&e);
        }
        self.render();
    }

    fn render(self: &Rc<Self>) {
        let draft = current(&self.state);
        let query = self.search.text().to_lowercase();
        let live = self.live.borrow().clone();
        let running = |keys: &str| {
            live.as_ref()
                .is_some_and(|l| l.iter().any(|b| key(&b.keys) == key(keys)))
        };
        while let Some(child) = self.changes.first_child() {
            self.changes.remove(&child);
        }
        self.changes.set_visible(self.editable);
        for chord in &draft.unbinds {
            let keys = chord.text();
            let state = match &live {
                None => "Disabled in your overrides.",
                Some(_) if running(&keys) => "Disabled in your overrides · still active until applied (or if your config writes these keys differently: Edit Keys)",
                Some(_) => "Disabled in your overrides · no longer active in Hyprland",
            };
            let r = row(&keys, state);
            let edit = button("Edit Keys…");
            let restore_b = button("Restore");
            r.add_suffix(&edit);
            r.add_suffix(&restore_b);
            let (view, k) = (self.clone(), keys.clone());
            restore_b.connect_clicked(move |_| {
                view.act(|d| {
                    restore(d, &k);
                    Ok(())
                })
            });
            let (view, k) = (self.clone(), keys.clone());
            edit.connect_clicked(move |_| view.edit_keys(&k));
            self.changes.append(&r);
        }
        for bind in draft.binds.iter().filter(|b| b.submap.is_none()) {
            let what = bind
                .description
                .clone()
                .or_else(|| {
                    bind.actions
                        .first()
                        .map(|a| super::bindings::action_name(&a.constructor))
                })
                .unwrap_or_default();
            let r = row(&bind.chord.text(), &format!("Your shortcut: {what}"));
            let remove = button("Remove");
            r.add_suffix(&remove);
            let (view, id) = (self.clone(), bind.id.clone());
            remove.connect_clicked(move |_| {
                view.act(|d| {
                    d.binds.retain(|b| b.id != id);
                    d.order.retain(|o| *o != id);
                    Ok(())
                })
            });
            self.changes.append(&r);
        }
        if self.changes.first_child().is_none() {
            self.changes.append(&row(
                "No changes yet",
                "Disable or replace a shortcut below.",
            ));
        }

        while let Some(child) = self.config.first_child() {
            self.config.remove(&child);
        }
        let Some(live) = live else {
            return;
        };
        let disabled = |keys: &str| draft.unbinds.iter().any(|u| u.display_key() == key(keys));
        for bind in &live {
            let what = match (&bind.description, bind.action.as_str()) {
                (Some(d), "Lua function") => d.clone(),
                (Some(d), a) => format!("{d} · {a}"),
                (None, a) => a.to_owned(),
            };
            let mut subtitle = what;
            if !bind.submap.is_empty() {
                subtitle = format!("{subtitle} · submap {}", bind.submap);
            }
            if !bind.flags.is_empty() {
                subtitle = format!("{subtitle} · {}", bind.flags.join(", "));
            }
            let haystack = format!("{} {subtitle}", bind.keys).to_lowercase();
            if !query.is_empty() && !haystack.contains(&query) {
                continue;
            }
            let r = row(&bind.keys, &subtitle);
            if bind.submap.is_empty() && self.editable {
                if disabled(&bind.keys) {
                    r.add_css_class("dim-label");
                    let restore_b = button("Restore");
                    r.add_suffix(&restore_b);
                    let (view, k) = (self.clone(), bind.keys.clone());
                    restore_b.connect_clicked(move |_| {
                        view.act(|d| {
                            restore(d, &k);
                            Ok(())
                        })
                    });
                } else {
                    let disable_b = button("Disable");
                    let replace_b = button("Replace…");
                    r.add_suffix(&disable_b);
                    r.add_suffix(&replace_b);
                    let (view, k) = (self.clone(), bind.keys.clone());
                    disable_b.connect_clicked(move |_| view.act(|d| disable(d, &k)));
                    let (view, k) = (self.clone(), bind.keys.clone());
                    replace_b.connect_clicked(move |_| view.replace_dialog(Some(&k)));
                }
            }
            self.config.append(&r);
        }
    }

    fn load(self: &Rc<Self>) {
        self.message
            .set_text("Reading shortcuts from your running Hyprland…");
        let view = Rc::downgrade(self);
        super::workflow::background(
            hyprland_editor_discovery::current_session_binds,
            move |result| {
                let Some(view) = view.upgrade() else { return };
                match result {
                    Ok(snapshot) => {
                        view.message.set_text(&format!(
                            "{} shortcuts in your running Hyprland. Lua function binds show only that they run Lua; Replace asks for the new action.",
                            snapshot.binds.len()
                        ));
                        *view.live.borrow_mut() = Some(snapshot.binds);
                    }
                    Err(e) => view
                        .message
                        .set_text(&format!("Cannot read shortcuts from Hyprland: {e}")),
                }
                view.render();
            },
        );
    }

    fn edit_keys(self: &Rc<Self>, old: &str) {
        let dialog = adw::MessageDialog::new(
            Some(&self.window),
            Some("Keys to disable"),
            Some("Hyprland matches these ignoring case and spaces, but not modifier order. Write them the way your config does, e.g. Super+Shift+Q."),
        );
        let entry = gtk::Entry::builder().text(old).build();
        dialog.set_extra_child(Some(&entry));
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("save", "Save");
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        let (view, old) = (self.clone(), old.to_owned());
        dialog.connect_response(Some("save"), move |_, _| {
            let new = entry.text().to_string();
            view.act(|d| {
                let k = key(&old);
                d.unbinds.retain(|u| u.display_key() != k);
                disable(d, &new)
            });
        });
        dialog.present();
    }

    fn replace_dialog(self: &Rc<Self>, old: Option<&str>) {
        let version = self.state.borrow().draft.version.clone();
        let (dialog, root, content) = super::controls::editor_window(
            &self.window,
            if old.is_some() {
                "Replace Shortcut"
            } else {
                "Add Shortcut"
            },
            520,
        );
        dialog.set_default_height(560);
        content.append(&label(&match old {
            Some(keys) => format!("Your config's {keys} is disabled and these keys run the action below instead. Hyprland does not report the old action, so choose it here."),
            None => "A new shortcut in your overrides. If your config already uses these keys, that bind is disabled.".into(),
        }));
        content.append(&label("Keys"));
        let keys = gtk::Entry::builder()
            .text(old.unwrap_or("SUPER + "))
            .build();
        content.append(&keys);
        content.append(&label("Action"));
        let defs = action::catalogue(&version);
        let names: Vec<String> = defs
            .iter()
            .map(|d| super::bindings::action_name(&d.name))
            .collect();
        let start = defs.iter().position(|d| d.name == "exec_cmd").unwrap_or(0);
        let kind = choices(
            &content,
            &names.iter().map(String::as_str).collect::<Vec<_>>(),
            start as u32,
        );
        let fields = gtk::Box::new(gtk::Orientation::Vertical, 8);
        content.append(&fields);
        let getter: Rc<RefCell<Option<ActionGetter>>> = Rc::new(RefCell::new(None));
        let render = {
            let (fields, getter, defs, version) = (
                fields.clone(),
                getter.clone(),
                defs.clone(),
                version.clone(),
            );
            Rc::new(move |index: usize| {
                while let Some(child) = fields.first_child() {
                    fields.remove(&child);
                }
                *getter.borrow_mut() = Some(super::bind_forms::action(
                    &fields,
                    &Action::new(&defs[index]),
                    &version,
                ));
            })
        };
        render(start);
        let r = render.clone();
        kind.connect_selected_notify(move |k| r(k.selected() as usize));
        content.append(&label("Description (optional)"));
        let description = gtk::Entry::new();
        content.append(&description);
        let error = label("");
        error.add_css_class("error");
        content.append(&error);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.set_halign(gtk::Align::End);
        let cancel = gtk::Button::with_label("Cancel");
        let save = gtk::Button::with_label("Save Shortcut");
        save.add_css_class("suggested-action");
        actions.append(&cancel);
        actions.append(&save);
        content.append(&actions);
        root.append(
            &gtk::ScrolledWindow::builder()
                .child(&content)
                .vexpand(true)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .build(),
        );
        dialog.set_content(Some(&root));
        let d = dialog.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(d) = d.upgrade() {
                d.close();
            }
        });
        let (view, old, d) = (self.clone(), old.map(str::to_owned), dialog.downgrade());
        save.connect_clicked(move |_| {
            let action = match getter.borrow().as_ref().map(|g| g()) {
                Some(Ok(action)) => action,
                Some(Err(e)) => {
                    error.set_text(&e);
                    return;
                }
                None => return,
            };
            let live = view.live.borrow().clone().unwrap_or_default();
            let text = description.text().to_string();
            let mut draft = current(&view.state);
            match replace(
                &mut draft,
                old.as_deref(),
                &keys.text(),
                action,
                Some(text),
                &live,
                &version,
            )
            .and_then(|()| commit(&view.state, &view.status, draft))
            {
                Ok(()) => {
                    view.render();
                    if let Some(d) = d.upgrade() {
                        d.close();
                    }
                }
                Err(e) => error.set_text(&e),
            }
        });
        dialog.present();
    }
}

/// Open the window; `live` seeds the list instead of reading Hyprland (tests).
pub(super) fn show(
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
    live: Option<Vec<LiveBind>>,
) -> adw::Window {
    let editable = overrides_mode(state);
    let (win, root, content) = super::controls::editor_window(window, "Your Shortcuts", 760);
    let intro = label(if editable {
        "Shortcuts your running Hyprland has. Disable or replace them here; the changes go to your draft and are written to your overrides file with Review Source Copy → Replace My Config. Try Live applies them for a test."
    } else {
        "Shortcuts your running Hyprland has, for reference. Your config is edited directly, so change its binds in Edit Bindings, where they keep their real actions. (Disabling and replacing here is for overrides mode, used with configs built by code.)"
    });
    intro.add_css_class("dim-label");
    content.append(&intro);
    if !editable {
        let edit = gtk::Button::with_label("Edit Bindings…");
        edit.set_halign(gtk::Align::Start);
        edit.add_css_class("suggested-action");
        let w = window.downgrade();
        edit.connect_clicked(move |b| {
            if let Some(w) = w.upgrade() {
                WidgetExt::activate_action(&w, "win.bindings", None).ok();
            }
            if let Some(win) = b.root().and_downcast::<gtk::Window>() {
                win.close();
            }
        });
        content.append(&edit);
    }
    let message = label("");
    content.append(&message);
    let tools = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let search = gtk::SearchEntry::builder()
        .placeholder_text("Filter shortcuts")
        .hexpand(true)
        .build();
    let add = gtk::Button::with_label("Add Shortcut…");
    let refresh = gtk::Button::with_label("Refresh");
    tools.append(&search);
    add.set_visible(editable);
    tools.append(&add);
    tools.append(&refresh);
    content.append(&tools);
    let changes_title = label("Your changes");
    changes_title.add_css_class("heading");
    changes_title.set_visible(editable);
    content.append(&changes_title);
    let changes = gtk::ListBox::new();
    changes.add_css_class("boxed-list");
    changes.set_selection_mode(gtk::SelectionMode::None);
    content.append(&changes);
    let config_title = label("From your config");
    config_title.add_css_class("heading");
    content.append(&config_title);
    let config = gtk::ListBox::new();
    config.add_css_class("boxed-list");
    config.set_selection_mode(gtk::SelectionMode::None);
    content.append(&config);
    root.append(
        &gtk::ScrolledWindow::builder()
            .child(&content)
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build(),
    );
    win.set_content(Some(&root));
    let seeded = live.is_some();
    let view = Rc::new(View {
        window: win.clone(),
        state: state.clone(),
        status: status.clone(),
        message,
        search: search.clone(),
        changes,
        config,
        live: RefCell::new(live),
        editable,
    });
    let v = view.clone();
    search.connect_search_changed(move |_| v.render());
    let v = view.clone();
    add.connect_clicked(move |_| v.replace_dialog(None));
    let v = view.clone();
    refresh.connect_clicked(move |_| v.load());
    view.render();
    if !seeded {
        view.load();
    }
    // The view lives as long as the window.
    let keep = RefCell::new(Some(view));
    win.connect_destroy(move |_| {
        keep.borrow_mut().take();
    });
    win.present();
    win
}

pub(super) fn connect(
    button: &gtk::Button,
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
) {
    let (window, state, status) = (window.downgrade(), state.clone(), status.clone());
    button.connect_clicked(move |_| {
        if let Some(window) = window.upgrade() {
            show(&window, &state, &status, None);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyprland_editor_core::BASELINE;

    fn live(keys: &str) -> LiveBind {
        LiveBind {
            keys: keys.into(),
            submap: String::new(),
            description: None,
            action: "Lua function".into(),
            flags: vec![],
        }
    }

    #[test]
    fn disable_replace_and_restore_shape_the_overrides() {
        let exec = Action::new(action::find("exec_cmd", BASELINE).unwrap());
        let config = [live("SUPER + Q"), live("SUPER + T")];
        let mut draft = Draft::default();
        disable(&mut draft, "SUPER + E").unwrap();
        disable(&mut draft, "super+e").unwrap();
        assert_eq!(draft.unbinds.len(), 1);
        // Replace SUPER + Q: the old bind is disabled, the new one added.
        let mut command = exec.clone();
        command.fields.insert(
            "cmd".into(),
            hyprland_editor_core::Value::String("foot".into()),
        );
        let command = if command.validate(BASELINE).is_ok() {
            command
        } else {
            exec.clone()
        };
        replace(
            &mut draft,
            Some("SUPER + Q"),
            "SUPER + Q",
            command.clone(),
            Some("Terminal".into()),
            &config,
            BASELINE,
        )
        .unwrap();
        // Moving it to keys the config already uses disables those too.
        replace(
            &mut draft,
            None,
            "SUPER + T",
            command.clone(),
            None,
            &config,
            BASELINE,
        )
        .unwrap();
        let unbound: Vec<_> = draft.unbinds.iter().map(|c| c.text()).collect();
        assert_eq!(unbound, ["SUPER + E", "SUPER + Q", "SUPER + T"]);
        assert_eq!(draft.binds.len(), 2);
        // Replacing the same keys again keeps one bind.
        replace(
            &mut draft,
            Some("SUPER + Q"),
            "SUPER + Q",
            command,
            None,
            &config,
            BASELINE,
        )
        .unwrap();
        assert_eq!(draft.binds.len(), 2);
        let lua = draft.export_lua(BASELINE).unwrap();
        assert!(
            lua.starts_with(
                "hl.unbind(\"SUPER + E\")\nhl.unbind(\"SUPER + Q\")\nhl.unbind(\"SUPER + T\")\n"
            ),
            "{lua}"
        );
        // The export imports back to the same draft.
        let parsed =
            hyprland_editor_core::lua::parse(&lua, BASELINE, &hyprland_editor_core::catalogue())
                .unwrap();
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        assert_eq!(parsed.bindings.unbinds, draft.unbinds);
        assert_eq!(parsed.bindings.binds.len(), 2);
        // Restore removes the unbind and the replacement.
        restore(&mut draft, "super + q");
        assert_eq!(draft.unbinds.len(), 2);
        assert_eq!(draft.binds.len(), 1);
        assert!(draft.validate(BASELINE).is_ok());
        assert!(replace(
            &mut draft,
            None,
            "NOTAKEY + ",
            exec,
            None,
            &config,
            BASELINE
        )
        .is_err());
    }
}
