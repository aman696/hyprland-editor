//! Ordered native legacy shortcut editing. All operations change private drafts only.
use super::{label, monitors::compact, Shared};
use adw::prelude::*;
use hyprland_editor_core::{
    binding,
    legacy_binding::{self, Chord, Draft, Entry},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
type GetEntry = Box<dyn Fn() -> Result<Entry, String>>;
fn field(panel: &gtk::Box, title: &str, value: &str, name: &str) -> gtk::Entry {
    panel.append(&label(title));
    let input = gtk::Entry::builder().text(value).max_length(16384).build();
    input.set_widget_name(name);
    input.update_property(&[gtk::accessible::Property::Label(title)]);
    panel.append(&input);
    input
}
fn select(panel: &gtk::Box, title: &str, names: &[&str], index: u32, name: &str) -> gtk::DropDown {
    panel.append(&label(title));
    let input = gtk::DropDown::from_strings(names);
    compact(&input);
    input.set_enable_search(true);
    input.set_selected(index);
    input.set_widget_name(name);
    input.update_property(&[gtk::accessible::Property::Label(title)]);
    panel.append(&input);
    input
}
/// One part of an entry's form as an expander row in its own boxed list.
fn section(panel: &gtk::Box, title: &str, expanded: bool) -> gtk::Box {
    let fields = gtk::Box::new(gtk::Orientation::Vertical, 6);
    fields.set_margin_top(10);
    fields.set_margin_bottom(12);
    fields.set_margin_start(12);
    fields.set_margin_end(12);
    let row = adw::ExpanderRow::builder()
        .title(gtk::glib::markup_escape_text(title))
        .expanded(expanded)
        .build();
    row.add_row(&fields);
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .build();
    list.add_css_class("boxed-list");
    list.append(&row);
    panel.append(&list);
    fields
}
fn tokens(
    panel: &gtk::Box,
    title: &'static str,
    values: &[String],
    limit: usize,
) -> Box<dyn Fn() -> Vec<String>> {
    panel.append(&label(title));
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 6);
    panel.append(&rows);
    let inputs = Rc::new(RefCell::new(Vec::<gtk::Entry>::new()));
    let add: Rc<dyn Fn(&str)> = Rc::new({
        let rows = rows.downgrade();
        let inputs = inputs.clone();
        move |value| {
            let Some(rows) = rows.upgrade() else {
                return;
            };
            if inputs.borrow().len() >= limit {
                return;
            }
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let input = gtk::Entry::builder()
                .text(value)
                .hexpand(true)
                .max_length(4096)
                .build();
            input.update_property(&[gtk::accessible::Property::Label(title)]);
            let remove = gtk::Button::from_icon_name("list-remove-symbolic");
            remove.set_tooltip_text(Some("Remove item"));
            row.append(&input);
            row.append(&remove);
            rows.append(&row);
            inputs.borrow_mut().push(input.clone());
            let inputs = Rc::downgrade(&inputs);
            let rows = rows.downgrade();
            let row = row.downgrade();
            let input = input.downgrade();
            remove.connect_clicked(move |_| {
                if let (Some(inputs), Some(rows), Some(row), Some(input)) = (
                    inputs.upgrade(),
                    rows.upgrade(),
                    row.upgrade(),
                    input.upgrade(),
                ) {
                    inputs.borrow_mut().retain(|old| *old != input);
                    rows.remove(&row);
                }
            });
        }
    });
    for value in values {
        add(value);
    }
    let button = gtk::Button::with_label("Add Item");
    panel.append(&button);
    button.connect_clicked(move |_| add(""));
    Box::new(move || {
        inputs
            .borrow()
            .iter()
            .map(|input| input.text().to_string())
            .collect()
    })
}
fn chord(
    panel: &gtk::Box,
    initial: &Chord,
    multi_allowed: bool,
) -> Box<dyn Fn() -> Result<Chord, String>> {
    let mode = select(
        panel,
        "Shortcut matching",
        if multi_allowed {
            &["Modifier masks and one key", "Multiple key symbols"]
        } else {
            &["Modifier masks and one key"]
        },
        u32::from(initial.multi),
        "legacy-bind-chord-mode",
    );
    let normal = gtk::Box::new(gtk::Orientation::Vertical, 6);
    panel.append(&normal);
    let base = binding::Chord {
        tokens: if initial.multi {
            vec!["Return".into()]
        } else {
            initial
                .modifiers
                .iter()
                .chain(&initial.keys)
                .cloned()
                .collect()
        },
    };
    let get_normal = super::bind_forms::legacy_chord(&normal, &base);
    let multi = gtk::Box::new(gtk::Orientation::Vertical, 6);
    panel.append(&multi);
    multi.append(&label("One XKB symbol per item, such as Control_L or Return. Up to eight modifiers and eight keys; no separator syntax is needed."));
    let get_mods = tokens(
        &multi,
        "Modifier symbols",
        if initial.multi {
            &initial.modifiers
        } else {
            &[]
        },
        8,
    );
    let get_keys = tokens(
        &multi,
        "Key symbols",
        if initial.multi { &initial.keys } else { &[] },
        8,
    );
    normal.set_visible(!initial.multi);
    multi.set_visible(initial.multi);
    let n = normal.downgrade();
    let m = multi.downgrade();
    mode.connect_selected_notify(move |choice| {
        if let Some(n) = n.upgrade() {
            n.set_visible(choice.selected() == 0);
        }
        if let Some(m) = m.upgrade() {
            m.set_visible(choice.selected() == 1);
        }
    });
    Box::new(move || {
        let result = if mode.selected() == 1 {
            Chord {
                modifiers: get_mods(),
                keys: get_keys(),
                multi: true,
            }
        } else {
            let native = get_normal()?;
            let (modifiers, keys) = native
                .tokens
                .into_iter()
                .partition(|v| binding::MODIFIERS.contains(&v.as_str()));
            Chord {
                modifiers,
                keys,
                multi: false,
            }
        };
        result.validate()?;
        Ok(result)
    })
}
pub(super) fn action_name(name: &str) -> &str {
    match name {
        "exec" => "Run command",
        "execr" => "Run raw command",
        "killactive" => "Close active window",
        "forcekillactive" => "Force close active window",
        "closewindow" => "Close matching window",
        "killwindow" => "Kill matching window",
        "signal" => "Signal active window",
        "signalwindow" => "Signal matching window",
        "togglefloating" => "Toggle floating",
        "setfloating" => "Make floating",
        "settiled" => "Make tiled",
        "workspace" => "Switch workspace",
        "renameworkspace" => "Rename workspace",
        "fullscreen" => "Toggle fullscreen",
        "fullscreenstate" => "Set fullscreen state",
        "movetoworkspace" => "Move to workspace",
        "movetoworkspacesilent" => "Move to workspace silently",
        "pseudo" => "Toggle pseudotiling",
        "movefocus" => "Focus by direction",
        "movewindow" => "Move window by direction",
        "swapwindow" => "Swap windows",
        "centerwindow" => "Center window",
        "togglegroup" => "Toggle window group",
        "changegroupactive" => "Change active group window",
        "movegroupwindow" => "Reorder group window",
        "focusmonitor" => "Focus monitor",
        "movecursortocorner" => "Move cursor to corner",
        "movecursor" => "Move cursor",
        "workspaceopt" => "Change workspace option",
        "exit" => "Exit session",
        "movecurrentworkspacetomonitor" => "Move current workspace to monitor",
        "focusworkspaceoncurrentmonitor" => "Focus workspace on current monitor",
        "moveworkspacetomonitor" => "Move workspace to monitor",
        "togglespecialworkspace" => "Toggle special workspace",
        "forcerendererreload" => "Reload renderer",
        "resizeactive" => "Resize active window",
        "moveactive" => "Move active window",
        "cyclenext" => "Cycle window focus",
        "focuswindowbyclass" => "Focus window by class",
        "focuswindow" => "Focus matching window",
        "tagwindow" => "Change window tags",
        "toggleswallow" => "Toggle swallowing",
        "submap" => "Switch shortcut submap",
        "pass" => "Pass key to window",
        "sendshortcut" => "Send shortcut",
        "sendkeystate" => "Send key state",
        "layoutmsg" => "Send layout message",
        "dpms" => "Change display power",
        "movewindowpixel" => "Move matching window",
        "resizewindowpixel" => "Resize matching window",
        "swapnext" => "Swap with next window",
        "swapactiveworkspaces" => "Swap active workspaces",
        "pin" => "Toggle pinned window",
        "mouse" => "Mouse window operation",
        "bringactivetotop" => "Raise active window",
        "alterzorder" => "Change window stacking",
        "focusurgentorlast" => "Focus urgent or last window",
        "focuscurrentorlast" => "Focus current or last window",
        "lockgroups" => "Lock window groups",
        "lockactivegroup" => "Lock active group",
        "moveintogroup" => "Move into a group",
        "moveoutofgroup" => "Move out of a group",
        "movewindoworgroup" => "Move window or group",
        "moveintoorcreategroup" => "Move into or create group",
        "setignoregrouplock" => "Change group lock handling",
        "denywindowfromgroup" => "Change group admission",
        "event" => "Send custom event",
        "global" => "Activate global shortcut",
        "setprop" => "Set window property",
        "forceidle" => "Force idle state",
        "releaseinputcapture" => "Release input capture",
        _ => name,
    }
}
pub(super) fn argument(
    panel: &gtk::Box,
    dispatcher: &str,
    initial: &str,
) -> Box<dyn Fn() -> String> {
    // Preserve exact existing arguments; choosing a preset is always explicit.
    let presets: &[(&str, &str)] = match dispatcher {
        "movefocus"
        | "movewindow"
        | "swapwindow"
        | "moveintogroup"
        | "movewindoworgroup"
        | "moveintoorcreategroup" => &[("Left", "l"), ("Right", "r"), ("Up", "u"), ("Down", "d")],
        "dpms" => &[("Turn on", "on"), ("Turn off", "off"), ("Toggle", "toggle")],
        "mouse" => &[
            ("Move window", "movewindow"),
            ("Resize window", "resizewindow"),
        ],
        "submap" => &[("Global shortcuts", "reset")],
        _ => &[],
    };
    let exact = field(
        panel,
        match dispatcher {
            "exec" | "execr" => "Command (stored without running)",
            "submap" => "Target submap",
            "workspace" | "movetoworkspace" | "movetoworkspacesilent" => "Workspace selector",
            _ => "Action argument",
        },
        initial,
        "legacy-bind-argument",
    );
    if !presets.is_empty() {
        let mut names = vec!["Choose a value…"];
        names.extend(presets.iter().map(|(label, _)| *label));
        let pick = select(
            panel,
            "Quick choices",
            &names,
            0,
            "legacy-bind-argument-preset",
        );
        let exact = exact.downgrade();
        pick.connect_selected_notify(move |pick| {
            if let Some((_, value)) = presets.get(pick.selected().wrapping_sub(1) as usize) {
                if let Some(exact) = exact.upgrade() {
                    exact.set_text(value);
                }
            }
        });
    }
    Box::new(move || exact.text().into())
}
fn form(panel: &gtk::Box, entry: &Entry) -> GetEntry {
    match entry {
        Entry::Submap { name, reset } => {
            let panel = &section(panel, "Submap Switch", true);
            let global = gtk::CheckButton::with_label("Global shortcuts / reset");
            global.set_active(name.is_empty());
            panel.append(&global);
            let name = field(panel, "Submap name", name, "legacy-submap-name");
            name.set_sensitive(!global.is_active());
            let weak = name.downgrade();
            global.connect_toggled(move |b| {
                if let Some(name) = weak.upgrade() {
                    name.set_sensitive(!b.is_active());
                }
            });
            let has = gtk::CheckButton::with_label("Specify automatic reset target");
            has.set_active(reset.is_some());
            panel.append(&has);
            let reset = field(
                panel,
                "Reset target",
                reset.as_deref().unwrap_or(""),
                "legacy-submap-reset",
            );
            panel.append(&label("This switches the scope of following bindings. It does not create a nested callback. Reset returns following declarations to global shortcuts."));
            Box::new(move || {
                Ok(Entry::Submap {
                    name: if global.is_active() {
                        String::new()
                    } else {
                        name.text().into()
                    },
                    reset: has.is_active().then(|| reset.text().into()),
                })
            })
        }
        Entry::Unbind {
            all,
            chord: initial,
        } => {
            let panel = &section(panel, "Unbind", true);
            let all_check =
                gtk::CheckButton::with_label("Remove all previously registered shortcuts");
            all_check.set_active(*all);
            panel.append(&all_check);
            let fields = gtk::Box::new(gtk::Orientation::Vertical, 6);
            fields.set_sensitive(!*all);
            panel.append(&fields);
            let weak = fields.downgrade();
            all_check.connect_toggled(move |b| {
                if let Some(fields) = weak.upgrade() {
                    fields.set_sensitive(!b.is_active());
                }
            });
            let default_chord = Chord {
                keys: vec!["Return".into()],
                ..Default::default()
            };
            let get = chord(&fields, if *all { &default_chord } else { initial }, false);
            panel.append(&label("A specific unbind matches across all submaps. This only stages a declaration; shortcuts on your desktop are unchanged."));
            Box::new(move || {
                Ok(Entry::Unbind {
                    all: all_check.is_active(),
                    chord: if all_check.is_active() {
                        Chord::default()
                    } else {
                        get()?
                    },
                })
            })
        }
        Entry::Bind {
            chord: initial,
            flags,
            description,
            device,
            dispatcher,
            argument: initial_arg,
        } => {
            let shortcut = section(panel, &format!("Shortcut · {}", initial.text()), false);
            let get_chord = chord(&shortcut, initial, true);
            let options = section(panel, "Behavior and device filters", false);
            let flags = legacy_binding::FLAGS
                .iter()
                .map(|(flag, title)| {
                    let check = gtk::CheckButton::with_label(title);
                    check.set_active(flags.contains(flag));
                    options.append(&check);
                    (*flag, check)
                })
                .collect::<Vec<_>>();
            let has_description = gtk::CheckButton::with_label("Include description");
            has_description.set_active(description.is_some());
            options.append(&has_description);
            let description = field(
                &options,
                "Description",
                description.as_deref().unwrap_or(""),
                "legacy-bind-description",
            );
            let has_device = gtk::CheckButton::with_label("Filter devices");
            has_device.set_active(device.is_some());
            options.append(&has_device);
            let device_mode = select(
                &options,
                "Device matching",
                &["Only listed devices", "Except listed devices"],
                u32::from(device.as_ref().is_some_and(|d| !d.inclusive)),
                "legacy-bind-device-mode",
            );
            let device_items = tokens(
                &options,
                "Device names or tags",
                device.as_ref().map_or(&[], |d| d.items.as_slice()),
                128,
            );
            let does = section(panel, &format!("Does · {}", action_name(dispatcher)), true);
            let panel = &does;
            let names = legacy_binding::dispatchers();
            let dispatch = select(
                panel,
                "Action",
                &names
                    .iter()
                    .map(|name| format!("{} ({name})", action_name(name)))
                    .collect::<Vec<_>>()
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                names.iter().position(|n| n == dispatcher).unwrap_or(0) as u32,
                "legacy-bind-dispatcher",
            );
            let args = gtk::Box::new(gtk::Orientation::Vertical, 6);
            panel.append(&args);
            let getter = Rc::new(RefCell::new(argument(&args, dispatcher, initial_arg)));
            let weak = args.downgrade();
            let getter_c = getter.clone();
            dispatch.connect_selected_notify(move |choice| {
                if let Some(args) = weak.upgrade() {
                    while let Some(child) = args.first_child() {
                        args.remove(&child);
                    }
                    *getter_c.borrow_mut() = argument(
                        &args,
                        &legacy_binding::dispatchers()[choice.selected() as usize],
                        "",
                    );
                }
            });
            Box::new(move || {
                Ok(Entry::Bind {
                    chord: get_chord()?,
                    flags: flags
                        .iter()
                        .filter(|(_, c)| c.is_active())
                        .map(|(f, _)| *f)
                        .collect(),
                    description: has_description
                        .is_active()
                        .then(|| description.text().into()),
                    device: has_device.is_active().then(|| binding::DeviceFilter {
                        inclusive: device_mode.selected() == 0,
                        items: device_items(),
                    }),
                    dispatcher: legacy_binding::dispatchers()[dispatch.selected() as usize].clone(),
                    argument: (getter.borrow())(),
                })
            })
        }
    }
}
fn current(state: &Shared) -> Draft {
    let s = state.borrow();
    s.bindings
        .get(&s.draft.version)
        .and_then(|d| d.legacy.clone())
        .unwrap_or_default()
}
fn commit(state: &Shared, draft: Draft, status: &gtk::Label, feedback: &gtk::Label) -> bool {
    let mut s = state.borrow_mut();
    let mut combined = s
        .bindings
        .get(&s.draft.version)
        .cloned()
        .unwrap_or_default();
    combined.legacy = Some(draft);
    let result = s.replace_bindings(combined);
    drop(s);
    match result {
        Ok(()) => {
            super::summary(state, status);
            feedback.set_text("Shortcut draft updated; no action was executed.");
            true
        }
        Err(e) => {
            feedback.set_text(&e);
            false
        }
    }
}
fn review_upgrade(
    parent: &adw::Window,
    state: &Shared,
    status: &gtk::Label,
    feedback: &gtk::Label,
    upgrade: &gtk::Button,
    refresh: Rc<dyn Fn()>,
) {
    let literal = current(state);
    if literal.local_variables {
        return;
    }
    let s = state.borrow();
    let Some(doc) = s.legacy_sources.get(&s.draft.version) else {
        return;
    };
    let source = doc.content.clone();
    let epoch = s.generation;
    drop(s);
    upgrade.set_sensitive(false);
    let busy = upgrade.downgrade();
    let parent = parent.downgrade();
    let state = state.clone();
    let status = status.downgrade();
    let feedback = feedback.downgrade();
    super::workflow::background(
        move || {
            super::worker::run(super::worker::Request::ExpandLegacyBindings {
                source,
                draft: literal,
            })
        },
        move |result| {
            if let Some(button) = busy.upgrade() {
                button.set_sensitive(true);
            }
            let (Some(parent), Some(status), Some(feedback)) =
                (parent.upgrade(), status.upgrade(), feedback.upgrade())
            else {
                return;
            };
            if !parent.is_visible() {
                return;
            }
            if state.borrow().generation != epoch {
                feedback.set_text("The draft changed. Review the variable-aware view again.");
                return;
            }
            let proposal = match result {
                Ok(super::worker::Response::LegacyBindings(draft)) => draft,
                Ok(_) => {
                    feedback.set_text("Unexpected variable view response.");
                    return;
                }
                Err(e) => {
                    feedback.set_text(&e);
                    return;
                }
            };
            if !proposal.local_variables
                || proposal.validate(&state.borrow().draft.version).is_err()
            {
                feedback.set_text("Invalid variable-aware proposal.");
                return;
            }
            let review = adw::Window::builder()
                .title("Review Variable-Based Shortcuts")
                .transient_for(&parent)
                .modal(true)
                .default_width(580)
                .default_height(650)
                .build();
            let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
            for set in [
                gtk::Widget::set_margin_start,
                gtk::Widget::set_margin_end,
                gtk::Widget::set_margin_top,
                gtk::Widget::set_margin_bottom,
            ] {
                set(content.upcast_ref(), 16);
            }
            content.append(&label(&format!("Review {} proposed entries. Your literal-only edits and removals are included; newly recognized local-variable entries are added in source order. No definitions or desktop shortcuts are changed. Undo can restore the previous view.",proposal.entries.len())));
            let choices = gtk::DropDown::from_strings(
                &proposal
                    .entries
                    .iter()
                    .map(Entry::label)
                    .collect::<Vec<_>>()
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
            );
            compact(&choices);
            content.append(&choices);
            let fields = gtk::Box::new(gtk::Orientation::Vertical, 6);
            content.append(
                &gtk::ScrolledWindow::builder()
                    .child(&fields)
                    .vexpand(true)
                    .hscrollbar_policy(gtk::PolicyType::Never)
                    .build(),
            );
            let proposal = Rc::new(proposal);
            let redraw = Rc::new({
                let proposal = proposal.clone();
                let fields = fields.downgrade();
                move |index: u32| {
                    if let Some(fields) = fields.upgrade() {
                        while let Some(child) = fields.first_child() {
                            fields.remove(&child);
                        }
                        if let Some(entry) = proposal.entries.get(index as usize) {
                            let _get = form(&fields, entry);
                            for row in descendants(fields.upcast_ref()) {
                                if let Some(row) = row.downcast_ref::<adw::ExpanderRow>() {
                                    row.set_expanded(true);
                                }
                            }
                            fields.set_sensitive(false);
                        }
                    }
                }
            });
            redraw(choices.selected());
            let redraw_c = redraw.clone();
            choices.connect_selected_notify(move |choice| redraw_c(choice.selected()));
            let error = label("");
            content.append(&error);
            let accept = gtk::Button::with_label("Use Variable-Aware View");
            accept.set_widget_name("legacy-bind-use-expanded");
            accept.add_css_class("suggested-action");
            content.append(&accept);
            let close = gtk::Button::with_label("Keep Literal-Only View");
            content.append(&close);
            let weak = review.downgrade();
            close.connect_clicked(move |_| {
                if let Some(window) = weak.upgrade() {
                    window.destroy();
                }
            });
            let weak = review.downgrade();
            accept.connect_clicked(move |_| {
                if state.borrow().generation != epoch {
                    error.set_text("The draft changed. Close this review and prepare it again.");
                    return;
                }
                if commit(&state,(*proposal).clone(),&status,&error) {
                    refresh();
                    feedback.set_text("Variable-aware view retained in the draft. Unchanged fields preserve their references.");
                    if let Some(window)=weak.upgrade() {window.destroy();}
                }
            });
            review.set_content(Some(&super::controls::titled(&content)));
            review.present();
        },
    );
}
/// Every widget under `root`, depth first.
fn descendants(root: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut out = vec![];
    let mut child = root.first_child();
    while let Some(widget) = child {
        out.push(widget.clone());
        out.extend(descendants(&widget));
        child = widget.next_sibling();
    }
    out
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
fn template(kind: u8) -> Entry {
    match kind {
        1 => Entry::Submap {
            name: "new-submap".into(),
            reset: None,
        },
        2 => Entry::Unbind {
            all: false,
            chord: Chord {
                keys: vec!["Return".into()],
                ..Default::default()
            },
        },
        _ => Entry::Bind {
            chord: Chord {
                modifiers: vec!["SUPER".into()],
                keys: vec!["Return".into()],
                multi: false,
            },
            flags: Default::default(),
            description: None,
            device: None,
            dispatcher: "exec".into(),
            argument: "application".into(),
        },
    }
}
/// The list row's title and subtitle for one entry.
fn row_text(entry: &Entry) -> (String, String) {
    match entry {
        Entry::Bind {
            chord,
            dispatcher,
            argument,
            description,
            ..
        } => {
            let mut does = action_name(dispatcher).to_string();
            if !argument.is_empty() {
                does = format!("{does}: {argument}");
            }
            if let Some(text) = description.as_deref().filter(|d| !d.is_empty()) {
                does = format!("{text} · {does}");
            }
            (chord.text(), does)
        }
        Entry::Submap { name, .. } if name.is_empty() => {
            (entry.label(), "Following shortcuts are global".into())
        }
        Entry::Submap { .. } => (entry.label(), "Following shortcuts belong here".into()),
        Entry::Unbind { .. } => (entry.label(), "Removes earlier shortcuts".into()),
    }
}
/// The page for one entry: its form and Update Entry.
fn details(
    host: &gtk::Box,
    state: &Shared,
    index: usize,
    labels: (&gtk::Label, &gtk::Label),
    redraw: Rc<dyn Fn()>,
) {
    let (status, feedback) = labels;
    let draft = current(state);
    let Some(entry) = draft.entries.get(index) else {
        let empty = label("No shortcuts yet. Add a shortcut, a submap switch or an unbind.");
        empty.add_css_class("dim-label");
        host.append(&empty);
        return;
    };
    let group = adw::PreferencesGroup::builder()
        .title(gtk::glib::markup_escape_text(&entry.label()))
        .build();
    group.set_widget_name("legacy-bind-details");
    host.append(&group);
    let linked =
        draft.local_variables && draft.source_links.get(index).copied().flatten().is_some();
    if linked {
        let derived = draft
            .source_links
            .get(index)
            .copied()
            .flatten()
            .is_some_and(|line| {
                let s = state.borrow();
                s.legacy_sources
                    .get(&s.draft.version)
                    .is_some_and(|doc| doc.bindings.derived_sites.binary_search(&line).is_ok())
            });
        let row = adw::ActionRow::builder()
            .title(if derived {
                "Uses local variables"
            } else {
                "Linked to its source line"
            })
            .subtitle("Unchanged fields keep their $references")
            .build();
        row.set_subtitle_lines(3);
        let literal = gtk::Button::with_label("Use Literal Values");
        literal.set_widget_name("legacy-bind-materialize");
        literal.set_valign(gtk::Align::Center);
        literal.set_tooltip_text(Some("Stop preserving this entry's source references. Other entries and variable definitions stay unchanged."));
        row.add_suffix(&literal);
        group.add(&row);
        let (state, status, feedback, redraw) = (
            state.clone(),
            status.downgrade(),
            feedback.downgrade(),
            redraw.clone(),
        );
        literal.connect_clicked(move |_| {
            let (Some(status), Some(feedback)) = (status.upgrade(), feedback.upgrade()) else {
                return;
            };
            let mut draft = current(&state);
            if draft.local_variables && index < draft.entries.len() {
                draft.materialize(index);
                if commit(&state, draft, &status, &feedback) {
                    feedback.set_text("This entry will export explicit literal values. Undo restores its source references.");
                    redraw();
                }
            }
        });
    }
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 12);
    group.add(&panel);
    let getter = form(&panel, entry);
    let update = gtk::Button::with_label("Update Entry");
    update.set_widget_name("legacy-bind-update");
    update.set_halign(gtk::Align::End);
    update.add_css_class("suggested-action");
    panel.append(&update);
    let state = state.clone();
    let status = status.downgrade();
    let feedback = feedback.downgrade();
    let generation = state.borrow().generation;
    update.connect_clicked(move |_| {
        let (Some(status), Some(feedback)) = (status.upgrade(), feedback.upgrade()) else {
            return;
        };
        if state.borrow().generation != generation {
            feedback.set_text("The draft changed. Select this entry again before updating.");
            redraw();
            return;
        }
        let proposed = match getter().and_then(|e| {
            e.validate()?;
            legacy_binding::encode(&e)?;
            Ok(e)
        }) {
            Ok(e) => e,
            Err(e) => {
                feedback.set_text(&e);
                return;
            }
        };
        let mut draft = current(&state);
        let Some(slot) = draft.entries.get_mut(index) else {
            return;
        };
        *slot = proposed;
        if commit(&state, draft, &status, &feedback) {
            redraw();
        }
    });
}
pub(super) fn show(
    parent: &impl IsA<gtk::Window>,
    state: &Shared,
    status: &gtk::Label,
) -> adw::Window {
    let (window, root, content) =
        super::controls::editor_window(parent, "Legacy Shortcuts and Submaps", 620);
    let intro = label("Shortcuts in declaration order. A submap switch puts the shortcuts after it into that submap. Preceding local definitions can supply values; includes and external variables stay unresolved.");
    intro.add_css_class("dim-label");
    content.append(&intro);
    let variables = adw::PreferencesGroup::new();
    let upgrade_row = adw::ActionRow::builder()
        .title("Shortcuts built from $variables")
        .subtitle("Only literal shortcuts are listed. Review a view that also edits shortcuts that use local definitions.")
        .build();
    upgrade_row.set_subtitle_lines(4);
    let upgrade = gtk::Button::with_label("Review…");
    upgrade.set_widget_name("legacy-bind-upgrade");
    upgrade.set_valign(gtk::Align::Center);
    upgrade_row.add_suffix(&upgrade);
    variables.add(&upgrade_row);
    content.append(&variables);
    let list = adw::PreferencesGroup::builder().title("Entries").build();
    list.set_widget_name("legacy-bind-entries");
    let undo = icon("edit-undo-symbolic", "Undo the last change", true);
    undo.set_widget_name("legacy-bind-undo");
    list.set_header_suffix(Some(&undo));
    content.append(&list);
    let host = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.append(&host);
    let feedback = label("");
    feedback.set_widget_name("legacy-bind-feedback");
    content.append(&feedback);
    let more = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&more);
    let review = gtk::Button::with_label("Review Binding Config");
    more.append(&review);
    let state_c = state.clone();
    let weak = window.downgrade();
    review.connect_clicked(move |_| {
        if let Some(w) = weak.upgrade() {
            match legacy_binding::export(&current(&state_c)) {
                Ok(text) => {
                    super::text_export::review_legacy_bindings(&w, text);
                }
                Err(e) => {
                    let dialog = adw::AlertDialog::builder()
                        .heading("Cannot prepare binding config")
                        .body(&e)
                        .build();
                    dialog.add_response("close", "Close");
                    dialog.present(Some(&w));
                }
            }
        }
    });
    let separate = gtk::Button::with_label("Separate Lua Binding Drafts…");
    separate.set_visible({
        let s = state.borrow();
        s.bindings
            .get(&s.draft.version)
            .is_some_and(|d| !d.order.is_empty())
    });
    more.append(&separate);
    let weak = window.downgrade();
    let s = state.clone();
    let t = status.clone();
    separate.connect_clicked(move |_| {
        if let Some(w) = weak.upgrade() {
            super::bindings::show_lua(&w, &s, &t);
        }
    });
    let save = gtk::Button::with_label("Save Updated Draft");
    save.set_visible(
        parent
            .upcast_ref::<gtk::Window>()
            .is::<adw::ApplicationWindow>(),
    );
    more.append(&save);
    let parent_weak = parent.downgrade();
    save.connect_clicked(move |_| {
        if let Some(parent) = parent_weak.upgrade() {
            if let Some(action) = parent
                .upcast_ref::<gtk::Window>()
                .downcast_ref::<adw::ApplicationWindow>()
                .and_then(|window| window.lookup_action("save-draft"))
            {
                action.activate(None);
            }
        }
    });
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
    let selected = Rc::new(Cell::new(0usize));
    let rows: Rc<RefCell<Vec<gtk::Widget>>> = Rc::default();
    type Fill = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let fill_cell: Fill = Rc::default();
    // Redraws on idle, for handlers whose own widget the redraw removes.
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
    let fill: Rc<dyn Fn()> = {
        let (state, status, feedback, list, host, selected, rows, again) = (
            state.clone(),
            status.clone(),
            feedback.clone(),
            list.clone(),
            host.clone(),
            selected.clone(),
            rows.clone(),
            again.clone(),
        );
        let (upgrade, upgrade_row) = (upgrade.downgrade(), upgrade_row.downgrade());
        Rc::new(move || {
            for row in rows.borrow_mut().drain(..) {
                list.remove(&row);
            }
            let draft = current(&state);
            if let (Some(upgrade), Some(row)) = (upgrade.upgrade(), upgrade_row.upgrade()) {
                upgrade.set_visible(!draft.local_variables);
                row.set_visible(!draft.local_variables);
            }
            let len = draft.entries.len();
            if selected.get() >= len {
                selected.set(len.saturating_sub(1));
            }
            // 0–2 add (shortcut, submap switch, unbind), 3 duplicate,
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
                            draft.push(template(op));
                            n
                        }
                        3 if index < n => {
                            draft.duplicate(index);
                            index + 1
                        }
                        4 if index < n => {
                            draft.remove(index);
                            index.saturating_sub(1)
                        }
                        5 if index > 0 && index < n => {
                            draft.swap(index, index - 1);
                            index - 1
                        }
                        6 if index + 1 < n => {
                            draft.swap(index, index + 1);
                            index + 1
                        }
                        _ => return,
                    };
                    if commit(&state, draft, &status, &feedback) {
                        selected.set(target);
                        again();
                    }
                })
            };
            for (i, entry) in draft.entries.iter().enumerate() {
                let (title, subtitle) = row_text(entry);
                let row = adw::ActionRow::builder()
                    .title(gtk::glib::markup_escape_text(&title))
                    .subtitle(gtk::glib::markup_escape_text(&subtitle))
                    .activatable(true)
                    .build();
                row.set_widget_name(&format!("legacy-bind-row-{i}"));
                row.set_title_lines(2);
                row.set_subtitle_lines(2);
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
                (0u8, "Add Shortcut", "legacy-bind-add-shortcut"),
                (1, "Add Submap Switch", "legacy-bind-add-submap"),
                (2, "Add Unbind", "legacy-bind-add-unbind"),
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
            details(
                &host,
                &state,
                selected.get(),
                (&status, &feedback),
                again.clone(),
            );
        })
    };
    *fill_cell.borrow_mut() = Some(fill.clone());
    let now: Rc<dyn Fn()> = {
        let cell = fill_cell.clone();
        Rc::new(move || {
            if let Some(fill) = cell.borrow().clone() {
                fill();
            }
        })
    };
    {
        let (state, status, now) = (state.clone(), status.clone(), now.clone());
        undo.connect_clicked(move |_| {
            state.borrow_mut().undo_last();
            super::summary(&state, &status);
            now();
        });
    }
    {
        let (weak, state, status, feedback) = (
            window.downgrade(),
            state.clone(),
            status.clone(),
            feedback.clone(),
        );
        upgrade.connect_clicked(move |button| {
            if let Some(window) = weak.upgrade() {
                review_upgrade(&window, &state, &status, &feedback, button, now.clone());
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
