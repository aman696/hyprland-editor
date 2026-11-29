//! "What Changes": every difference between the saved (imported) project and
//! the draft, as plain rows. Each declaration row opens its editor.
use super::{presentation, Shared, State};
use adw::prelude::*;
use hyprland_editor_core::{
    animation, binding, device, gesture, monitor, rule, session, workspace_rule, Value,
};
use std::collections::BTreeMap;

/// One version's families as imported.
#[derive(Clone, Debug, Default)]
pub(super) struct Baseline {
    values: BTreeMap<String, Value>,
    monitors: Vec<monitor::Rule>,
    devices: Vec<device::Spec>,
    bindings: binding::Draft,
    workspace_rules: Vec<workspace_rule::Rule>,
    rules: Vec<rule::Rule>,
    animations: animation::Draft,
    gestures: gesture::Draft,
    session: session::Draft,
}
impl Baseline {
    pub fn capture(s: &State, draft: &hyprland_editor_core::Draft) -> Baseline {
        let v = &draft.version;
        Baseline {
            values: draft.values.clone(),
            monitors: s.monitors.get(v).cloned().unwrap_or_default(),
            devices: s.devices.get(v).cloned().unwrap_or_default(),
            bindings: s.bindings.get(v).cloned().unwrap_or_default(),
            workspace_rules: s.workspace_rules.get(v).cloned().unwrap_or_default(),
            rules: s.rules.get(v).cloned().unwrap_or_default(),
            animations: s.animations.get(v).cloned().unwrap_or_default(),
            gestures: s.gestures.get(v).cloned().unwrap_or_default(),
            session: s.session.get(v).cloned().unwrap_or_default(),
        }
    }
}

/// The values the draft is compared against: as imported, else as last saved.
pub(super) fn baseline_values(s: &State, version: &str) -> BTreeMap<String, Value> {
    s.imported
        .get(version)
        .map(|b| b.values.clone())
        .or_else(|| s.saved.get(version).cloned())
        .unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    pub family: &'static str,
    pub text: String,
    /// The setting a settings row selects in the main list.
    pub setting: Option<String>,
}

/// Setting rows: `id: old → new`, with "default" for an absent value.
pub(super) fn value_rows(
    saved: &BTreeMap<String, Value>,
    draft: &BTreeMap<String, Value>,
) -> Vec<Row> {
    let text = |v: Option<&Value>| v.map_or_else(|| "default".into(), presentation::value_text);
    saved
        .keys()
        .chain(draft.keys().filter(|k| !saved.contains_key(*k)))
        .filter(|k| saved.get(*k) != draft.get(*k))
        .map(|k| Row {
            family: "Settings",
            text: format!("{k}: {} → {}", text(saved.get(k)), text(draft.get(k))),
            setting: Some(k.clone()),
        })
        .collect()
}

/// Declaration rows from two exports of one family: removed lines, then
/// added lines, each once per occurrence; unchanged lines are left out.
pub(super) fn line_rows(family: &'static str, saved: &str, draft: &str) -> Vec<Row> {
    let mut remaining: Vec<&str> = draft.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut removed = vec![];
    for line in saved.lines().filter(|l| !l.trim().is_empty()) {
        match remaining.iter().position(|l| *l == line) {
            Some(i) => {
                remaining.remove(i);
            }
            None => removed.push(line),
        }
    }
    removed
        .into_iter()
        .map(|l| (l, "Removed"))
        .chain(remaining.into_iter().map(|l| (l, "Added")))
        .map(|(line, what)| Row {
            family,
            text: format!("{what}: {}", line.trim()),
            setting: None,
        })
        .collect()
}

/// Export both sides with `export`; a family that cannot be exported still
/// gets one row when it changed.
fn family<T: PartialEq>(
    rows: &mut Vec<Row>,
    family: &'static str,
    saved: &T,
    live: &T,
    export: impl Fn(&T) -> Result<String, String>,
) {
    if live == saved {
        return;
    }
    match (export(saved), export(live)) {
        (Ok(before), Ok(after)) if before != after => {
            rows.extend(line_rows(family, &before, &after))
        }
        _ => rows.push(Row {
            family,
            text: "Changed (open the editor to review)".into(),
            setting: None,
        }),
    }
}

/// The first changed window rule as a preview: its name and the looks before
/// and after, on the draft's own visual settings.
pub(super) fn rule_preview(
    s: &State,
) -> Option<(
    String,
    super::settings_preview::Look,
    super::settings_preview::Look,
)> {
    use super::settings_preview::{Look, Target};
    let v = s.draft.version.clone();
    let base = baseline(s, &v);
    let live = s.rules.get(&v).cloned().unwrap_or_default();
    let windows = |rules: &[rule::Rule]| -> Vec<rule::Rule> {
        rules
            .iter()
            .filter(|r| r.kind == rule::Kind::Window)
            .cloned()
            .collect()
    };
    let (old, new) = (windows(&base.rules), windows(&live));
    let changed = new
        .iter()
        .find(|r| old.iter().find(|o| o.id == r.id) != Some(*r))
        .map(|r| (old.iter().find(|o| o.id == r.id).cloned(), Some(r.clone())))
        .or_else(|| {
            old.iter()
                .find(|o| !new.iter().any(|r| r.id == o.id))
                .map(|o| (Some(o.clone()), None))
        })?;
    let name = changed
        .1
        .as_ref()
        .or(changed.0.as_ref())
        .map(|r| r.name.clone().unwrap_or_else(|| r.id.clone()))
        .unwrap_or_default();
    let look = Look::of(&s.draft.values, &s.catalogue, &v);
    let (mut before, mut after) = (look.clone(), look);
    before.target = Target::of(changed.0.as_ref());
    after.target = Target::of(changed.1.as_ref());
    Some((name, before, after))
}

/// The first changed workspace rule as a preview: its selector and the draft's
/// look on that workspace before and after.
pub(super) fn workspace_preview(
    s: &State,
) -> Option<(
    String,
    super::settings_preview::Look,
    super::settings_preview::Look,
)> {
    use super::settings_preview::Look;
    let v = s.draft.version.clone();
    let old = baseline(s, &v).workspace_rules;
    let new = s.workspace_rules.get(&v).cloned().unwrap_or_default();
    let changed = new
        .iter()
        .find(|r| old.iter().find(|o| o.id == r.id) != Some(*r))
        .map(|r| (old.iter().find(|o| o.id == r.id).cloned(), Some(r.clone())))
        .or_else(|| {
            old.iter()
                .find(|o| !new.iter().any(|r| r.id == o.id))
                .map(|o| (Some(o.clone()), None))
        })?;
    let look = Look::of(&s.draft.values, &s.catalogue, &v);
    let (before, after) = (
        look.on_workspace(changed.0.as_ref()),
        look.on_workspace(changed.1.as_ref()),
    );
    if before == after {
        return None;
    }
    let selector = changed
        .1
        .as_ref()
        .or(changed.0.as_ref())
        .map(|r| r.selector.clone())
        .unwrap_or_default();
    Some((selector, before, after))
}

fn baseline(s: &State, v: &str) -> Baseline {
    s.imported.get(v).cloned().unwrap_or_else(|| Baseline {
        values: s.saved.get(v).cloned().unwrap_or_default(),
        monitors: s.saved_monitors.get(v).cloned().unwrap_or_default(),
        devices: s.saved_devices.get(v).cloned().unwrap_or_default(),
        bindings: s.saved_bindings.get(v).cloned().unwrap_or_default(),
        workspace_rules: s.saved_workspace_rules.get(v).cloned().unwrap_or_default(),
        rules: s.saved_rules.get(v).cloned().unwrap_or_default(),
        animations: s.saved_animations.get(v).cloned().unwrap_or_default(),
        gestures: s.saved_gestures.get(v).cloned().unwrap_or_default(),
        session: s.saved_session.get(v).cloned().unwrap_or_default(),
    })
}

pub(super) fn rows(s: &State) -> Vec<Row> {
    let v = s.draft.version.clone();
    let base = baseline(s, &v);
    let live = Baseline::capture(s, &s.draft);
    let mut rows = value_rows(&base.values, &live.values);
    family(&mut rows, "Monitors", &base.monitors, &live.monitors, |m| {
        monitor::export_lua(m, &v)
    });
    family(&mut rows, "Devices", &base.devices, &live.devices, |d| {
        device::export_lua(d, &v)
    });
    family(&mut rows, "Bindings", &base.bindings, &live.bindings, |b| {
        bindings_text(b, &v)
    });
    family(
        &mut rows,
        "Workspaces",
        &base.workspace_rules,
        &live.workspace_rules,
        |r| workspace_rule::export_lua(r, &v),
    );
    family(&mut rows, "Rules", &base.rules, &live.rules, |r| {
        rule::export_lua(r, &v)
    });
    family(
        &mut rows,
        "Animations",
        &base.animations,
        &live.animations,
        |a| a.export_lua(&v),
    );
    family(&mut rows, "Gestures", &base.gestures, &live.gestures, |g| {
        g.export_lua(&v)
    });
    family(
        &mut rows,
        "Environment and Startup",
        &base.session,
        &live.session,
        |e| e.export_lua(&v),
    );
    rows
}

/// Lua binds plus the native `bind = …` lines of a `.conf` import.
fn bindings_text(b: &binding::Draft, version: &str) -> Result<String, String> {
    let native = b
        .legacy
        .as_ref()
        .map(hyprland_editor_core::legacy_binding::export)
        .transpose()?;
    match (b.export_lua(version), native) {
        (Ok(lua), Some(native)) => Ok(format!("{lua}\n{native}")),
        (Err(_), Some(native)) => Ok(native),
        (lua, None) => lua,
    }
}

/// The editor a row opens; settings rows have none (the main list edits them).
fn editor(
    family: &str,
) -> Option<fn(&adw::ApplicationWindow, &Shared, &gtk::Label) -> adw::Window> {
    Some(match family {
        "Monitors" => |w, s, l| super::monitors::show(w, s, l),
        "Devices" => |w, s, l| super::devices::show(w, s, l, None),
        "Bindings" => |w, s, l| super::bindings::show(w, s, l),
        "Workspaces" => |w, s, l| super::workspaces::show(w, s, l),
        "Rules" => |w, s, l| super::rules::show(w, s, l),
        "Animations" => |w, s, l| super::animations::show(w, s, l),
        "Gestures" => |w, s, l| super::gestures::show(w, s, l),
        "Environment and Startup" => |w, s, l| super::session_editor::show(w, s, l),
        _ => return None,
    })
}

pub(super) fn show(
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
    selection: Option<&gtk::SingleSelection>,
) -> adw::Window {
    let rows = rows(&state.borrow());
    let (win, root, content) = super::controls::editor_window(window, "What Changes", 720);
    content.set_vexpand(true);
    root.append(&content);
    win.set_content(Some(&root));
    let intro = super::label(if rows.is_empty() {
        "The draft matches the imported configuration: nothing changes."
    } else {
        "Differences between the imported configuration (or the saved project) and the draft. Select a row to open its setting or editor."
    });
    intro.add_css_class("dim-label");
    content.append(&intro);
    let previews = [
        rule_preview(&state.borrow())
            .map(|(name, b, a)| (format!("Window rule effect: {name} (simulation)"), b, a)),
        workspace_preview(&state.borrow()).map(|(selector, b, a)| {
            (
                format!("Workspace rule effect: workspace {selector} (simulation)"),
                b,
                a,
            )
        }),
    ];
    for (title, before, after) in previews.into_iter().flatten() {
        let heading = super::label(&title);
        heading.add_css_class("heading");
        content.append(&heading);
        let frame = gtk::Frame::new(None);
        let area = super::settings_preview::widget(before, move || after.clone());
        area.set_content_height(180);
        frame.set_child(Some(&area));
        content.append(&frame);
    }
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    list.set_valign(gtk::Align::Start);
    let mut last = "";
    for row in &rows {
        if row.family != last {
            let heading = super::label(row.family);
            heading.add_css_class("heading");
            heading.set_margin_top(8);
            content.append(&heading);
            last = row.family;
        }
        let item = adw::ActionRow::builder()
            .title(glib_escape(&row.text))
            .title_lines(3)
            .build();
        item.add_css_class("monospace");
        if let (Some(id), Some(selection)) = (&row.setting, selection) {
            item.set_activatable(true);
            item.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
            let (selection, status, id) = (selection.clone(), status.clone(), id.clone());
            let dialog = win.downgrade();
            item.connect_activated(move |_| {
                let found = (0..selection.n_items()).find(|i| {
                    selection
                        .item(*i)
                        .and_downcast::<gtk::StringObject>()
                        .is_some_and(|s| s.string() == id.as_str())
                });
                match found {
                    Some(index) => {
                        selection.set_selected(index);
                        if let Some(dialog) = dialog.upgrade() {
                            dialog.close();
                        }
                    }
                    None => status.set_text(&format!(
                        "{id} is hidden by the search or category filter; clear it to show the setting."
                    )),
                }
            });
        } else if let Some(open) = editor(row.family) {
            item.set_activatable(true);
            item.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
            let (window, state, status) = (window.downgrade(), state.clone(), status.clone());
            item.connect_activated(move |_| {
                if let Some(window) = window.upgrade() {
                    open(&window, &state, &status);
                }
            });
        }
        list.append(&item);
    }
    if !rows.is_empty() {
        content.append(
            &gtk::ScrolledWindow::builder()
                .child(&list)
                .vexpand(true)
                .build(),
        );
    }
    win.present();
    win
}

fn glib_escape(text: &str) -> String {
    gtk::glib::markup_escape_text(text).to_string()
}

pub(super) fn connect(
    button: &gtk::Button,
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
    selection: &gtk::SingleSelection,
) {
    let (window, state, status, selection) = (
        window.downgrade(),
        state.clone(),
        status.clone(),
        selection.clone(),
    );
    button.connect_clicked(move |_| {
        if let Some(window) = window.upgrade() {
            show(&window, &state, &status, Some(&selection));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn value_and_declaration_rows_name_only_what_differs() {
        let mut saved = BTreeMap::new();
        saved.insert("general:border_size".to_string(), Value::Int(2));
        saved.insert("general:gaps_in".to_string(), Value::Int(5));
        let mut draft = saved.clone();
        draft.insert("general:border_size".into(), Value::Int(5));
        draft.remove("general:gaps_in");
        draft.insert("decoration:rounding".into(), Value::Int(8));
        let texts: Vec<_> = value_rows(&saved, &draft)
            .into_iter()
            .map(|r| r.text)
            .collect();
        assert_eq!(
            texts,
            [
                "general:border_size: 2 → 5",
                "general:gaps_in: 5 → default",
                "decoration:rounding: default → 8",
            ]
        );
        let rows = line_rows(
            "Bindings",
            "hl.bind(\"SUPER + Q\", kitty)\nhl.bind(\"SUPER + E\", files)\nhl.bind(\"SUPER + E\", files)\n",
            "hl.bind(\"SUPER + Q\", foot)\nhl.bind(\"SUPER + E\", files)\n",
        );
        let texts: Vec<_> = rows.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Removed: hl.bind(\"SUPER + Q\", kitty)",
                "Removed: hl.bind(\"SUPER + E\", files)",
                "Added: hl.bind(\"SUPER + Q\", foot)",
            ]
        );
        assert!(line_rows("Rules", "a\n", "a\n").is_empty());
    }
    #[test]
    fn native_bind_changes_are_readable_rows() {
        use hyprland_editor_core::{legacy_binding, BASELINE};
        let report = legacy_binding::inspect(
            "bind = SUPER, Q, exec, kitty\nbind = SUPER, E, exec, dolphin\n",
        )
        .unwrap();
        let before = binding::Draft {
            legacy: Some(report.draft.clone()),
            ..Default::default()
        };
        let mut after = before.clone();
        if let Some(legacy_binding::Entry::Bind { argument, .. }) =
            after.legacy.as_mut().unwrap().entries.first_mut()
        {
            *argument = "foot".into();
        } else {
            panic!("no bind entry");
        }
        let mut rows = vec![];
        family(&mut rows, "Bindings", &before, &after, |b| {
            bindings_text(b, BASELINE)
        });
        let texts: Vec<_> = rows.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts.len(), 2, "{texts:?}");
        assert!(
            texts[0].starts_with("Removed: bind") && texts[0].contains("kitty"),
            "{texts:?}"
        );
        assert!(
            texts[1].starts_with("Added: bind") && texts[1].contains("foot"),
            "{texts:?}"
        );
    }
}
