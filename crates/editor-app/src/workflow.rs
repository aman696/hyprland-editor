//! Background workflows keep IPC and parsing off the GTK main thread.
use super::{detail, notice, worker, Shared};
use adw::prelude::*;
use hyprland_editor_core::{
    lua::LuaDocument,
    source::{Reattachment, SourceIdentity},
    storage,
    workspace::{self, SourceLanguage, Workspace},
    Draft, Setting, BASELINE,
};
use std::{path::PathBuf, rc::Rc, sync::mpsc, time::Duration};
pub(super) fn background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
    finish: impl FnOnce(Result<T, String>) + 'static,
) {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    let mut finish = Some(finish);
    gtk::glib::timeout_add_local(Duration::from_millis(40), move || match rx.try_recv() {
        Ok(result) => {
            finish.take().unwrap()(result);
            gtk::glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Disconnected) => {
            finish.take().unwrap()(Err("Background operation exited unexpectedly".into()));
            gtk::glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
    });
}
struct Imported {
    migration: Option<super::graph_migration::Summary>,
    graph: Option<std::sync::Arc<super::source_graph::Saved>>,
    draft: Draft,
    source: Option<LuaDocument>,
    legacy: Option<super::legacy_source::Document>,
    legacy_include_files: Option<std::sync::Arc<super::legacy_capture::Snapshot>>,
    origin: Option<SourceIdentity>,
    message: String,
    saved_json: bool,
    monitors: Vec<hyprland_editor_core::monitor::Rule>,
    devices: Vec<hyprland_editor_core::device::Spec>,
    bindings: hyprland_editor_core::binding::Draft,
    workspace_rules: Vec<hyprland_editor_core::workspace_rule::Rule>,
    rules: Vec<hyprland_editor_core::rule::Rule>,
    animations: hyprland_editor_core::animation::Draft,
    gestures: hyprland_editor_core::gesture::Draft,
    session: hyprland_editor_core::session::Draft,
}
fn read_import(
    path: PathBuf,
    catalogue: Vec<Setting>,
    version: String,
) -> Result<Imported, String> {
    read_import_for_review(path, catalogue, version, false)
}
/// Rename `added` ids that collide with `kept` ones to `{prefix}-{serial}`.
fn rename_colliding<T>(
    added: &mut [T],
    kept: &mut [T],
    prefix: &str,
    id: impl Fn(&mut T) -> &mut String,
) {
    for (n, item) in added.iter_mut().enumerate() {
        let mut serial = n;
        while kept.iter_mut().any(|old| *id(old) == *id(item)) {
            *id(item) = format!("{prefix}-{serial}");
            serial += 1;
        }
    }
}
/// Put declarations rebuilt from retained source ahead of the kept drafts.
fn prepend_rebuilt<T>(
    mut rebuilt: Vec<T>,
    kept: &mut Vec<T>,
    prefix: &str,
    id: impl Fn(&mut T) -> &mut String,
) {
    rename_colliding(&mut rebuilt, kept, prefix, id);
    rebuilt.append(kept);
    *kept = rebuilt;
}
fn read_import_for_review(
    path: PathBuf,
    catalogue: Vec<Setting>,
    version: String,
    allow_migration: bool,
) -> Result<Imported, String> {
    if path.extension().is_some_and(|extension| extension == "hye") {
        let (text, _) = storage::read_bounded(&path, workspace::MAX_WORKSPACE_BYTES)?;
        let (mut workspace, migration, prepared_graph) =
            match Workspace::from_json(&text, &catalogue) {
                Ok(workspace) => (workspace, None, None),
                Err(error) if !allow_migration => return Err(error),
                Err(_) => {
                    let prepared = super::graph_migration::prepare(&text, &catalogue)?;
                    (
                        prepared.workspace,
                        Some(prepared.summary),
                        Some(prepared.graph),
                    )
                }
            };
        let graph = if let Some(graph) = prepared_graph {
            Some(graph)
        } else if let Some(graph) = &workspace.source_graph {
            let bundle = hyprland_editor_core::workspace_graph::Bundle {
                graph: graph.clone(),
                sources: std::sync::Arc::new(workspace.sources.clone()),
            };
            super::source_graph::restore(&bundle, &workspace.draft.version)?;
            Some(std::sync::Arc::new(super::source_graph::Saved::new(
                bundle,
                &workspace.draft.version,
            )?))
        } else {
            None
        };
        if workspace.sources.len() > 1 && graph.is_none() {
            return Err("Multi-file workspace reopening needs the source-graph editor; this revision will not silently drop attached files".into());
        }
        let (source, legacy, origin) = if let Some(root) = workspace.root() {
            match root.language {
                SourceLanguage::Lua => {
                    let doc = parse_source(
                        root.content.clone(),
                        workspace.draft.version.clone(),
                        &catalogue,
                    )?;
                    (Some(doc), None, Some(root.origin.clone()))
                }
                SourceLanguage::Legacy => {
                    if workspace.draft.version != BASELINE || graph.is_some() {
                        return Err("Legacy source snapshots require the baseline pack and cannot be a Lua source graph.".into());
                    }
                    let mut doc = super::legacy_source::Document::new_with_binding_mode(
                        workspace
                            .legacy_content()
                            .ok_or("Legacy source missing")?
                            .into(),
                        &catalogue,
                        workspace.legacy_binding_schema_sha256.as_deref()
                            == Some(&hyprland_editor_core::legacy_binding::schema_hash()),
                    )?;
                    if workspace.legacy_revision.is_some() {
                        doc.original = Some(std::sync::Arc::new(
                            super::legacy_source::Document::new_with_binding_mode(
                                root.content.clone(),
                                &catalogue,
                                doc.bindings.draft.local_variables,
                            )?,
                        ));
                    }
                    (None, Some(doc), Some(root.origin.clone()))
                }
            }
        } else {
            (None, None, None)
        };
        let diagnostics = source
            .as_ref()
            .map_or(0, |doc| doc.report.diagnostics.len());
        let mut legacy_projection_changed = false;
        if let Some(doc) = &legacy {
            if workspace.legacy_binding_origin_sha256.is_none() {
                workspace.bindings.legacy = Some(doc.bindings.draft.clone());
                workspace.bindings.validate(&workspace.draft.version)?;
                legacy_projection_changed = true;
            } else if workspace.bindings.legacy.is_none() {
                // Empty targets omit the whole binding draft. The retained
                // codec marker still determines which source view was removed.
                workspace.bindings.legacy = Some(hyprland_editor_core::legacy_binding::Draft {
                    local_variables: workspace.legacy_binding_schema_sha256.as_deref()
                        == Some(&hyprland_editor_core::legacy_binding::schema_hash()),
                    entries: vec![],
                    source_links: vec![],
                });
            }
            if let Some(bindings) = &workspace.bindings.legacy {
                if bindings.source_links.iter().flatten().any(|line| {
                    doc.bindings
                        .sites
                        .binary_search_by_key(line, |site| site.line)
                        .is_err()
                }) {
                    return Err(
                        "A binding reference no longer belongs to its captured source view".into(),
                    );
                }
            }
            if workspace.legacy_rule_origin_sha256.is_none() {
                prepend_rebuilt(
                    doc.rules.rules.clone(),
                    &mut workspace.rules,
                    "rebuilt-rule",
                    |x| &mut x.id,
                );
                hyprland_editor_core::rule::validate(&workspace.rules, &workspace.draft.version)?;
                if !doc.rules.rules.is_empty() {
                    legacy_projection_changed = true;
                }
            }
            if workspace.legacy_device_origin_sha256.is_none() {
                prepend_rebuilt(
                    doc.devices.devices.clone(),
                    &mut workspace.devices,
                    "rebuilt-device",
                    |x| &mut x.id,
                );
                hyprland_editor_core::device::validate(
                    &workspace.devices,
                    &workspace.draft.version,
                )?;
                if !doc.devices.devices.is_empty() {
                    legacy_projection_changed = true;
                }
            }
            if workspace.legacy_gesture_origin_sha256.is_none() {
                prepend_rebuilt(
                    doc.gestures.draft.declarations.clone(),
                    &mut workspace.gestures.declarations,
                    "rebuilt-gesture",
                    |x| &mut x.id,
                );
                workspace.gestures.validate(&workspace.draft.version)?;
                if !doc.gestures.draft.is_empty() {
                    legacy_projection_changed = true;
                }
            }
            if workspace.legacy_animation_origin_sha256.is_none() {
                prepend_rebuilt(
                    doc.animations.draft.declarations.clone(),
                    &mut workspace.animations.declarations,
                    "rebuilt-animation",
                    |x| &mut x.id,
                );
                workspace.animations.validate(&workspace.draft.version)?;
                if !doc.animations.draft.is_empty() {
                    legacy_projection_changed = true;
                }
            }
            if workspace.legacy_workspace_origin_sha256.is_none() {
                prepend_rebuilt(
                    doc.workspaces.rules.clone(),
                    &mut workspace.workspace_rules,
                    "rebuilt-workspace",
                    |x| &mut x.id,
                );
                hyprland_editor_core::workspace_rule::validate(
                    &workspace.workspace_rules,
                    &workspace.draft.version,
                )?;
                if !doc.workspaces.rules.is_empty() {
                    legacy_projection_changed = true;
                }
            }
            if workspace.legacy_monitor_origin_sha256.is_none() {
                prepend_rebuilt(
                    doc.monitors.rules.clone(),
                    &mut workspace.monitors,
                    "rebuilt-monitor",
                    |x| &mut x.id,
                );
                hyprland_editor_core::monitor::validate(
                    &workspace.monitors,
                    &workspace.draft.version,
                )?;
                legacy_projection_changed = true;
            }
            if workspace.legacy_monitor_origin_sha256.is_some()
                && workspace.legacy_monitor_schema_sha256.as_deref()
                    != Some(&hyprland_editor_core::legacy_monitor::schema_hash())
            {
                let mut added: Vec<_> = doc
                    .monitors
                    .rules
                    .iter()
                    .filter(|rule| {
                        rule.legacy_operation
                            == Some(hyprland_editor_core::monitor::LegacyOperation::Block)
                    })
                    .cloned()
                    .collect();
                rename_colliding(&mut added, &mut workspace.monitors, "rebuilt-block", |x| {
                    &mut x.id
                });
                workspace.monitors.extend(added);
                hyprland_editor_core::monitor::validate(
                    &workspace.monitors,
                    &workspace.draft.version,
                )?;
                legacy_projection_changed = true;
            }
            if workspace.legacy_session_origin_sha256.is_none() {
                let mut entries = doc.session.draft.entries.clone();
                entries.append(&mut workspace.session.entries);
                workspace.session = hyprland_editor_core::session::Draft { entries };
                workspace.session.validate(&workspace.draft.version)?;
                legacy_projection_changed = true;
            }
        }
        let saved_json = migration.is_none() && !legacy_projection_changed;
        let legacy_include_files = super::legacy_capture::Snapshot::new(
            std::mem::take(&mut workspace.legacy_include_files),
            std::mem::take(&mut workspace.legacy_include_revisions),
        )?;
        return Ok(Imported { migration,graph,draft:workspace.draft,source,legacy,legacy_include_files,origin,saved_json,monitors:workspace.monitors,devices:workspace.devices,bindings:workspace.bindings,workspace_rules:workspace.workspace_rules,rules:workspace.rules,animations:workspace.animations,gestures:workspace.gestures,session:workspace.session,
            message:format!("{} with {diagnostics} source diagnostics. Source snapshots were reparsed; recorded original paths were not opened. Desktop state is separate.", if saved_json { "Saved draft reopened" } else if legacy_projection_changed {"Legacy views rebuilt from retained source; older separate drafts appended for review. Save a new project copy"} else { "Rebuilt copy loaded; save it as a new private workspace" }) });
    }
    let captured = if path
        .extension()
        .is_some_and(|extension| extension == "lua" || extension == "conf")
    {
        super::capture_worker::read_selected(&path)?
    } else {
        storage::read_source(&path)?
    };
    match path.extension().and_then(|s|s.to_str()) {
        Some("json")=>Draft::from_json(&captured.content,&catalogue).map(|draft|Imported{migration:None,graph:None,draft,source:None,legacy:None,legacy_include_files:None,origin:None,monitors:vec![],devices:vec![],bindings:Default::default(),workspace_rules:vec![],rules:vec![],animations:Default::default(),gestures:Default::default(),session:Default::default(),message:"Validated value-only draft loaded".into(),saved_json:true}),
        Some("conf")=>super::legacy_source::Document::new(captured.content,&catalogue).map(|doc|Imported{migration:None,graph:None,message:format!("Retained {}; {}. Known local shortcut values are projected; includes and other variable uses remain unresolved.{} Review Source Copy includes supported scalar, session, monitor, workspace, animation, gesture, device, rule and binding edits.",counted(&[(doc.report.draft.values.len(),"setting","settings"),(doc.bindings.draft.entries.len(),"bind","binds"),(doc.animations.draft.declarations.len(),"animation","animations"),(doc.rules.rules.len()+doc.workspaces.rules.len(),"rule","rules"),(doc.monitors.rules.len(),"monitor","monitors"),(doc.devices.devices.len(),"device","devices"),(doc.gestures.draft.declarations.len(),"gesture","gestures"),(doc.session.draft.entries.len(),"session entry","session entries")]),counted(&[(doc.report.skipped.len(),"line unresolved","lines unresolved"),(doc.report.duplicate_keys.len(),"repeated key","repeated keys")]).replace("nothing","no lines unresolved"),if doc.content.lines().any(|l|l.trim_start().strip_prefix("source").is_some_and(|r|r.trim_start().starts_with('='))){" Use Included Files to read the files it sources."}else{""}),draft:doc.report.draft.clone(),session:doc.session.draft.clone(),monitors:doc.monitors.rules.clone(),source:None,origin:Some(captured.identity),devices:doc.devices.devices.clone(),bindings:hyprland_editor_core::binding::Draft{legacy:Some(doc.bindings.draft.clone()),..Default::default()},workspace_rules:doc.workspaces.rules.clone(),rules:doc.rules.rules.clone(),animations:doc.animations.draft.clone(),gestures:doc.gestures.draft.clone(),saved_json:false,legacy:Some(doc),legacy_include_files:None}),
        Some("lua")=>{
            let newer=(version==BASELINE).then(||captured.content.clone());
            let doc=parse_source(captured.content,version,&catalogue)?;
            let r=&doc.report;let mut message=format!("Imported {}; {}. Effective values are not inferred by executing Lua.",counted(&[(r.draft.values.len(),"setting","settings"),(r.bindings.binds.len(),"bind","binds"),(r.animations.declarations.len(),"animation","animations"),(r.rules.len()+r.workspace_rules.len(),"rule","rules"),(r.monitors.len(),"monitor","monitors"),(r.devices.len(),"device","devices"),(r.gestures.declarations.len(),"gesture","gestures"),(r.session.entries.len(),"session entry","session entries")]),counted(&[(r.diagnostics.len(),"diagnostic","diagnostics")]).replace("nothing","no diagnostics"));
            if doc.report.opaque_effects{message.push_str(" Opaque code remains in the source; this is a partial projection.");}
            let lines:Vec<&str>=doc.source.lines().collect();
            if doc.report.diagnostics.iter().any(|d|lines.get(d.line.wrapping_sub(1)).is_some_and(|l|l.contains("require"))){message.push_str(" This file loads other modules with require: use Inspect Source Modules to allow their folder.");}
            // Options only the development snapshot reads (such as the stock example's
            // `mouse = true` binds) stay unresolved under the release catalogue.
            if let Some(content)=newer.filter(|_|!doc.report.diagnostics.is_empty()){
                if parse_source(content,hyprland_editor_core::AUDITED_MAIN.into(),&catalogue).is_ok_and(|other|other.report.diagnostics.is_empty()&&!other.report.opaque_effects){
                    message.push_str(" It imports with nothing unresolved for the Development Snapshot: choose it under Hyprland Version, then import again.");
                }
            }
            Ok(Imported{migration:None,graph:None,draft:doc.report.draft.clone(),monitors:doc.report.monitors.clone(),devices:doc.report.devices.clone(),bindings:doc.report.bindings.clone(),workspace_rules:doc.report.workspace_rules.clone(),rules:doc.report.rules.clone(),animations:doc.report.animations.clone(),gestures:doc.report.gestures.clone(),session:doc.report.session.clone(),source:Some(doc),legacy:None,legacy_include_files:None,origin:Some(captured.identity),message,saved_json:false})
        },_=>Err("Select saved .hye workspace, draft JSON, legacy .conf or Lua .lua source".into()),
    }
}
/// "34 settings, 46 binds and 1 monitor", leaving out zero counts.
fn counted(parts: &[(usize, &str, &str)]) -> String {
    let parts: Vec<String> = parts
        .iter()
        .filter(|(n, _, _)| *n > 0)
        .map(|(n, one, many)| format!("{n} {}", if *n == 1 { one } else { many }))
        .collect();
    match parts.as_slice() {
        [] => "nothing".into(),
        [only] => only.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}
pub(super) fn parse_source(
    source: String,
    version: String,
    catalogue: &[Setting],
) -> Result<LuaDocument, String> {
    let worker::Response::Parsed(report) = worker::run(worker::Request::Parse {
        source: source.clone(),
        version,
    })?
    else {
        return Err("Unexpected parser response".into());
    };
    LuaDocument::from_report(source, *report, catalogue)
}
/// Headless recovery/inspection entry; uses the same restricted parser as the GUI.
pub(super) fn check_workspace(path: PathBuf) -> Result<serde_json::Value, String> {
    if path.extension().is_none_or(|extension| extension != "hye") {
        return Err("--check-workspace requires a saved .hye workspace".into());
    }
    let imported = read_import(path, hyprland_editor_core::catalogue(), BASELINE.into())?;
    Ok(
        serde_json::json!({"scope":"draft-and-static-source-only", "version":imported.draft.version,
        "draft_values":imported.draft.values.len(),"monitor_rules":imported.monitors.len(),"device_rules":imported.devices.len(),"binding_rules":imported.bindings.binds.len(),"workspace_rules":imported.workspace_rules.len(),"match_effect_rules":imported.rules.len(),"animation_declarations":imported.animations.declarations.len(),"gesture_declarations":imported.gestures.declarations.len(),"session_declarations":imported.session.entries.len(), "source_reparsed":imported.source.is_some(),
        "source_sha256":imported.source.as_ref().map(|s|s.report.source_sha256.as_str()),
        "opaque_effects":imported.source.as_ref().is_some_and(|s|s.report.opaque_effects),
        "source_diagnostics":imported.source.as_ref().map_or(0,|s|s.report.diagnostics.len()),
        "legacy_source_retained":imported.legacy.is_some(),
        "legacy_include_snapshots":imported.legacy_include_files.as_ref().map_or(0,|snapshot|snapshot.files.len()),
        "source_graph_replayed":imported.graph.is_some(),
        "source_graph_documents":imported.graph.as_ref().map_or(0,|g|g.bundle.sources.len()),
        "source_graph_bindings":imported.graph.as_ref().map_or(0,|g|g.bundle.graph.bindings.len()),
        "source_graph_revisions":imported.graph.as_ref().map_or(0,|g|g.bundle.graph.revisions.len()),
        "source_graph_private_documents":imported.graph.as_ref().map_or(0,|g|g.bundle.graph.private.sources.len()),
        "source_graph_private_bindings":imported.graph.as_ref().map_or(0,|g|g.bundle.graph.private.bindings.len()),
        "source_graph_archived_private_documents":imported.graph.as_ref().map_or(0,|g|g.bundle.graph.private.archived.len()),
        "folder_access_restored":false,
        "runtime_verified":false,"original_paths_opened":false}),
    )
}
pub(super) fn source_workspace(
    path: PathBuf,
) -> Result<(Draft, LuaDocument, SourceIdentity), String> {
    if path.extension().is_none_or(|extension| extension != "hye") {
        return Err("Comparison requires a saved .hye workspace".into());
    }
    let imported = read_import(path, hyprland_editor_core::catalogue(), BASELINE.into())?;
    if imported.graph.is_some() {
        return Err("Graph reconciliation must account for every saved file; single-root comparison is unavailable for this workspace.".into());
    }
    Ok((
        imported.draft,
        imported
            .source
            .ok_or("Workspace has no Lua source snapshot")?,
        imported.origin.ok_or("Workspace has no source identity")?,
    ))
}

pub(super) fn connect_save(
    button: &gtk::Button,
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
) {
    let root = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")));
    connect_save_at(button, window, state, status, root);
}
pub(super) fn draft_workspace(s: &super::State) -> Workspace {
    let version = &s.draft.version;
    Workspace::new(s.draft.clone())
        .with_monitors(s.monitors.get(version).cloned().unwrap_or_default())
        .with_devices(s.devices.get(version).cloned().unwrap_or_default())
        .with_bindings(s.bindings.get(version).cloned().unwrap_or_default())
        .with_workspace_rules(s.workspace_rules.get(version).cloned().unwrap_or_default())
        .with_rules(s.rules.get(version).cloned().unwrap_or_default())
        .with_animations(s.animations.get(version).cloned().unwrap_or_default())
        .with_gestures(s.gestures.get(version).cloned().unwrap_or_default())
        .with_session(s.session.get(version).cloned().unwrap_or_default())
}

pub(super) fn captured_workspace(s: &super::State) -> Result<Workspace, String> {
    let version = &s.draft.version;
    let mut snapshot = draft_workspace(s);
    if let Some(graph) = s.source_graphs.get(version) {
        snapshot = snapshot.with_graph(&graph.bundle);
    } else if let Some(doc) = s.sources.get(version) {
        let origin = s
            .source_origins
            .get(version)
            .ok_or("Reimport the original source before saving its context")?;
        snapshot = snapshot.with_root(doc.source.clone(), origin.clone());
    } else if let Some(doc) = s.legacy_sources.get(version) {
        let origin = s
            .source_origins
            .get(version)
            .ok_or("Legacy source identity missing")?;
        snapshot.legacy_binding_origin_sha256 =
            Some(hyprland_editor_core::lua::source_hash(&doc.content));
        snapshot.legacy_binding_schema_sha256 =
            Some(snapshot.bindings.legacy.as_ref().map_or_else(
                hyprland_editor_core::legacy_binding::schema_hash,
                hyprland_editor_core::legacy_binding::draft_schema_hash,
            ));
        snapshot.legacy_rule_origin_sha256 =
            Some(hyprland_editor_core::lua::source_hash(&doc.content));
        snapshot.legacy_rule_schema_sha256 = Some(hyprland_editor_core::legacy_rule::schema_hash());
        snapshot.legacy_device_origin_sha256 =
            Some(hyprland_editor_core::lua::source_hash(&doc.content));
        snapshot.legacy_device_schema_sha256 =
            Some(hyprland_editor_core::legacy_device::schema_hash());
        snapshot.legacy_gesture_origin_sha256 =
            Some(hyprland_editor_core::lua::source_hash(&doc.content));
        snapshot.legacy_gesture_schema_sha256 =
            Some(hyprland_editor_core::legacy_gesture::schema_hash());
        snapshot.legacy_animation_origin_sha256 =
            Some(hyprland_editor_core::lua::source_hash(&doc.content));
        snapshot.legacy_animation_schema_sha256 =
            Some(hyprland_editor_core::legacy_animation::schema_hash());
        snapshot.legacy_workspace_origin_sha256 =
            Some(hyprland_editor_core::lua::source_hash(&doc.content));
        snapshot.legacy_workspace_schema_sha256 =
            Some(hyprland_editor_core::legacy_workspace::schema_hash());
        snapshot.legacy_monitor_origin_sha256 =
            Some(hyprland_editor_core::lua::source_hash(&doc.content));
        snapshot.legacy_monitor_schema_sha256 =
            Some(hyprland_editor_core::legacy_monitor::schema_hash());
        snapshot.legacy_session_origin_sha256 =
            Some(hyprland_editor_core::lua::source_hash(&doc.content));
        snapshot.legacy_session_schema_sha256 =
            Some(hyprland_editor_core::legacy_session::schema_hash());
        if let Some(original) = &doc.original {
            snapshot.legacy_revision = Some(hyprland_editor_core::legacy_variables::Revision::new(
                &original.content,
                doc.content.clone(),
            )?);
        }
        if let Some(files) = &s.legacy_include_files {
            snapshot.legacy_include_files = files.files.clone();
            snapshot.legacy_include_revisions = files.revisions.clone();
        }
        snapshot.root_source = Some("root".into());
        snapshot.sources.push(workspace::SourceSnapshot {
            id: "root".into(),
            language: SourceLanguage::Legacy,
            content: doc
                .original
                .as_ref()
                .map_or(&doc.content, |d| &d.content)
                .clone(),
            origin: origin.clone(),
        });
    }
    Ok(snapshot)
}
fn connect_save_at(
    button: &gtk::Button,
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
    root: Option<PathBuf>,
) {
    let win = window.downgrade();
    let state = state.clone();
    let status = status.clone();
    button.connect_clicked(move |button| {
        let Some(win) = win.upgrade() else {return;};
        let pending = match super::project_save::Snapshot::capture(&state.borrow()) {
            Ok(snapshot) => snapshot,
            Err(error) => {notice(&win,"Source identity missing",&error);return;}
        };
        let catalogue = state.borrow().catalogue.clone();
        let root = root.clone();
        button.set_sensitive(false);
        status.set_text("Saving a private draft and source snapshot…");
        let button = button.downgrade();
        let state = state.clone();
        let status = status.clone();
        let win = win.downgrade();
        background(move || {
            let root = root.ok_or("Cannot find a user state directory")?;
            if !root.is_absolute() {return Err("State directory must be absolute".into());}
            std::fs::create_dir_all(&root).map_err(|error| error.to_string())?;
            let path = workspace::save(&root,&pending.workspace,&catalogue)?;
            Ok((path,pending))
        },move |result| {
            if let Some(button) = button.upgrade() {button.set_sensitive(true);}
            let Some(win) = win.upgrade() else {return;};
            match result {
                Ok((path,pending)) => {
                    if pending.mark_saved(&state) {
                        status.set_text(&format!("Private draft and source snapshot saved: {}",path.display()));
                    } else {
                        status.set_text(&format!("An earlier draft revision was saved to {}. Current edits remain unsaved.",path.display()));
                    }
                }
                Err(error) => {super::summary(&state,&status);notice(&win,"Could not save draft",&error);}
            }
        });
    });
}
/// Overrides mode: keep edits in hyprland-editor.lua, loaded last by one line
/// added to the imported main file, then edit that file and read current
/// values from the running Hyprland.
pub(super) fn connect_overrides(
    button: &gtk::Button,
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
    version: &gtk::DropDown,
    selection: &gtk::SingleSelection,
    panel: &gtk::Box,
) {
    use super::{overrides, replace::Target};
    let win = window.downgrade();
    let (state, status, selection, panel) = (
        state.clone(),
        status.clone(),
        selection.clone(),
        panel.clone(),
    );
    let version = version.downgrade();
    button.connect_clicked(move |_| {
        let Some(win) = win.upgrade() else { return };
        let (target, content) = {
            let s = state.borrow();
            let v = &s.draft.version;
            (
                s.source_origins.get(v).map(Target::new),
                s.sources.get(v).map(|doc| doc.source.clone()),
            )
        };
        let (Some(target), Some(content)) = (target, content) else {
            notice(&win, "Import your config first", "Overrides mode needs the imported hyprland.lua it adds its line to.");
            return;
        };
        let Some(file) = overrides::path_for(&target.path) else {
            notice(&win, "Lua config required", "Overrides mode is for hyprland.lua configs.");
            return;
        };
        let hooked = overrides::has_hook(&content);
        let body = format!(
            "Your edits will be kept in {}.{}\n\nCurrent values are read from your running Hyprland. Use Review Source Copy → Replace My Config to write your edits there.",
            file.display(),
            if hooked {
                String::new()
            } else {
                format!(
                    "\n\n{} gets one line at the end, require(\"{}\"), after a backup. Its other files are not changed.",
                    target.path.display(),
                    overrides::MODULE
                )
            }
        );
        let confirm = adw::MessageDialog::new(Some(&win), Some("Use an overrides file?"), Some(&body));
        confirm.add_response("cancel", "Cancel");
        confirm.add_response("use", "Use Overrides File");
        confirm.set_response_appearance("use", adw::ResponseAppearance::Suggested);
        confirm.set_default_response(Some("use"));
        confirm.set_close_response("cancel");
        let (state, status, selection, panel, version) = (
            state.clone(),
            status.clone(),
            selection.clone(),
            panel.clone(),
            version.clone(),
        );
        let win = win.downgrade();
        confirm.connect_response(Some("use"), move |_, _| {
            let Some(win) = win.upgrade() else { return };
            let prepared = overrides::ensure_file(&file).and_then(|()| {
                if hooked {
                    return Ok(());
                }
                let stamp = gtk::glib::DateTime::now_local()
                    .and_then(|now| now.format("%Y-%m-%d-%H%M"))
                    .map_or_else(|_| "backup".into(), |s| s.to_string());
                target
                    .replace(&overrides::with_hook(&content), &stamp)
                    .map(|_| ())
            });
            if let Err(error) = prepared {
                notice(&win, "Cannot set up the overrides file", &error);
                return;
            }
            status.set_text("Reading the overrides file…");
            let (generation, catalogue, selected) = {
                let s = state.borrow();
                (s.generation, s.catalogue.clone(), s.draft.version.clone())
            };
            let (state, status, selection, panel, version, file) = (
                state.clone(),
                status.clone(),
                selection.clone(),
                panel.clone(),
                version.clone(),
                file.clone(),
            );
            let win = win.downgrade();
            background(
                move || read_import_for_review(file, catalogue, selected, true),
                move |result| {
                    let (Some(win), Some(version)) = (win.upgrade(), version.upgrade()) else {
                        return;
                    };
                    match result {
                        Ok(imported) => {
                            if state.borrow().generation != generation {
                                status.set_text("The draft changed meanwhile; choose Use Overrides File again.");
                                return;
                            }
                            // Setting edits already made carry over into the new draft.
                            let edits: Vec<_> = {
                                let s = state.borrow();
                                let base = super::changes::baseline_values(&s, &s.draft.version);
                                s.draft
                                    .values
                                    .iter()
                                    .filter(|(k, v)| base.get(*k) != Some(*v))
                                    .map(|(k, v)| (k.clone(), v.clone()))
                                    .collect()
                            };
                            apply_import(imported, &state, &status, &version, &selection, &panel);
                            if !edits.is_empty() {
                                state.borrow_mut().draft.values.extend(edits);
                            }
                            // Start every setting from what Hyprland runs now.
                            WidgetExt::activate_action(&win, "win.read-live", None).ok();
                        }
                        Err(e) => notice(&win, "Cannot read the overrides file", &e),
                    }
                },
            );
        });
        confirm.present();
    });
}
pub(super) fn connect_import(
    button: &gtk::Button,
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
    version: &gtk::DropDown,
    selection: &gtk::SingleSelection,
    panel: &gtk::Box,
) {
    let win = window.downgrade();
    let state = state.clone();
    let status = status.clone();
    let version = version.downgrade();
    let selection = selection.clone();
    let panel = panel.clone();
    button.connect_clicked(move|button|{
        let Some(win)=win.upgrade()else{return;};let Some(version)=version.upgrade()else{return;};
        let dialog=gtk::FileDialog::builder().title("Open saved draft, JSON, legacy .conf or Lua source").build();let state=state.clone();let status=status.clone();let selection=selection.clone();let panel=panel.clone();let button=button.downgrade();
        dialog.open(Some(&win.clone()),None::<&gtk::gio::Cancellable>,move|result|{
            let Ok(file)=result else{return;};let Some(path)=file.path()else{notice(&win,"Local file required","Only local regular files can be imported.");return;};
            let Some(button)=button.upgrade()else{return;};button.set_sensitive(false);status.set_text("Reading source in a bounded background operation…");
            let(generation,catalogue,selected)={let s=state.borrow();(s.generation,s.catalogue.clone(),s.draft.version.clone())};let win=win.downgrade();let button=button.downgrade();let version=version.downgrade();
            background(move||read_import_for_review(path,catalogue,selected,true),move|result|{
                if let Some(button)=button.upgrade(){button.set_sensitive(true);}let Some(win)=win.upgrade()else{return;};
                if state.borrow().generation!=generation{status.set_text("Draft changed while import was running; the result was discarded. Import again when ready.");return;}
                match result { Ok(imported) => {
                    let Some(version)=version.upgrade() else{return;};
                    review_import(imported,&win,&state,&status,&version,&selection,&panel,generation);
                },Err(e)=>notice(&win,"Import rejected",&e)}
            });
        });
    });
}
#[allow(clippy::too_many_arguments)]
fn confirm_import(
    imported: Imported,
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
    version: &gtk::DropDown,
    selection: &gtk::SingleSelection,
    panel: &gtk::Box,
    generation: u64,
) {
    if state.borrow().generation != generation {
        return;
    }
    if !state.borrow().dirty_version(&imported.draft.version) {
        apply_import(imported, state, status, version, selection, panel);
        return;
    }
    let dialog = adw::MessageDialog::new(Some(window), Some("Replace unsaved draft?"), Some("The imported file would replace unsaved values for this snapshot. Save the existing draft first, or explicitly discard it."));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("replace", "Discard and import");
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
    let imported = std::cell::RefCell::new(Some(imported));
    let (state, status, version, selection, panel) = (
        state.clone(),
        status.clone(),
        version.downgrade(),
        selection.clone(),
        panel.clone(),
    );
    dialog.connect_response(None, move |_, response| {
        if response == "replace" && state.borrow().generation != generation {
            status.set_text("Draft changed during review; import was discarded. Open the saved file again when ready.");
            return;
        }
        if response == "replace" && state.borrow().generation == generation {
            if let (Some(imported), Some(version)) =
                (imported.borrow_mut().take(), version.upgrade())
            {
                apply_import(imported, &state, &status, &version, &selection, &panel);
            }
        }
    });
    dialog.present();
}
#[allow(clippy::too_many_arguments)]
fn review_import(
    imported: Imported,
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
    version: &gtk::DropDown,
    selection: &gtk::SingleSelection,
    panel: &gtk::Box,
    generation: u64,
) {
    let Some(summary) = &imported.migration else {
        confirm_import(
            imported, window, state, status, version, selection, panel, generation,
        );
        return;
    };
    let mut body = format!("This workspace was saved by an earlier build. Its saved sources have been checked again.\n\nCaptured files: {}\nDependency inputs: {}\nPrivate source edits: {}\nAdditional captured files: {}\nAdditional dependency inputs: {}\nArchived files: {}\n\nYour source bytes, edits and settings are preserved. Original files were not opened. Folder access stays closed.\n\nKeep this copy, then save a new private workspace. The old saved file stays unchanged.",summary.captured_documents,summary.resolution_inputs,summary.private_revisions,summary.private_documents,summary.private_resolution_inputs,summary.archived_documents);
    if summary.compiler_observation_renewed {
        body.push_str("\n\nThe current compiler was checked again. This can change how numeric expressions are interpreted in source analysis.");
        if !summary.compiler_numeric_mode_known {
            body.push_str(" Its zero-subtraction behavior is unrecognized; affected expressions remain unresolved.");
        }
    }
    if summary.reanalysis_findings != 0 || summary.reanalysis_note.is_some() {
        body.push_str(
            "\n\nSome source behavior is unresolved. Review Source analysis after opening.",
        );
    }
    let dialog =
        adw::MessageDialog::new(Some(window), Some("Review rebuilt workspace"), Some(&body));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("keep", "Use rebuilt copy");
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.set_response_appearance("keep", adw::ResponseAppearance::Suggested);
    let imported = std::cell::RefCell::new(Some(imported));
    let (window, state, status, version, selection, panel) = (
        window.downgrade(),
        state.clone(),
        status.clone(),
        version.downgrade(),
        selection.clone(),
        panel.clone(),
    );
    dialog.connect_response(None, move |_, response| {
        if response == "keep" && state.borrow().generation != generation {
            status.set_text("Draft changed during review; rebuilt copy was discarded. Open the saved file again when ready.");
            return;
        }
        if response == "keep" && state.borrow().generation == generation {
            if let (Some(imported), Some(window), Some(version)) = (
                imported.borrow_mut().take(),
                window.upgrade(),
                version.upgrade(),
            ) {
                confirm_import(
                    imported, &window, &state, &status, &version, &selection, &panel, generation,
                );
            }
        }
    });
    dialog.present();
}
pub(super) fn connect_live(
    button: &gtk::Button,
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
    selection: &gtk::SingleSelection,
    panel: &gtk::Box,
) {
    let win = window.downgrade();
    let state = state.clone();
    let status = status.clone();
    let selection = selection.clone();
    let panel = panel.clone();
    button.connect_clicked(move|button|{
        let (catalogue,editing)={let s=state.borrow();(s.catalogue.clone(),s.draft.version.clone())};button.set_sensitive(false);status.set_text("Reading the selected compositor's version and descriptions…");let button=button.downgrade();let win=win.clone();let state=state.clone();let status=status.clone();let selection=selection.clone();let panel=panel.clone();
        background(move||hyprland_editor_discovery::current_session_snapshot(&catalogue,Some(&editing)),move|result|{
            if let Some(button)=button.upgrade(){button.set_sensitive(true);}let Some(win)=win.upgrade()else{return;};
            match result{Ok(snapshot)=>{
                let normalized=snapshot.values.values().filter(|o|o.current.is_some()).count();let message=format!("Read {} matched settings ({normalized} normalized) from PID {} in {} ms. This snapshot may become stale; refresh to update. {}",snapshot.values.len(),snapshot.identity.pid,snapshot.duration_ms,if snapshot.version.is_none(){"The compositor commit has no audited pack; values remain unmapped."}else if !snapshot.audited{"Your Hyprland build is not one the editor was checked against, so values were matched by name; draft values were not changed."}else{"Draft values were not changed."});
                let mut s=state.borrow_mut();s.active=Some(snapshot);let spec=s.visible.get(selection.selected()as usize).cloned();drop(s);if let Some(spec)=spec{detail(&state,&panel,&spec,&status);}status.set_text(&message);
            },Err(e)=>{state.borrow_mut().active=None;let spec=state.borrow().visible.get(selection.selected()as usize).cloned();if let Some(spec)=spec{detail(&state,&panel,&spec,&status);}status.set_text("Live observation unavailable; active values remain unknown.");notice(&win,"Cannot read this compositor session",&e);}}
        });
    });
}
fn review_copy(
    window: &adw::ApplicationWindow,
    text: String,
    target: Option<super::replace::Target>,
) {
    super::text_export::review_replaceable(window,"Review edited Lua source copy","Scalar and structured draft edits are included. Changed declarations are rebuilt in their source slots; extra declarations follow the last slot for their family, or are added at the end. Review ordering before using this copy. Other statements and comments are preserved. Save it as a new file, or replace the imported file after a backup.","hyprland-edited.lua",text,false,target);
}
/// The edited copy of the imported config, computed off the main thread:
/// the native copy for `.conf`, the Lua source copy otherwise.
fn copy_job(
    s: &super::State,
) -> Result<Box<dyn FnOnce() -> Result<String, String> + Send>, String> {
    if s.source_graphs.contains_key(&s.draft.version) {
        return Err(
            "This project spans several files. Use Review Source Copy to save each file.".into(),
        );
    }
    if let Some(doc) = s.legacy_sources.get(&s.draft.version).cloned() {
        let snapshot = draft_workspace(s);
        return Ok(Box::new(move || doc.edited_copy(&snapshot)));
    }
    if !s.sources.contains_key(&s.draft.version) {
        return Err("Import your config first: Apply writes your edits into it.".into());
    }
    let workspace = captured_workspace(s)?;
    Ok(Box::new(move || {
        match worker::run(worker::Request::CopyWorkspace {
            workspace: Box::new(workspace),
        })? {
            worker::Response::Copy(text) => Ok(text),
            _ => Err("The worker did not return a source copy.".into()),
        }
    }))
}

/// Apply: write the draft into the imported config file (after a backup, with
/// Undo), reload Hyprland, and import the file again so the draft starts clean.
pub(super) fn connect_apply(
    button: &gtk::Button,
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
    version: &gtk::DropDown,
    selection: &gtk::SingleSelection,
    panel: &gtk::Box,
) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static CONFIRMED: AtomicBool = AtomicBool::new(false);
    let win = window.downgrade();
    let (state, status, selection, panel) = (
        state.clone(),
        status.clone(),
        selection.clone(),
        panel.clone(),
    );
    let version = version.downgrade();
    button.connect_clicked(move |button| {
        let Some(win) = win.upgrade() else { return };
        let (job, origin, generation) = {
            let s = state.borrow();
            let origin = s.source_origins.get(&s.draft.version).cloned();
            (copy_job(&s), origin, s.generation)
        };
        let (job, origin) = match (job, origin) {
            (Ok(job), Some(origin)) => (job, origin),
            (Err(e), _) => {
                notice(&win, "Cannot apply", &e);
                return;
            }
            (_, None) => {
                notice(&win, "Cannot apply", "Import your config first: Apply writes your edits into it.");
                return;
            }
        };
        let target = super::replace::Target::new(&origin);
        let target_path = target.path.clone();
        let selected = std::path::PathBuf::from(std::ffi::OsString::from(
            std::str::from_utf8(&origin.selected_path).unwrap_or_default(),
        ));
        let write = {
            let (state, status, selection, panel, version, win) = (
                state.clone(),
                status.clone(),
                selection.clone(),
                panel.clone(),
                version.clone(),
                win.downgrade(),
            );
            let button = button.downgrade();
            move || {
                if let Some(b) = button.upgrade() {
                    b.set_sensitive(false);
                }
                status.set_text("Writing your config…");
                let (state, status, selection, panel, version, win, button, target, selected) = (
                    state.clone(),
                    status.clone(),
                    selection.clone(),
                    panel.clone(),
                    version.clone(),
                    win.clone(),
                    button.clone(),
                    target.clone(),
                    selected.clone(),
                );
                background(job, move |result| {
                    if let Some(b) = button.upgrade() {
                        b.set_sensitive(true);
                    }
                    let Some(win) = win.upgrade() else { return };
                    if state.borrow().generation != generation {
                        notice(&win, "Draft changed", "The draft changed while the config was prepared. Apply again.");
                        return;
                    }
                    let text = match result {
                        Ok(text) => text,
                        Err(e) => {
                            notice(&win, "Cannot apply", &e);
                            return;
                        }
                    };
                    let stamp = gtk::glib::DateTime::now_local()
                        .and_then(|now| now.format("%Y-%m-%d-%H%M"))
                        .map_or_else(|_| "backup".into(), |s| s.to_string());
                    let backup = match target.replace(&text, &stamp) {
                        Ok(backup) => backup,
                        Err(e) => {
                            notice(&win, "Cannot apply", &e);
                            return;
                        }
                    };
                    std::thread::spawn(|| {
                        let _ = hyprland_editor_discovery::live_reload();
                    });
                    super::studio::LIVE_TRIAL.store(false, Ordering::Relaxed);
                    if let Some(toasts) = win.content().and_downcast::<adw::ToastOverlay>() {
                        toasts.add_toast(super::text_export::replaced_toast(&target, backup, &toasts, &status));
                    }
                    // The written file is the new starting point.
                    let (catalogue, selected_version) = {
                        let s = state.borrow();
                        (s.catalogue.clone(), s.draft.version.clone())
                    };
                    let win = win.downgrade();
                    let (state, status, selection, panel, version) =
                        (state.clone(), status.clone(), selection.clone(), panel.clone(), version.clone());
                    background(
                        move || read_import_for_review(selected, catalogue, selected_version, true),
                        move |result| {
                            let (Some(win), Some(version)) = (win.upgrade(), version.upgrade()) else {
                                return;
                            };
                            match result {
                                Ok(imported) => {
                                    apply_import(imported, &state, &status, &version, &selection, &panel);
                                    status.set_text("Applied: your config was written and Hyprland reloaded. Undo is in the notification.");
                                }
                                Err(e) => notice(&win, "Applied, but the config could not be read back", &e),
                            }
                        },
                    );
                });
            }
        };
        if CONFIRMED.load(Ordering::Relaxed) {
            write();
            return;
        }
        let write = std::cell::RefCell::new(Some(write));
        let confirm = adw::MessageDialog::new(
            Some(&win),
            Some("Apply to your config?"),
            Some(&format!(
                "Your draft is written into {}. The current file is backed up beside it first, and Hyprland reloads. You can undo from the notification.",
                super::presentation::tilde(&target_path.display().to_string())
            )),
        );
        confirm.add_response("cancel", "Cancel");
        confirm.add_response("apply", "Apply");
        confirm.set_response_appearance("apply", adw::ResponseAppearance::Suggested);
        confirm.set_default_response(Some("apply"));
        confirm.set_close_response("cancel");
        confirm.connect_response(Some("apply"), move |_, _| {
            CONFIRMED.store(true, Ordering::Relaxed);
            if let Some(write) = write.borrow_mut().take() {
                write();
            }
        });
        confirm.present();
    });
}

pub(super) fn connect_source_copy(
    button: &gtk::Button,
    window: &adw::ApplicationWindow,
    state: &Shared,
) {
    let win = window.downgrade();
    let state = state.clone();
    button.connect_clicked(move|button|{
        let Some(window)=win.upgrade()else{return;};let s=state.borrow();
        if s.source_graphs.contains_key(&s.draft.version) {drop(s);super::project_copy::show(&window,&state);return;}
        if let Some(doc)=s.legacy_sources.get(&s.draft.version).cloned(){
            let snapshot=draft_workspace(&s);let target=s.source_origins.get(&s.draft.version).map(super::replace::Target::new);
            let generation=s.generation;drop(s);let state=state.clone();let win=window.downgrade();let button=button.downgrade();if let Some(button)=button.upgrade(){button.set_sensitive(false);}
            background(move||doc.edited_copy(&snapshot),move|result|{
                if let Some(button)=button.upgrade(){button.set_sensitive(true);}let Some(win)=win.upgrade()else{return;};if state.borrow().generation!=generation{notice(&win,"Draft changed","The draft changed while the copy was prepared. Review again to use the current edits.");return;}
                match result{Ok(source)=>{super::text_export::review_legacy(&win,source,target);},Err(error)=>notice(&win,"Cannot prepare legacy copy",&error)}
            });return;
        }
        if !s.sources.contains_key(&s.draft.version){drop(s);notice(&window,"Source required","Import a .lua or .conf source file first. Value-only JSON drafts have no original source to preserve.");return;}
        let workspace=match captured_workspace(&s){Ok(workspace)=>workspace,Err(error)=>{drop(s);notice(&window,"Cannot prepare source copy",&error);return;}};
        let target=s.source_origins.get(&s.draft.version).map(super::replace::Target::new);
        let generation=s.generation;drop(s);let state=state.clone();let win=window.downgrade();let button=button.downgrade();if let Some(button)=button.upgrade(){button.set_sensitive(false);}
        background(move||worker::run(worker::Request::CopyWorkspace{workspace:Box::new(workspace)}),move|result|{
            if let Some(button)=button.upgrade(){button.set_sensitive(true);}let Some(win)=win.upgrade()else{return;};if state.borrow().generation!=generation{notice(&win,"Draft changed","The draft changed while the source copy was prepared. Review again to use the current edits.");return;}
            match result{Ok(worker::Response::Copy(source))=>review_copy(&win,source,target),Ok(_)=>notice(&win,"Invalid parser response","The worker did not return a source copy."),Err(e)=>notice(&win,"Cannot prepare source copy",&e)}
        });
    });
}

fn apply_import(
    imported: Imported,
    state: &Shared,
    status: &gtk::Label,
    version: &gtk::DropDown,
    selection: &gtk::SingleSelection,
    panel: &gtk::Box,
) {
    version.set_selected(if imported.draft.version == BASELINE {
        0
    } else {
        1
    });
    let mut s = state.borrow_mut();
    if imported.migration.is_some() {
        s.saved_source_graphs
            .insert(imported.draft.version.clone(), None);
    }
    let graph_fingerprint = imported.graph.as_ref().map(|g| g.fingerprint.clone());
    if let Some(graph) = imported.graph {
        s.source_graphs
            .insert(imported.draft.version.clone(), graph);
    } else {
        s.source_graphs.remove(&imported.draft.version);
    }
    if imported.saved_json {
        s.saved_source_graphs
            .insert(imported.draft.version.clone(), graph_fingerprint);
    }
    if imported.saved_json {
        s.saved_source_origins
            .insert(imported.draft.version.clone(), imported.origin.clone());
    }
    if let Some(origin) = imported.origin {
        s.source_origins
            .insert(imported.draft.version.clone(), origin);
    } else {
        s.source_origins.remove(&imported.draft.version);
    }
    if let Some(doc) = imported.source {
        s.sources
            .insert(imported.draft.version.clone(), std::sync::Arc::new(doc));
    } else {
        s.sources.remove(&imported.draft.version);
    }
    if imported.draft.version == BASELINE {
        s.legacy_include_files = imported.legacy_include_files;
        s.saved_legacy_include_files = if imported.saved_json {
            s.legacy_include_files
                .as_ref()
                .map(|snapshot| snapshot.fingerprint.clone())
        } else {
            None
        };
    }
    if let Some(doc) = imported.legacy {
        s.legacy_sources
            .insert(imported.draft.version.clone(), std::sync::Arc::new(doc));
    } else {
        s.legacy_sources.remove(&imported.draft.version);
    }
    if imported.saved_json {
        let hash = s
            .legacy_sources
            .get(&imported.draft.version)
            .map(|d| d.session.source_sha256.clone());
        s.saved_legacy_sources
            .insert(imported.draft.version.clone(), hash);
    }
    if imported.saved_json {
        s.saved.insert(
            imported.draft.version.clone(),
            imported.draft.values.clone(),
        );
    }
    if imported.saved_json {
        s.saved_monitors
            .insert(imported.draft.version.clone(), imported.monitors.clone());
    }
    s.monitors
        .insert(imported.draft.version.clone(), imported.monitors);
    if imported.saved_json {
        s.saved_devices
            .insert(imported.draft.version.clone(), imported.devices.clone());
    }
    s.devices
        .insert(imported.draft.version.clone(), imported.devices);
    if imported.saved_json {
        s.saved_bindings
            .insert(imported.draft.version.clone(), imported.bindings.clone());
    }
    s.bindings
        .insert(imported.draft.version.clone(), imported.bindings);
    if imported.saved_json {
        s.saved_workspace_rules.insert(
            imported.draft.version.clone(),
            imported.workspace_rules.clone(),
        );
    }
    s.workspace_rules
        .insert(imported.draft.version.clone(), imported.workspace_rules);
    if imported.saved_json {
        s.saved_rules
            .insert(imported.draft.version.clone(), imported.rules.clone());
    }
    s.rules
        .insert(imported.draft.version.clone(), imported.rules);
    if imported.saved_json {
        s.saved_animations
            .insert(imported.draft.version.clone(), imported.animations.clone());
    }
    s.animations
        .insert(imported.draft.version.clone(), imported.animations);
    if imported.saved_json {
        s.saved_gestures
            .insert(imported.draft.version.clone(), imported.gestures.clone());
    }
    s.gestures
        .insert(imported.draft.version.clone(), imported.gestures);
    if imported.saved_json {
        s.saved_session
            .insert(imported.draft.version.clone(), imported.session.clone());
    }
    s.session
        .insert(imported.draft.version.clone(), imported.session);
    let baseline = super::changes::Baseline::capture(&s, &imported.draft);
    s.imported.insert(imported.draft.version.clone(), baseline);
    s.draft = imported.draft;
    s.undo.clear();
    s.generation += 1;
    let spec = s.visible.get(selection.selected() as usize).cloned();
    drop(s);
    if let Some(spec) = spec {
        detail(state, panel, &spec, status);
    } else {
        super::presentation::empty(
            panel,
            "Choose a Setting",
            "Search or pick a section on the left.",
        );
        super::refresh_home(state);
    }
    status.set_text(&imported.message);
}

pub(super) fn connect_reattach(
    button: &gtk::Button,
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
) {
    let win = window.downgrade();
    let state = state.clone();
    let status = status.clone();
    button.connect_clicked(move|button|{
        let Some(win)=win.upgrade()else{return;};
        let (origin,version,generation,catalogue)={
            let s=state.borrow();if s.legacy_sources.contains_key(&s.draft.version){notice(&win,"Legacy source verification pending","Saved legacy projects retain their original bytes. Verifying or rebinding an external legacy file is not available yet; import a changed file as a separate project.");return;}let Some(origin)=s.source_origins.get(&s.draft.version).cloned()else {
                notice(&win,"Source snapshot required","Open a saved source-backed draft or import Lua before verifying its source.");return;
            };(origin,s.draft.version.clone(),s.generation,s.catalogue.clone())
        };
        let dialog=gtk::FileDialog::builder().title("Select the original source or an identical copy").build();
        let button=button.downgrade();let state=state.clone();let status=status.clone();
        dialog.open(Some(&win.clone()),None::<&gtk::gio::Cancellable>,move|result|{
            let Ok(file)=result else{return;};let Some(path)=file.path()else{return;};
            let Some(button)=button.upgrade()else{return;};button.set_sensitive(false);
            let button=button.downgrade();let win=win.downgrade();
            background(move||{
                let captured=super::capture_worker::read_selected(&path)?;
                let comparison=origin.compare_selected(&captured)?;
                let doc=parse_source(captured.content,version,&catalogue)?;
                Ok((comparison,doc,captured.identity))
            },move|result|{
                if let Some(button)=button.upgrade(){button.set_sensitive(true);}
                let Some(win)=win.upgrade()else{return;};
                if state.borrow().generation!=generation {notice(&win,"Draft changed","Select the source again to verify the current draft.");return;}
                let (comparison,doc,origin)=match result {Ok(value)=>value,Err(error)=>{notice(&win,"Source not attached",&error);return;}};
                let old_path=state.borrow().source_origins.get(&doc.report.draft.version).map(SourceIdentity::display_path).unwrap_or_default();
                let resolved=origin.resolved_path.as_deref().map(hyprland_editor_core::source::display_path_bytes).unwrap_or_else(||"Not recorded".into());
                let review=format!("Saved path: {old_path}\nSelected path: {}\nResolved target: {resolved}\nRecorded symlinks: {}\nRevision SHA-256: {}\nSelected device/inode: {}/{}\nOwner UID: {} · mode {:o}\n\nThe bytes are identical, but source identity or metadata changed. Attaching updates recorded evidence only. Configuration files and desktop settings are not changed.",origin.display_path(),origin.links.len(),origin.sha256,origin.device,origin.inode,origin.owner,origin.mode & 0o777);
                let error_win=win.downgrade();
                let apply=move||{
                    let Some(win)=error_win.upgrade()else{return;};
                    if state.borrow().generation!=generation{notice(&win,"Draft changed","Select and review the current source again.");return;}
                    let mut s=state.borrow_mut();let draft=s.draft.clone();
                    if let Err(error)=s.replace_source(std::sync::Arc::new(doc),origin,draft) {drop(s);notice(&win,"Source not attached",&error);return;}
                    drop(s);super::summary(&state,&status);
                    status.set_tooltip_text(Some("Source bytes verified through an explicitly selected file. No configuration was written or applied."));
                };
                if comparison==Reattachment::SameRevision {apply();} else {
                    // Relocation changes identity evidence, even when bytes are identical.
                    let dialog=adw::MessageDialog::new(Some(&win),Some("Attach this identical source copy?"),Some(&review));
                    dialog.add_response("cancel","Cancel");dialog.add_response("attach","Attach Source");dialog.set_default_response(Some("cancel"));dialog.set_close_response("cancel");
                    let apply=std::cell::RefCell::new(Some(apply));
                    dialog.connect_response(None,move|_,response|{if response=="attach"{if let Some(apply)=apply.borrow_mut().take(){apply();}}});dialog.present();
                }
            });
        });
    });
}
pub(super) fn connect_close(window: &adw::ApplicationWindow, state: &Shared) {
    let state = state.clone();
    // Leaving the app ends any live trial: Hyprland reloads the config on disk.
    window.connect_destroy(|_| {
        super::studio::revert_on_close();
        super::desktop::run::stop_all();
        super::desktop::theme::save_now();
    });
    window.connect_close_request(move|window|{
        if !state.borrow().dirty(){return gtk::glib::Propagation::Proceed;}
        let dialog=adw::MessageDialog::new(Some(window),Some("Close with unsaved drafts?"),Some("Save the changed drafts before closing to keep your edits. Closing does not modify your configuration files; any live trial is undone by reloading Hyprland's config."));
        dialog.add_response("cancel","Keep editing");dialog.add_response("discard","Discard unsaved drafts");dialog.set_default_response(Some("cancel"));dialog.set_close_response("cancel");dialog.set_response_appearance("discard",adw::ResponseAppearance::Destructive);
        let win=window.downgrade();dialog.connect_response(None,move|_,response|{if response=="discard"{if let Some(win)=win.upgrade(){win.destroy();}}});dialog.present();gtk::glib::Propagation::Stop
    });
}

pub(super) fn connect_diagnostics(
    button: &gtk::Button,
    window: &adw::ApplicationWindow,
    state: &Shared,
) {
    let win = window.downgrade();
    let state = state.clone();
    button.connect_clicked(move|_|{
        let Some(win)=win.upgrade()else{return;};let s=state.borrow();
        let (title,text)=if let Some(doc)=s.legacy_sources.get(&s.draft.version){
            let mut text=format!("{} recognized scalar values. Includes, variables and commands were not evaluated. Unresolved lines remain in the saved source.\n",doc.report.draft.values.len());
            for line in &doc.report.skipped {text.push_str(&format!("\nLine {line}: unresolved directive or value"));}
            for key in &doc.report.duplicate_keys {text.push_str(&format!("\nRepeated scalar: {key} (last recognized value shown)"));}
            ("Legacy import diagnostics",text)
        }else if let Some(doc)=s.sources.get(&s.draft.version){
            ("Static Lua import diagnostics",if doc.report.diagnostics.is_empty(){"No unresolved syntax was found in the supported static subset. This is not a runtime validation certificate.".into()}else{doc.report.diagnostics.iter().map(|d|format!("Line {}: {}",d.line,d.message)).collect::<Vec<_>>().join("\n")})
        }else{drop(s);notice(&win,"No import report","Import a .lua or .conf source file to inspect its line diagnostics.");return;};
        drop(s);let dialog=adw::Window::builder().title(title).transient_for(&win).default_width(760).default_height(500).build();let view=gtk::TextView::builder().editable(false).wrap_mode(gtk::WrapMode::WordChar).left_margin(16).right_margin(16).top_margin(16).bottom_margin(16).build();view.buffer().set_text(&text);dialog.set_content(Some(&super::controls::titled(&gtk::ScrolledWindow::builder().child(&view).build())));dialog.present();
    });
}

#[cfg(test)]
pub(super) fn test_graph_migration(window: &adw::ApplicationWindow) {
    use hyprland_editor_core::{
        module_path::Context,
        workspace_graph::{self, Bundle, Graph, View},
    };
    use std::time::Instant;
    let temporary = super::test_support::TempDir::new("he-ui-migration");
    let original = temporary.path().join("main.lua");
    std::fs::write(&original, "hl.config{general={border_size=3}}\n").unwrap();
    let captured = storage::read_source(&original).unwrap();
    std::fs::remove_file(&original).unwrap();
    let bundle = Bundle {
        graph: Graph {
            private: Default::default(),
            revisions: vec![],
            format: "hye-workspace-graph-1".into(),
            schema_sha256: workspace_graph::schema_sha256(),
            compiler: hyprland_editor_core::lua::replay::compiler_profile(),
            root: "root".into(),
            context: Context {
                main_file: captured.identity.selected_path.clone(),
                home: None,
                inherited_package_path: None,
            },
            working_directory: None,
            views: vec![View {
                document: "root".into(),
                load_name: captured.identity.selected_path.clone(),
            }],
            bindings: vec![],
        },
        sources: std::sync::Arc::new(vec![hyprland_editor_core::workspace::SourceSnapshot {
            id: "root".into(),
            language: SourceLanguage::Lua,
            content: captured.content,
            origin: captured.identity,
        }]),
    };
    let workspace = Workspace::new(Draft::new(BASELINE)).with_graph(&bundle);
    let mut value = serde_json::to_value(workspace).unwrap();
    value["source_graph"]["compiler"]
        .as_object_mut()
        .unwrap()
        .remove("numeric_codegen");
    value["source_graph"]["schema_sha256"] = hyprland_editor_core::lua::source_hash(include_str!(
        "../../../data/migrations/graph-model-before-projection.json"
    ))
    .into();
    let bytes = serde_json::to_vec(&value).unwrap();
    let path = temporary.path().join("old.hye");
    std::fs::write(&path, &bytes).unwrap();
    let state = super::initial_state();
    let status = gtk::Label::new(None);
    let version = gtk::DropDown::from_strings(&[BASELINE, "audited-main"]);
    let selection = gtk::SingleSelection::new(Some(gtk::StringList::new(&[])));
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let catalogue = hyprland_editor_core::catalogue();
    let open =
        || read_import_for_review(path.clone(), catalogue.clone(), BASELINE.into(), true).unwrap();
    let settle = || {
        let context = gtk::glib::MainContext::default();
        for _ in 0..30 {
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let dialog = |heading: &str| {
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<adw::MessageDialog>().ok())
            .find(|w| w.heading().as_deref() == Some(heading))
            .expect("Visible migration/unsaved dialog")
    };
    let generation = state.borrow().generation;
    review_import(
        open(),
        window,
        &state,
        &status,
        &version,
        &selection,
        &panel,
        generation,
    );
    settle();
    let review = dialog("Review rebuilt workspace");
    assert_eq!(review.default_response().as_deref(), Some("cancel"));
    assert!(review.body().contains("current compiler was checked again"));
    if let Ok(path) = std::env::var("HYPRLAND_EDITOR_TEST_CAPTURE") {
        let paintable = gtk::WidgetPaintable::new(Some(&review));
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(&snapshot, review.width() as f64, review.height() as f64);
        let node = snapshot.to_node().unwrap();
        review
            .renderer()
            .unwrap()
            .render_texture(&node, None)
            .save_to_png(format!("{path}.migration.png"))
            .unwrap();
    }
    review.response("cancel");
    review.destroy();
    settle();
    assert_eq!(state.borrow().generation, generation);
    assert!(state.borrow().source_graphs.is_empty());
    review_import(
        open(),
        window,
        &state,
        &status,
        &version,
        &selection,
        &panel,
        generation,
    );
    settle();
    state.borrow_mut().generation += 1;
    let review = dialog("Review rebuilt workspace");
    review.response("keep");
    review.destroy();
    settle();
    assert!(state.borrow().source_graphs.is_empty());
    assert!(status.text().contains("discarded"));
    state.borrow_mut().draft.values.insert(
        "general:border_size".into(),
        hyprland_editor_core::Value::Int(9),
    );
    let generation = state.borrow().generation;
    review_import(
        open(),
        window,
        &state,
        &status,
        &version,
        &selection,
        &panel,
        generation,
    );
    settle();
    let review = dialog("Review rebuilt workspace");
    review.response("keep");
    review.destroy();
    settle();
    let replace = dialog("Replace unsaved draft?");
    replace.response("cancel");
    replace.destroy();
    settle();
    assert_eq!(
        state.borrow().draft.values["general:border_size"],
        hyprland_editor_core::Value::Int(9)
    );
    assert!(state.borrow().source_graphs.is_empty());
    review_import(
        open(),
        window,
        &state,
        &status,
        &version,
        &selection,
        &panel,
        generation,
    );
    settle();
    let review = dialog("Review rebuilt workspace");
    review.response("keep");
    review.destroy();
    settle();
    let replace = dialog("Replace unsaved draft?");
    replace.response("replace");
    replace.destroy();
    settle();
    assert!(state.borrow().source_graphs.contains_key(BASELINE));
    assert!(state.borrow().dirty());
    assert!(status.text().contains("save it as a new private workspace"));
    let save = gtk::Button::new();
    connect_save_at(
        &save,
        window,
        &state,
        &status,
        Some(temporary.path().into()),
    );
    save.emit_clicked();
    let start = Instant::now();
    while !save.is_sensitive() {
        settle();
        assert!(start.elapsed() < Duration::from_secs(5));
    }
    assert!(!state.borrow().dirty());
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert!(!original.exists());
    let files: Vec<_> = std::fs::read_dir(temporary.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(files.len(), 2);
    let saved_files: Vec<_> = std::fs::read_dir(temporary.path().join("hyprland-editor"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(saved_files.len(), 1);
    let saved = workspace::read(&saved_files[0], &catalogue).unwrap();
    assert_eq!(
        saved.source_graph.unwrap().schema_sha256,
        workspace_graph::schema_sha256()
    );
}

#[cfg(test)]
pub(super) fn test_combined_source_copy(window: &adw::ApplicationWindow) {
    let root = super::test_support::TempDir::new("combined-source-copy");
    let path = root.path().join("original.lua");
    let original = "-- retained source\nhl.config{general={border_size=2,gaps_in=3}}\n";
    std::fs::write(&path, original).unwrap();
    let catalogue = hyprland_editor_core::catalogue();
    let imported = read_import(path.clone(), catalogue.clone(), BASELINE.into()).unwrap();
    std::fs::remove_file(&path).unwrap();
    let state = super::initial_state();
    let status = gtk::Label::new(None);
    let version = gtk::DropDown::from_strings(&[BASELINE, "audited-main"]);
    let selection = gtk::SingleSelection::new(Some(gtk::StringList::new(&[])));
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    apply_import(imported, &state, &status, &version, &selection, &panel);
    let desired = "hl.config{general={border_size=5},decoration={rounding=7}}\nhl.monitor{output='DP-1'}\nhl.device{name='mouse',sensitivity=0.2}\nhl.bind('Q',hl.dsp.no_op())\nhl.workspace_rule{workspace='1'}\nhl.window_rule{match={class='term'},float=true}\nhl.layer_rule{match={namespace='panel'},blur=true}\nhl.animation{leaf='windows',enabled=false}\nhl.gesture{fingers=3,direction='left',action={start=function()hl.dispatch(hl.dsp.no_op())end,finish=function()end}}";
    let target = parse_source(desired.into(), BASELINE.into(), &catalogue)
        .unwrap()
        .report;
    assert!(target.diagnostics.is_empty());
    {
        let mut s = state.borrow_mut();
        s.replace_monitors(target.monitors.clone()).unwrap();
        s.replace_devices(target.devices.clone()).unwrap();
        s.replace_bindings(target.bindings.clone()).unwrap();
        s.replace_workspaces(target.workspace_rules.clone())
            .unwrap();
        s.replace_rules(target.rules.clone()).unwrap();
        s.replace_animations(target.animations.clone()).unwrap();
        s.replace_gestures(target.gestures.clone()).unwrap();
        s.remember("general:gaps_in").unwrap();
        s.draft.values.remove("general:gaps_in");
        for (key, value) in &target.draft.values {
            s.remember(key).unwrap();
            s.draft.values.insert(key.clone(), value.clone());
        }
    }
    // Save/reopen before invoking the real graphical action and restricted worker.
    let saved = root.path().join("project.hye");
    std::fs::write(
        &saved,
        captured_workspace(&state.borrow())
            .unwrap()
            .to_json(&catalogue)
            .unwrap(),
    )
    .unwrap();
    let imported = read_import(saved, catalogue.clone(), BASELINE.into()).unwrap();
    apply_import(imported, &state, &status, &version, &selection, &panel);
    let button = gtk::Button::new();
    connect_source_copy(&button, window, &state);
    button.emit_clicked();
    let context = gtk::glib::MainContext::default();
    let started = std::time::Instant::now();
    while !button.is_sensitive() {
        while context.pending() {
            context.iteration(false);
        }
        assert!(started.elapsed() < Duration::from_secs(8));
        std::thread::sleep(Duration::from_millis(10));
    }
    let review = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
        .find(|window| window.title().as_deref() == Some("Review edited Lua source copy"))
        .expect("Combined source review");
    fn find_text(widget: &gtk::Widget) -> Option<gtk::TextView> {
        if let Some(view) = widget.downcast_ref::<gtk::TextView>() {
            return Some(view.clone());
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            if let Some(view) = find_text(&widget) {
                return Some(view);
            }
            child = widget.next_sibling();
        }
        None
    }
    let buffer = find_text(review.upcast_ref()).unwrap().buffer();
    let copy = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    assert!(copy.contains("-- retained source"));
    let actual = parse_source(copy.to_string(), BASELINE.into(), &catalogue)
        .unwrap()
        .report;
    assert_eq!(actual.draft.values, target.draft.values);
    assert_eq!(
        hyprland_editor_core::monitor::export_lua(&actual.monitors, BASELINE).unwrap(),
        hyprland_editor_core::monitor::export_lua(&target.monitors, BASELINE).unwrap()
    );
    assert!(hyprland_editor_core::device::same_declarations(
        &actual.devices,
        &target.devices
    ));
    assert!(actual
        .bindings
        .same_declarations(&target.bindings, BASELINE));
    assert!(hyprland_editor_core::workspace_rule::same_declarations(
        &actual.workspace_rules,
        &target.workspace_rules
    ));
    assert!(hyprland_editor_core::rule::same_declarations(
        &actual.rules,
        &target.rules
    ));
    assert!(actual.animations.same_declarations(&target.animations));
    assert!(actual
        .gestures
        .same_declarations(&target.gestures, BASELINE));
    assert_eq!(state.borrow().sources[BASELINE].source, original);
    assert!(!path.exists());
    let (minimum, _, _, _) = review
        .child()
        .unwrap()
        .measure(gtk::Orientation::Horizontal, -1);
    assert!(minimum <= 350, "Combined source review needs {minimum}px");
    review.destroy();
}

#[cfg(test)]
pub(super) fn test_legacy_persistence(window: &adw::ApplicationWindow) {
    use hyprland_editor_core::Value;
    let root = super::test_support::TempDir::new("legacy-project");
    let original = root.path().join("original.conf");
    let source = "# retained café\r\nsource = missing.conf\r\nexec = never-run\r\ngeneral {\r\n  border_size = 2 # keep\r\n}\r\n";
    std::fs::write(&original, source).unwrap();
    let catalogue = hyprland_editor_core::catalogue();
    let imported = read_import(original.clone(), catalogue.clone(), BASELINE.into()).unwrap();
    std::fs::remove_file(&original).unwrap();
    let state = super::initial_state();
    let status = gtk::Label::new(None);
    let version = gtk::DropDown::from_strings(&[BASELINE, "audited-main"]);
    let selection = gtk::SingleSelection::new(Some(gtk::StringList::new(&[])));
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    apply_import(imported, &state, &status, &version, &selection, &panel);
    assert!(state.borrow().sources.is_empty());
    assert_eq!(state.borrow().legacy_sources[BASELINE].content, source);
    {
        let mut s = state.borrow_mut();
        s.remember("general:border_size").unwrap();
        s.draft
            .values
            .insert("general:border_size".into(), Value::Int(6));
    }
    let save = gtk::Button::new();
    connect_save_at(&save, window, &state, &status, Some(root.path().into()));
    save.emit_clicked();
    let settle_until = |done: &dyn Fn() -> bool| {
        let context = gtk::glib::MainContext::default();
        let start = std::time::Instant::now();
        while !done() {
            while context.pending() {
                context.iteration(false);
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "Legacy workflow did not finish"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    settle_until(&|| save.is_sensitive());
    assert!(!state.borrow().dirty());
    let saved = std::fs::read_dir(root.path().join("hyprland-editor"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let bytes = std::fs::read(&saved).unwrap();
    let imported = read_import(saved.clone(), catalogue.clone(), BASELINE.into()).unwrap();
    assert!(imported.saved_json);
    assert_eq!(imported.legacy.as_ref().unwrap().content, source);
    apply_import(imported, &state, &status, &version, &selection, &panel);
    assert!(!state.borrow().dirty());
    let copy = gtk::Button::new();
    super::project_save::test_named_copy(window, &state);
    connect_source_copy(&copy, window, &state);
    copy.emit_clicked();
    settle_until(&|| copy.is_sensitive());
    let review = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
        .find(|window| window.title().as_deref() == Some("Review edited legacy source copy"))
        .unwrap();
    fn descendants(widget: &gtk::Widget) -> Vec<gtk::Widget> {
        let mut result = vec![widget.clone()];
        let mut child = widget.first_child();
        while let Some(widget) = child {
            result.extend(descendants(&widget));
            child = widget.next_sibling();
        }
        result
    }
    let children = descendants(review.upcast_ref());
    let text = children
        .iter()
        .find_map(|widget| widget.downcast_ref::<gtk::TextView>())
        .unwrap();
    let buffer = text.buffer();
    assert_eq!(
        buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .as_str(),
        source.replace("border_size = 2", "border_size = 6")
    );
    for label in ["Copy Config", "Save Config File…"] {
        assert!(children.iter().any(|widget| widget
            .downcast_ref::<gtk::Button>()
            .is_some_and(|button| button.label().as_deref() == Some(label))));
    }
    let (minimum, _, _, _) = review
        .child()
        .unwrap()
        .measure(gtk::Orientation::Horizontal, -1);
    assert!(minimum <= 350, "Legacy review needs {minimum}px");
    review.destroy();
    assert!(!original.exists());
    assert_eq!(std::fs::read(&saved).unwrap(), bytes);
    // A subsequent value-only import cannot keep an unrelated legacy source.
    let json = root.path().join("values.json");
    std::fs::write(&json, serde_json::to_vec(&Draft::new(BASELINE)).unwrap()).unwrap();
    let imported = read_import(json, catalogue, BASELINE.into()).unwrap();
    apply_import(imported, &state, &status, &version, &selection, &panel);
    assert!(state.borrow().legacy_sources.is_empty());
    assert!(state.borrow().source_origins.is_empty());
}

/// Import, waiting while the single capture worker releases an earlier run.
#[cfg(test)]
fn import_when_free(
    path: &std::path::Path,
    catalogue: &[hyprland_editor_core::Setting],
    version: &str,
) -> Result<Imported, String> {
    let start = std::time::Instant::now();
    loop {
        match read_import(path.to_path_buf(), catalogue.to_vec(), version.into()) {
            Err(e) if e.contains("still running") && start.elapsed() < Duration::from_secs(10) => {
                let context = gtk::glib::MainContext::default();
                while context.pending() {
                    context.iteration(false);
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
}
/// Hyprland's own stock configs through the real import, save, reopen and copy paths.
#[cfg(test)]
pub(super) fn test_stock_configs(window: &adw::ApplicationWindow) {
    use hyprland_editor_core::Value;
    const STOCK: [(&str, &str, &str); 2] = [
        (
            "hyprland.lua",
            include_str!("../../editor-core/tests/fixtures/stock/hyprland-0.55.4.lua"),
            "Review edited Lua source copy",
        ),
        (
            "hyprland.conf",
            include_str!("../../editor-core/tests/fixtures/stock/hyprland-0.52.2.conf"),
            "Review edited legacy source copy",
        ),
    ];
    let catalogue = hyprland_editor_core::catalogue();
    let settle_until = |done: &dyn Fn() -> bool| {
        let context = gtk::glib::MainContext::default();
        let start = std::time::Instant::now();
        while !done() {
            while context.pending() {
                context.iteration(false);
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "Stock workflow did not finish"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    for (name, source, title) in STOCK {
        let root = super::test_support::TempDir::new("stock");
        let original = root.path().join(name);
        std::fs::write(&original, source).unwrap();
        let imported = import_when_free(&original, &catalogue, BASELINE)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        if let Some(legacy) = &imported.legacy {
            // togglesplit, dwindle:pseudotile and two pre-0.53 window rules.
            assert_eq!(legacy.report.skipped, [169, 232, 301, 304]);
        }
        let state = super::initial_state();
        let status = gtk::Label::new(None);
        let version = gtk::DropDown::from_strings(&[BASELINE, "audited-main"]);
        let selection = gtk::SingleSelection::new(Some(gtk::StringList::new(&[])));
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
        state.borrow_mut().home = panel.downgrade();
        apply_import(imported, &state, &status, &version, &selection, &panel);
        let counts = |s: &super::State| {
            (
                s.draft.values.len(),
                s.bindings[BASELINE].binds.len()
                    + s.bindings[BASELINE]
                        .legacy
                        .as_ref()
                        .map_or(0, |l| l.entries.len()),
                s.animations[BASELINE].declarations.len(),
            )
        };
        // The home page names the imported file and counts what it holds.
        let rows: Vec<_> = super::test_support::descendants(panel.upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<adw::ActionRow>().ok())
            .collect();
        assert!(
            rows.iter().any(|r| r.title().starts_with("Editing ")),
            "{name}: home does not show the import"
        );
        let binds = rows
            .iter()
            .find(|r| r.title() == "Keybindings")
            .expect("keybindings row");
        assert!(super::test_support::descendants(binds.upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
            .any(|l| l.label().parse::<usize>().is_ok_and(|n| n > 40)));
        let before = counts(&state.borrow());
        let expected = if name.ends_with(".lua") {
            (34, 46, 23)
        } else {
            (33, 47, 22)
        };
        assert_eq!(before, expected, "{name}: {}", status.text());
        let summary = if name.ends_with(".lua") {
            "Imported 34 settings, 46 binds, 23 animations, 3 rules, 1 monitor, 1 device, 1 gesture and 2 session entries; 2 diagnostics."
        } else {
            "Retained 33 settings, 47 binds, 22 animations, 1 monitor, 1 device, 1 gesture and 2 session entries; 4 lines unresolved."
        };
        assert!(status.text().starts_with(summary), "{}", status.text());
        assert_eq!(
            name.ends_with(".lua"),
            status.text().contains("Development Snapshot"),
            "{}",
            status.text()
        );
        // Every editor opens on the imported declarations without changing them.
        let snapshot = |state: &Shared| {
            let s = state.borrow();
            super::project_save::Snapshot::capture(&s)
                .unwrap()
                .workspace
                .to_json(&s.catalogue)
                .unwrap()
        };
        let imported = snapshot(&state);
        let editors: [fn(&adw::ApplicationWindow, &Shared, &gtk::Label) -> adw::Window; 9] = [
            |w, s, l| super::studio::open(w, s, l),
            |w, s, l| super::bindings::show(w, s, l),
            |w, s, l| super::animations::show(w, s, l),
            |w, s, l| super::monitors::show(w, s, l),
            |w, s, l| super::devices::show(w, s, l, None),
            |w, s, l| super::workspaces::show(w, s, l),
            |w, s, l| super::rules::show(w, s, l),
            |w, s, l| super::gestures::show(w, s, l),
            |w, s, l| super::session_editor::show(w, s, l),
        ];
        const EDITORS: [&str; 9] = [
            "studio",
            "bindings",
            "animations",
            "monitors",
            "devices",
            "workspaces",
            "rules",
            "gestures",
            "session",
        ];
        for (index, show) in editors.into_iter().enumerate() {
            let editor = show(window, &state, &status);
            let context = gtk::glib::MainContext::default();
            for _ in 0..20 {
                while context.pending() {
                    context.iteration(false);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(editor.is_visible(), "{name}: editor {index} did not open");
            super::test_support::capture(
                &editor,
                &format!("{name}-{index}-{}.png", EDITORS[index]),
            );
            editor.destroy();
            assert!(
                snapshot(&state) == imported,
                "{name}: opening editor {index} changed the draft"
            );
        }
        // Native configs also get the shared $variables editor.
        if !name.ends_with(".lua") {
            let editor = super::legacy_variables::show(window, &state, &status)
                .expect("variables editor for a native config");
            let context = gtk::glib::MainContext::default();
            for _ in 0..20 {
                while context.pending() {
                    context.iteration(false);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(
                super::test_support::descendants(editor.upcast_ref())
                    .iter()
                    .any(|w| w.widget_name() == "variable-row-0"),
                "{name}: no variables listed"
            );
            super::test_support::capture(&editor, &format!("{name}-9-variables.png"));
            editor.destroy();
            assert!(
                snapshot(&state) == imported,
                "{name}: opening the variables editor changed the draft"
            );
        }
        {
            let mut s = state.borrow_mut();
            s.remember("general:border_size").unwrap();
            s.draft
                .values
                .insert("general:border_size".into(), Value::Int(6));
        }
        assert!(state.borrow().dirty());
        // Try on Hyprland sends just this setting, in the config's own syntax.
        let border = catalogue
            .iter()
            .find(|s| s.version == BASELINE && s.id == "general:border_size")
            .unwrap();
        let (native, payload) =
            super::live_payload(&state.borrow(), border, Value::Int(6)).unwrap();
        assert_eq!(native, name.ends_with(".conf"), "{payload}");
        assert!(
            payload.contains("border_size") && payload.contains('6'),
            "{payload}"
        );
        assert!(!payload.contains("gaps_in"), "{payload}");
        // "What Changes" names exactly the edit.
        let rows = super::changes::rows(&state.borrow());
        assert_eq!(rows.len(), 1, "{name}: {rows:?}");
        assert!(
            rows[0].text.starts_with("general:border_size: ") && rows[0].text.ends_with(" → 6"),
            "{name}: {rows:?}"
        );
        let changes = super::changes::show(window, &state, &status, Some(&selection));
        let context = gtk::glib::MainContext::default();
        for _ in 0..20 {
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        super::test_support::capture(&changes, &format!("{name}-what-changes.png"));
        // The test's main list is empty, so the setting row reports the filter.
        let row = super::test_support::descendants(changes.upcast_ref())
            .into_iter()
            .find_map(|w| w.downcast::<adw::ActionRow>().ok())
            .expect("a setting row");
        adw::prelude::ActionRowExt::activate(&row);
        assert!(
            status.text().contains("general:border_size is hidden"),
            "{}",
            status.text()
        );
        changes.destroy();
        let save = gtk::Button::new();
        connect_save_at(&save, window, &state, &status, Some(root.path().into()));
        save.emit_clicked();
        settle_until(&|| save.is_sensitive());
        assert!(!state.borrow().dirty(), "{name}: {}", status.text());
        let saved = std::fs::read_dir(root.path().join("hyprland-editor"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let reopened = read_import(saved, catalogue.clone(), BASELINE.into())
            .unwrap_or_else(|e| panic!("{name} reopen: {e}"));
        assert!(reopened.saved_json);
        apply_import(reopened, &state, &status, &version, &selection, &panel);
        assert!(!state.borrow().dirty(), "{name}: reopened draft differs");
        assert_eq!(counts(&state.borrow()), before, "{name}: reopened counts");
        let copy = gtk::Button::new();
        connect_source_copy(&copy, window, &state);
        copy.emit_clicked();
        settle_until(&|| copy.is_sensitive());
        let review = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
            .find(|window| window.title().as_deref() == Some(title))
            .unwrap_or_else(|| panic!("{name}: no copy review"));
        let text = super::test_support::descendants(review.upcast_ref())
            .into_iter()
            .find_map(|widget| widget.downcast::<gtk::TextView>().ok())
            .unwrap()
            .buffer();
        let text = text.text(&text.start_iter(), &text.end_iter(), false);
        // Replace the imported temp-dir file after a backup, then undo.
        let replace = super::test_support::descendants(review.upcast_ref())
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
            .find(|button| button.label().as_deref() == Some("Replace My Config…"))
            .unwrap_or_else(|| panic!("{name}: no replace action"));
        replace.emit_clicked();
        let confirm = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<adw::MessageDialog>().ok())
            .find(|dialog| dialog.heading().as_deref() == Some(&format!("Replace {name}?")))
            .unwrap_or_else(|| panic!("{name}: no replace confirmation"));
        assert!(confirm.body().contains(".bak"), "{}", confirm.body());
        confirm.response("replace");
        confirm.destroy();
        assert_eq!(std::fs::read_to_string(&original).unwrap(), text.as_str());
        let backups: Vec<_> = std::fs::read_dir(root.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "bak"))
            .collect();
        assert_eq!(backups.len(), 1, "{name}: {backups:?}");
        assert_eq!(std::fs::read_to_string(&backups[0]).unwrap(), source);
        let target = super::replace::Target::new(&state.borrow().source_origins[BASELINE]);
        target.undo(&backups[0]).unwrap();
        assert_eq!(std::fs::read_to_string(&original).unwrap(), source);
        review.destroy();
        let changed: Vec<_> = source
            .lines()
            .zip(text.lines())
            .filter(|(a, b)| a != b)
            .collect();
        assert_eq!(text.lines().count(), source.lines().count(), "{name}");
        assert_eq!(changed.len(), 1, "{name}: {changed:?}");
        assert_eq!(changed[0].1.trim().trim_end_matches(','), "border_size = 6");
        // Apply writes the draft into the config, backs it up and re-imports it.
        let backups_before = std::fs::read_dir(root.path())
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|x| x == "bak")
            })
            .count();
        let apply = gtk::Button::new();
        connect_apply(
            &apply, window, &state, &status, &version, &selection, &panel,
        );
        apply.emit_clicked();
        if let Some(confirm) = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<adw::MessageDialog>().ok())
            .find(|d| d.heading().as_deref() == Some("Apply to your config?"))
        {
            confirm.response("apply");
            confirm.destroy();
        }
        settle_until(&|| {
            std::fs::read_to_string(&original).is_ok_and(|t| t != source)
                && super::changes::rows(&state.borrow()).is_empty()
        });
        let written = std::fs::read_to_string(&original).unwrap();
        assert_eq!(
            written,
            text.as_str(),
            "{name}: Apply writes the reviewed copy"
        );
        // Kept for checking with a real Hyprland (`Hyprland --verify-config`).
        if let Some(dir) = std::env::var_os("HYE_KEEP_APPLIED") {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(std::path::Path::new(&dir).join(name), &written);
        }
        assert_eq!(
            std::fs::read_dir(root.path())
                .unwrap()
                .filter(|e| e
                    .as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|x| x == "bak"))
                .count(),
            backups_before + 1
        );
        assert_eq!(
            state.borrow().draft.values.get("general:border_size"),
            Some(&Value::Int(6)),
            "{name}: the draft starts from the applied file"
        );
    }
    // For the Development Snapshot the stock Lua file is fully static, so a bind
    // edit is copied too; its workspace-key loop becomes the expanded binds.
    let root = super::test_support::TempDir::new("stock-binds");
    let original = root.path().join("hyprland.lua");
    std::fs::write(&original, STOCK[0].1).unwrap();
    let imported =
        import_when_free(&original, &catalogue, hyprland_editor_core::AUDITED_MAIN).unwrap();

    let state = super::initial_state();
    let status = gtk::Label::new(None);
    let version = gtk::DropDown::from_strings(&[BASELINE, "audited-main"]);
    let selection = gtk::SingleSelection::new(Some(gtk::StringList::new(&[])));
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    apply_import(imported, &state, &status, &version, &selection, &panel);
    let mut binds = state.borrow().bindings[hyprland_editor_core::AUDITED_MAIN].clone();
    assert_eq!(binds.binds.len(), 48);
    binds.binds[0].chord = hyprland_editor_core::binding::Chord::parse("SUPER + T");
    state.borrow_mut().replace_bindings(binds).unwrap();
    let copy = gtk::Button::new();
    connect_source_copy(&copy, window, &state);
    copy.emit_clicked();
    settle_until(&|| copy.is_sensitive());
    let review = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
        .find(|window| window.title().as_deref() == Some(STOCK[0].2))
        .expect("bind edits produce a Lua source copy");
    let buffer = super::test_support::descendants(review.upcast_ref())
        .into_iter()
        .find_map(|widget| widget.downcast::<gtk::TextView>().ok())
        .unwrap()
        .buffer();
    let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    review.destroy();
    assert!(text.contains("\"SUPER + T\"") && !text.contains("for i = 1, 10"));
    if let Some(dir) = std::env::var_os("HYE_KEEP_APPLIED") {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(std::path::Path::new(&dir).join("binds-edited.lua"), &text);
    }
    // Imports that stop at another file point to where that file can be read.
    for (name, source, hint) in [
        (
            "modules.lua",
            "require('colors')\nhl.config({general={border_size=2}})\n",
            "Inspect Source Modules",
        ),
        (
            "included.conf",
            "source = colors.conf\ngeneral {\n  border_size = 2\n}\n",
            "Included Files",
        ),
        ("plain.conf", "general {\n  border_size = 2\n}\n", ""),
    ] {
        let root = super::test_support::TempDir::new("hint");
        let path = root.path().join(name);
        std::fs::write(&path, source).unwrap();
        let imported = read_import(path, catalogue.clone(), BASELINE.into()).unwrap();
        let message = imported.message.clone();
        if name.ends_with(".lua") {
            // The home page says the file loads others and offers to load them.
            let state = super::initial_state();
            let status = gtk::Label::new(None);
            let version = gtk::DropDown::from_strings(&[BASELINE, "audited-main"]);
            let selection = gtk::SingleSelection::new(Some(gtk::StringList::new(&[])));
            let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
            state.borrow_mut().home = panel.downgrade();
            apply_import(imported, &state, &status, &version, &selection, &panel);
            assert!(super::test_support::descendants(panel.upcast_ref())
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .any(|b| b.label().as_deref() == Some("Use Overrides File…")));
            // Overrides mode: one hook line after a backup, then the new file.
            let button = gtk::Button::new();
            connect_overrides(
                &button, window, &state, &status, &version, &selection, &panel,
            );
            button.emit_clicked();
            let confirm = gtk::Window::list_toplevels()
                .into_iter()
                .filter_map(|w| w.downcast::<adw::MessageDialog>().ok())
                .find(|d| d.heading().as_deref() == Some("Use an overrides file?"))
                .expect("overrides confirmation");
            confirm.response("use");
            confirm.destroy();
            let main = std::fs::read_to_string(root.path().join(name)).unwrap();
            assert!(
                main.starts_with(source) && main.ends_with("require(\"hyprland-editor\")\n"),
                "{main}"
            );
            let overrides = root.path().join("hyprland-editor.lua");
            assert!(std::fs::read_to_string(&overrides)
                .unwrap()
                .starts_with("-- Managed by Hyprland Editor"));
            assert_eq!(
                std::fs::read_dir(root.path())
                    .unwrap()
                    .filter(|e| e
                        .as_ref()
                        .unwrap()
                        .path()
                        .extension()
                        .is_some_and(|x| x == "bak"))
                    .count(),
                1
            );
            let context = gtk::glib::MainContext::default();
            let start = std::time::Instant::now();
            while state
                .borrow()
                .source_origins
                .get(BASELINE)
                .is_none_or(|o| !o.display_path().ends_with("hyprland-editor.lua"))
            {
                while context.pending() {
                    context.iteration(false);
                }
                assert!(
                    start.elapsed() < Duration::from_secs(20),
                    "overrides file was not imported: {}",
                    status.text()
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            // An edit becomes an hl.config in the overrides copy.
            state.borrow_mut().draft.values.insert(
                "general:border_size".into(),
                hyprland_editor_core::Value::Int(7),
            );
            let copy = gtk::Button::new();
            connect_source_copy(&copy, window, &state);
            copy.emit_clicked();
            let start = std::time::Instant::now();
            let review = loop {
                while context.pending() {
                    context.iteration(false);
                }
                if let Some(w) = gtk::Window::list_toplevels()
                    .into_iter()
                    .filter_map(|w| w.downcast::<gtk::Window>().ok())
                    .find(|w| w.title().as_deref() == Some("Review edited Lua source copy"))
                {
                    break w;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(20),
                    "no overrides copy"
                );
                std::thread::sleep(Duration::from_millis(10));
            };
            let buffer = super::test_support::descendants(review.upcast_ref())
                .into_iter()
                .find_map(|w| w.downcast::<gtk::TextView>().ok())
                .unwrap()
                .buffer();
            let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
            review.destroy();
            assert!(text.starts_with("-- Managed by Hyprland Editor"), "{text}");
            let reparsed = hyprland_editor_core::lua::parse(&text, BASELINE, &catalogue).unwrap();
            assert_eq!(
                reparsed.draft.values.get("general:border_size"),
                Some(&hyprland_editor_core::Value::Int(7)),
                "{text}"
            );
            assert!(super::overrides::has_hook(&main));
        }
        if hint.is_empty() {
            assert!(!message.contains("Included Files"), "{message}");
        } else {
            assert!(message.contains(hint), "{message}");
        }
    }
}

#[cfg(test)]
pub(super) fn test_source_persistence(window: &adw::ApplicationWindow) {
    use std::time::{Instant, SystemTime, UNIX_EPOCH};
    let root = std::env::temp_dir().join(format!(
        "he-ui-source-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let original = root.join("synthetic.lua");
    std::fs::write(
        &original,
        "-- private fixture\nhl.config{general={border_size=2}}\n",
    )
    .unwrap();
    let captured = storage::read_source(&original).unwrap();
    let catalogue = hyprland_editor_core::catalogue();
    // Fixture syntax is trusted; real-process reparsing is covered in tests/workspace.rs.
    let report = hyprland_editor_core::lua::parse(&captured.content, BASELINE, &catalogue).unwrap();
    let doc = LuaDocument::from_report(captured.content, report, &catalogue).unwrap();
    let mut draft = doc.report.draft.clone();
    draft.values.insert(
        "general:border_size".into(),
        hyprland_editor_core::Value::Int(5),
    );
    let state = super::initial_state();
    let status = gtk::Label::new(None);
    let button = gtk::Button::new();
    let version = gtk::DropDown::from_strings(&[BASELINE, "audited-main"]);
    let selection = gtk::SingleSelection::new(Some(gtk::StringList::new(&[])));
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    apply_import(
        Imported {
            migration: None,
            graph: None,
            draft,
            source: Some(doc),
            legacy: None,
            legacy_include_files: None,
            origin: Some(captured.identity.clone()),
            saved_json: false,
            monitors: vec![],
            devices: vec![],
            bindings: Default::default(),
            workspace_rules: vec![],
            rules: vec![],
            animations: Default::default(),
            gestures: Default::default(),
            session: Default::default(),
            message: "Fixture imported".into(),
        },
        &state,
        &status,
        &version,
        &selection,
        &panel,
    );
    assert!(state.borrow().dirty());
    connect_save_at(&button, window, &state, &status, Some(root.clone()));
    let wait = || {
        let start = Instant::now();
        let context = gtk::glib::MainContext::default();
        while !button.is_sensitive() {
            while context.pending() {
                context.iteration(false);
            }
            assert!(
                start.elapsed() < Duration::from_secs(4),
                "private save did not complete"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let device = hyprland_editor_core::device::Spec::new("saved-device", "test keyboard");
    state
        .borrow_mut()
        .replace_devices(vec![device.clone()])
        .unwrap();
    let monitor = hyprland_editor_core::monitor::Rule::new("saved-monitor");
    state
        .borrow_mut()
        .replace_monitors(vec![monitor.clone()])
        .unwrap();
    let animations = hyprland_editor_core::lua::parse(
        "hl.animation{leaf='windows',enabled=false}",
        BASELINE,
        &catalogue,
    )
    .unwrap()
    .animations;
    state
        .borrow_mut()
        .replace_animations(animations.clone())
        .unwrap();
    let gestures = hyprland_editor_core::lua::parse(
        "hl.gesture{fingers=3,direction='left',action={start=function()hl.dispatch(hl.dsp.no_op())end,finish=function()end}}",
        BASELINE, &catalogue,
    ).unwrap().gestures;
    state
        .borrow_mut()
        .replace_gestures(gestures.clone())
        .unwrap();
    button.emit_clicked();
    wait();
    assert!(!state.borrow().dirty());
    assert!(status
        .text()
        .starts_with("Private draft and source snapshot saved"));
    let files: Vec<_> = std::fs::read_dir(root.join("hyprland-editor"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    let saved = workspace::read(&files[0], &catalogue).unwrap();
    assert_eq!(saved.root().unwrap().origin, captured.identity);
    assert_eq!(saved.animations, animations);
    assert_eq!(saved.gestures, gestures);
    assert_eq!(saved.monitors, vec![monitor]);
    assert_eq!(saved.devices, vec![device]);
    assert_eq!(
        saved.draft.values["general:border_size"],
        hyprland_editor_core::Value::Int(5)
    );
    super::project_save::test_named_copy(window, &state);
    {
        let mut s = state.borrow_mut();
        s.source_origins.get_mut(BASELINE).unwrap().inode += 1;
    }
    assert!(
        state.borrow().dirty(),
        "a different source identity must need saving"
    );
    {
        let mut s = state.borrow_mut();
        s.source_origins.insert(BASELINE.into(), captured.identity);
        s.remember("general:border_size").unwrap();
        s.draft.values.insert(
            "general:border_size".into(),
            hyprland_editor_core::Value::Int(7),
        );
    }
    button.emit_clicked();
    {
        let mut s = state.borrow_mut();
        s.remember("general:border_size").unwrap();
        s.draft.values.insert(
            "general:border_size".into(),
            hyprland_editor_core::Value::Int(9),
        );
    }
    wait();
    assert!(status
        .text()
        .starts_with("An earlier draft revision was saved"));
    assert!(
        state.borrow().dirty(),
        "saving an earlier generation cannot clear newer edits"
    );
    assert_eq!(
        state.borrow().saved[BASELINE]["general:border_size"],
        hyprland_editor_core::Value::Int(5)
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(test)]
pub(super) fn test_graph_persistence(
    window: &adw::ApplicationWindow,
    state: &Shared,
    root: &std::path::Path,
) {
    let version = state.borrow().draft.version.clone();
    let expected_sources = state.borrow().source_graphs[&version].bundle.sources.len();
    let saved_files = || {
        std::fs::read_dir(root.join("hyprland-editor"))
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().path())
            .collect::<std::collections::BTreeSet<_>>()
    };
    let before = saved_files();
    let button = gtk::Button::new();
    let status = gtk::Label::new(None);
    connect_save_at(&button, window, state, &status, Some(root.into()));
    let wait = || {
        let start = std::time::Instant::now();
        let context = gtk::glib::MainContext::default();
        while !button.is_sensitive() {
            while context.pending() {
                context.iteration(false);
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    button.emit_clicked();
    wait();
    assert!(!state.borrow().dirty(), "{}", status.text());
    // Multiple snapshots coexist. Directory enumeration order must never pick
    // an older snapshot when this helper verifies the newly saved revision.
    let new_files = saved_files()
        .difference(&before)
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        new_files.len(),
        1,
        "A successful save must create one new private snapshot"
    );
    let path = new_files[0].clone();
    let imported = read_import(
        path.clone(),
        state.borrow().catalogue.clone(),
        version.clone(),
    )
    .unwrap();
    let document = std::sync::Arc::new(imported.source.unwrap());
    let origin = imported.origin.unwrap();
    let graph = imported.graph.unwrap();
    assert_eq!(graph.bundle.sources.len(), expected_sources);
    assert_eq!(
        graph.fingerprint,
        state.borrow().source_graphs[&version].fingerprint
    );
    assert!(
        source_workspace(path).is_err(),
        "Single-root reconciliation must not erase a graph"
    );
    // An older successful graph save cannot clear an intervening undo.
    let previous = state
        .borrow()
        .undo
        .previous_graph()
        .expect("Expected graph inverse before late save");
    button.emit_clicked();
    state.borrow_mut().undo_last();
    wait();
    assert_eq!(
        state
            .borrow()
            .source_graphs
            .get(&version)
            .map(|g| g.fingerprint.clone()),
        previous
    );
    assert!(state.borrow().dirty());
    let draft = state.borrow().draft.clone();
    let generation = state.borrow().generation;
    state
        .borrow_mut()
        .keep_graph_revision(graph, draft, document, origin, generation)
        .unwrap();
    assert!(!state.borrow().dirty());
    super::project_save::test_named_copy(window, state);
}

#[cfg(test)]
pub(super) fn test_legacy_session_editing(parent: &adw::ApplicationWindow) {
    use hyprland_editor_core::{
        legacy_session,
        session::{Draft as Session, Entry, Trigger},
        Value,
    };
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
        root: &gtk::Widget,
        name: &str,
    ) -> T {
        widgets(root)
            .into_iter()
            .find(|w| w.widget_name() == name)
            .unwrap_or_else(|| panic!("Missing widget {name}"))
            .downcast()
            .ok()
            .unwrap()
    }
    fn button(root: &gtk::Widget, name: &str) -> gtk::Button {
        widgets(root)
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
            assert!(start.elapsed() < Duration::from_secs(12));
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let root = super::test_support::TempDir::new("legacy-session-ui");
    let original = root.path().join("original.conf");
    let marker = root.path().join("never-run");
    let source=format!("# retained café\r\n$mainMod = SUPER\r\n$terminal = old application\r\nenv = GTK_THEME,Nord # environment\r\nexec-once = touch {} # startup\r\npermission = ^/usr/bin/application$,screencopy,ask # policy\r\ngeneral:border_size = 2\r\nworkspace = name:work,monitor:DP-1,border:false,layoutopt:orientation:left # workspace\r\nworkspace = 2,persistent:true,on-created-empty:never-run-workspace # hook\r\nmonitor = DP-1,2560x1440@144,0x0,1 # display\r\nmonitor = HDMI-A-1,disable\r\nmonitor = DP-1,transform,1 # rotation\r\nmonitor = DP-1,addreserved,10,20,30,40 # reserved\r\nmonitorv2 {{ # HDR block\r\n output = DP-2\r\n supports_hdr = 1 # keep HDR\r\n max_luminance = 1000 # luminance\r\n}} # close HDR\r\nanimations {{ # motion\r\n bezier = ease,0.1,0.2,0.3,0.4 # curve\r\n animation = windows,1,8,ease,popin # branch\r\n animation = windowsOut,0,ignored,missing,ignored # off\r\n}} # close motion\r\ndevice {{ # pointer block\r\n name = fixture-pointer\r\n sensitivity = 0.2 # sensitivity\r\n scroll_factor = -1 # native sentinel\r\n enabled = 2 # raw flag\r\n repeat_rate = 25 # rate\r\n tap-to-click = yes # native alias\r\n}} # close pointer\r\ndevice {{\r\n name = fixture-tablet\r\n pressure_range_min = -2 # native pressure\r\n region_size = -1 2 # native region\r\n}}\r\nwindowrule {{ # browser rule\r\n name = fixture-browser\r\n match:class = ^firefox$ # class\r\n opacity = 0.9 override # alpha\r\n float = yes\r\n}}\r\nlayerrule {{ # layer rule\r\n name = fixture-panel\r\n match:namespace = ^waybar$\r\n enable = 1 # layer disable\r\n blur = on\r\n}}\r\nwindowrule = match:class ^foot$, tag +a, tag +b # ordered effects\r\ngesturep = 3,horizontal,mod:SUPER,scale:2,workspace # swipe\r\ngesture = 4,pinch,cursorZoom,2.5,mult # zoom\r\ngesture = 3,up,dispatcher,exec,old gesture app # gesture command\r\nbind = $mainMod,Return,exec,$terminal # shortcut\r\nsubmap = resize\r\nbind = SUPER,catchall,submap,reset\r\nsubmap = reset\r\nunbind = SUPER,Q\r\nexec = $unresolved\r\nsource = missing.conf\r\n",marker.display());
    std::fs::write(&original, &source).unwrap();
    let catalogue = hyprland_editor_core::catalogue();
    let imported = read_import(original.clone(), catalogue.clone(), BASELINE.into()).unwrap();
    assert_eq!(imported.session.entries.len(), 3);
    assert_eq!(imported.monitors.len(), 5);
    let worker::Response::LegacyParsed(parsed) = worker::run(worker::Request::ParseLegacy {
        source: source.clone(),
        binding_variables: true,
    })
    .unwrap() else {
        panic!("wrong legacy parser response")
    };
    assert_eq!(parsed.monitors.rules, imported.monitors);
    assert_eq!(parsed.workspaces.rules, imported.workspace_rules);
    assert_eq!(parsed.animations.draft, imported.animations);
    assert_eq!(imported.animations.declarations.len(), 3);
    assert_eq!(parsed.gestures.draft, imported.gestures);
    assert_eq!(imported.gestures.declarations.len(), 3);
    assert_eq!(parsed.devices.devices, imported.devices);
    assert_eq!(imported.devices.len(), 2);
    assert_eq!(parsed.rules.rules, imported.rules);
    assert_eq!(imported.rules.len(), 3);
    assert_eq!(imported.workspace_rules.len(), 2);
    assert_eq!(parsed.bindings.draft.entries.len(), 5);
    assert_eq!(
        imported.bindings.legacy.as_ref().unwrap(),
        &parsed.bindings.draft
    );
    std::fs::remove_file(&original).unwrap();
    let state = super::initial_state();
    let status = gtk::Label::new(None);
    let version = gtk::DropDown::from_strings(&[BASELINE, hyprland_editor_core::AUDITED_MAIN]);
    let selection = gtk::SingleSelection::new(Some(gtk::StringList::new(&[])));
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    apply_import(imported, &state, &status, &version, &selection, &panel);
    let shortcuts = super::bindings::show(parent, &state, &status);
    assert_eq!(
        shortcuts.title().as_deref(),
        Some("Legacy Shortcuts and Submaps")
    );
    let settle = || {
        for _ in 0..5 {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let row_tip = |i: usize, tip: &str| {
        widgets(
            named::<gtk::Widget>(shortcuts.upcast_ref(), &format!("legacy-bind-row-{i}"))
                .upcast_ref(),
        )
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.tooltip_text().as_deref() == Some(tip))
        .unwrap_or_else(|| panic!("{tip}"))
        .emit_clicked();
        settle();
    };
    let undo = || {
        named::<gtk::Button>(shortcuts.upcast_ref(), "legacy-bind-undo").emit_clicked();
        settle();
    };
    let expander = |prefix: &str| {
        widgets(shortcuts.upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<adw::ExpanderRow>().ok())
            .find(|e| e.title().starts_with(prefix))
            .unwrap_or_else(|| panic!("{prefix}"))
    };
    let argument: gtk::Entry = named(shortcuts.upcast_ref(), "legacy-bind-argument");
    argument.set_text("$unresolved");
    let generation = state.borrow().generation;
    button(shortcuts.upcast_ref(), "Update Entry").emit_clicked();
    assert_eq!(state.borrow().generation, generation);
    assert_eq!(argument.text(), "$unresolved");
    argument.set_text("new shortcut application,with,commas");
    expander("Behavior and device filters").set_expanded(true);
    let description: gtk::Entry = named(shortcuts.upcast_ref(), "legacy-bind-description");
    description.set_text("Launch application");
    let enabled = widgets(shortcuts.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
        .find(|c| c.label().as_deref() == Some("Include description"))
        .unwrap();
    enabled.set_active(true);
    button(shortcuts.upcast_ref(), "Update Entry").emit_clicked();
    settle();
    let expected_bindings = state.borrow().bindings[BASELINE].clone();
    assert!(state.borrow().dirty());
    named::<gtk::Button>(shortcuts.upcast_ref(), "legacy-bind-materialize").emit_clicked();
    settle();
    assert_eq!(
        state.borrow().bindings[BASELINE]
            .legacy
            .as_ref()
            .unwrap()
            .source_links[0],
        None
    );
    undo();
    assert_eq!(state.borrow().bindings[BASELINE], expected_bindings);
    row_tip(0, "Duplicate");
    assert_eq!(
        state.borrow().bindings[BASELINE]
            .legacy
            .as_ref()
            .unwrap()
            .entries
            .len(),
        6
    );
    undo();
    assert_eq!(state.borrow().bindings[BASELINE], expected_bindings);
    let pick = |i: usize| {
        named::<adw::ActionRow>(shortcuts.upcast_ref(), &format!("legacy-bind-row-{i}"))
            .emit_by_name::<()>("activated", &[]);
        settle();
    };
    pick(2);
    expander("Shortcut ·").set_expanded(true);
    let catchall = widgets(shortcuts.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
        .find(|c| c.label().as_deref() == Some("Catch All (Submap Only)"))
        .unwrap();
    assert!(catchall.is_active());
    let alt = widgets(shortcuts.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
        .find(|c| c.label().as_deref() == Some("ALT"))
        .unwrap();
    alt.set_active(true);
    button(shortcuts.upcast_ref(), "Update Entry").emit_clicked();
    settle();
    assert!(
        matches!(&state.borrow().bindings[BASELINE].legacy.as_ref().unwrap().entries[2],hyprland_editor_core::legacy_binding::Entry::Bind{chord,..}if chord.modifiers.contains(&"ALT".into())&&chord.modifiers.contains(&"SUPER".into())&&chord.keys==["catchall"])
    );
    undo();
    assert_eq!(state.borrow().bindings[BASELINE], expected_bindings);
    pick(0);
    if let Some(path) = std::env::var_os("HYPRLAND_EDITOR_TEST_CAPTURE") {
        shortcuts.set_default_size(360, 800);
        shortcuts.present();
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_millis(250) {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let paintable = gtk::WidgetPaintable::new(Some(&shortcuts));
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(
            &snapshot,
            shortcuts.width() as f64,
            shortcuts.height() as f64,
        );
        shortcuts
            .renderer()
            .unwrap()
            .render_texture(snapshot.to_node().expect("legacy shortcut frame"), None)
            .save_to_png(format!(
                "{}.legacy-bindings.png",
                std::path::Path::new(&path).display()
            ))
            .unwrap();
        assert!(
            shortcuts.width() <= 360,
            "shortcut editor width {}",
            shortcuts.width()
        );
    }
    shortcuts.destroy();
    let window = super::session_editor::show(parent, &state, &status);
    let value: gtk::TextView = named(window.upcast_ref(), "session-env-value");
    value.buffer().set_text("New##theme,{{literal}}");
    let flag: gtk::DropDown = named(window.upcast_ref(), "session-env-dbus");
    flag.set_selected(2);
    let epoch = state.borrow().generation;
    button(window.upcast_ref(), "Update Entry").emit_clicked();
    wait(|| state.borrow().generation != epoch);
    named::<adw::ActionRow>(window.upcast_ref(), "session-row-1")
        .emit_by_name::<()>("activated", &[]);
    wait(|| {
        widgets(window.upcast_ref())
            .iter()
            .any(|w| w.widget_name() == "session-command")
    });
    let command: gtk::Entry = named(window.upcast_ref(), "session-command");
    command.set_text("new startup application");
    let mode: gtk::DropDown = named(window.upcast_ref(), "session-command-legacy-mode");
    assert_eq!(mode.selected(), 0);
    mode.set_selected(1);
    let epoch = state.borrow().generation;
    button(window.upcast_ref(), "Update Entry").emit_clicked();
    wait(|| state.borrow().generation != epoch);
    window.destroy();
    let monitors = super::monitors::show(parent, &state, &status);
    let monitor_root: gtk::Widget = monitors.clone().upcast();
    let settle = || {
        for _ in 0..5 {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let open_monitor = |root: &gtk::Widget, i: usize| {
        named::<adw::ActionRow>(root, &format!("monitor-row-{i}"))
            .emit_by_name::<()>("activated", &[]);
        settle();
    };
    let field_rows = |root: &gtk::Widget| {
        widgets(root)
            .into_iter()
            .filter(|w| w.is::<adw::ExpanderRow>() && w.widget_name().starts_with("monitor-field-"))
            .count()
    };
    let monitor_field = |root: &gtk::Widget, key: &str| -> gtk::Widget {
        let row: adw::ExpanderRow = named(root, &format!("monitor-field-{key}"));
        row.set_expanded(true);
        row.upcast()
    };
    open_monitor(&monitor_root, 2);
    assert_eq!(
        named::<gtk::DropDown>(&monitor_root, "monitor-legacy-operation").selected(),
        2
    );
    assert_eq!(field_rows(&monitor_root), 1);
    named::<gtk::DropDown>(
        &monitor_field(&monitor_root, "transform"),
        "monitor-transform",
    )
    .set_selected(3);
    named::<gtk::Button>(&monitor_root, "monitor-field-apply-transform").emit_clicked();
    settle();
    assert_eq!(
        state.borrow().monitors[BASELINE][2].fields["transform"],
        Value::Int(3)
    );
    // Operation conversion is explicit and undo restores every field.
    open_monitor(&monitor_root, 0);
    let original_rule = state.borrow().monitors[BASELINE][0].clone();
    named::<gtk::DropDown>(&monitor_root, "monitor-legacy-operation").set_selected(3);
    button(&monitor_root, "Change Monitor Operation").emit_clicked();
    settle();
    assert_eq!(
        state.borrow().monitors[BASELINE][0].legacy_operation,
        Some(hyprland_editor_core::monitor::LegacyOperation::Reserved)
    );
    assert_eq!(field_rows(&monitor_root), 2);
    named::<gtk::Button>(&monitor_root, "monitor-undo").emit_clicked();
    settle();
    assert_eq!(state.borrow().monitors[BASELINE][0], original_rule);
    open_monitor(&monitor_root, 2);
    if let Some(path) = std::env::var_os("HYPRLAND_EDITOR_TEST_CAPTURE") {
        monitors.set_default_size(360, 800);
        monitors.present();
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_millis(250) {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let paintable = gtk::WidgetPaintable::new(Some(&monitors));
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(&snapshot, monitors.width() as f64, monitors.height() as f64);
        monitors
            .renderer()
            .unwrap()
            .render_texture(snapshot.to_node().expect("legacy monitor frame"), None)
            .save_to_png(format!(
                "{}.legacy-monitors.png",
                std::path::Path::new(&path).display()
            ))
            .unwrap();
        assert!(
            monitors.width() <= 360,
            "legacy monitor width {}",
            monitors.width()
        );
    }
    monitors.destroy();
    {
        let mut s = state.borrow_mut();
        s.remember("general:border_size").unwrap();
        s.draft
            .values
            .insert("general:border_size".into(), Value::Int(5));
    }
    let block_editor = super::monitors::show(parent, &state, &status);
    let block_root: gtk::Widget = block_editor.clone().upcast();
    open_monitor(&block_root, 4);
    assert_eq!(
        named::<gtk::DropDown>(&block_root, "monitor-legacy-operation").selected(),
        4
    );
    assert_eq!(field_rows(&block_root), 22);
    let value = widgets(&monitor_field(&block_root, "max_luminance"))
        .into_iter()
        .find_map(|widget| widget.downcast::<gtk::SpinButton>().ok())
        .unwrap();
    assert_eq!(value.value(), 1000.0);
    value.set_value(1300.0);
    drop(value);
    named::<gtk::Button>(&block_root, "monitor-field-apply-max_luminance").emit_clicked();
    settle();
    assert_eq!(
        state.borrow().monitors[BASELINE][4].fields["max_luminance"],
        Value::Int(1300)
    );
    if let Some(path) = std::env::var_os("HYPRLAND_EDITOR_TEST_CAPTURE") {
        block_editor.set_default_size(360, 800);
        block_editor.present();
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_millis(250) {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let paintable = gtk::WidgetPaintable::new(Some(&block_editor));
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(
            &snapshot,
            block_editor.width() as f64,
            block_editor.height() as f64,
        );
        block_editor
            .renderer()
            .unwrap()
            .render_texture(snapshot.to_node().expect("monitor block frame"), None)
            .save_to_png(format!(
                "{}.monitor-block.png",
                std::path::Path::new(&path).display()
            ))
            .unwrap();
        assert!(
            block_editor.width() <= 360,
            "block editor width {}",
            block_editor.width()
        );
    }
    block_editor.destroy();
    let workspace_editor = super::workspaces::show(parent, &state, &status);
    let settle = || {
        let context = gtk::glib::MainContext::default();
        while context.pending() {
            context.iteration(false);
        }
    };
    let first: adw::ActionRow = named(workspace_editor.upcast_ref(), "workspace-rule-0");
    assert!(first.has_css_class("selected-rule"));
    let field_rows = widgets(workspace_editor.upcast_ref())
        .into_iter()
        .filter(|w| w.widget_name().starts_with("workspace-field-"))
        .count();
    assert_eq!(field_rows, 14, "imported rules have no float_gaps row");
    let enabled: adw::ComboRow = named(workspace_editor.upcast_ref(), "workspace-enabled");
    assert!(!enabled.is_visible());
    // A field changes the draft at once, without an Update button.
    let no_border: adw::SwitchRow =
        named(workspace_editor.upcast_ref(), "workspace-field-no_border");
    assert!(no_border.is_active());
    no_border.set_active(false);
    assert_eq!(
        state.borrow().workspace_rules[BASELINE][0].fields["no_border"],
        Value::Bool(false),
        "{}",
        named::<gtk::Label>(workspace_editor.upcast_ref(), "workspace-feedback").text()
    );
    for expander in widgets(workspace_editor.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Expander>().ok())
    {
        expander.set_expanded(true);
    }
    let option_value: gtk::Entry = named(workspace_editor.upcast_ref(), "workspace-option-value");
    option_value.set_text("center");
    button(workspace_editor.upcast_ref(), "Add Option").emit_clicked();
    let option_name: gtk::Entry = named(workspace_editor.upcast_ref(), "workspace-option-name");
    option_name.set_text("custom");
    option_value.set_text("one:two");
    button(workspace_editor.upcast_ref(), "Apply Options").emit_clicked();
    assert_eq!(
        state.borrow().workspace_rules[BASELINE][0].layout_options["orientation"],
        Value::String("center".into()),
        "{}",
        named::<gtk::Label>(workspace_editor.upcast_ref(), "workspace-feedback").text()
    );
    assert_eq!(
        state.borrow().workspace_rules[BASELINE][0].layout_options["custom"],
        Value::String("one:two".into())
    );
    settle();
    let first: adw::ActionRow = named(workspace_editor.upcast_ref(), "workspace-rule-0");
    widgets(first.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.tooltip_text().as_deref() == Some("Duplicate"))
        .unwrap()
        .emit_clicked();
    settle();
    assert_eq!(state.borrow().workspace_rules[BASELINE].len(), 3);
    named::<gtk::Button>(workspace_editor.upcast_ref(), "workspace-undo").emit_clicked();
    assert_eq!(state.borrow().workspace_rules[BASELINE].len(), 2);
    if let Some(path) = std::env::var_os("HYPRLAND_EDITOR_TEST_CAPTURE") {
        workspace_editor.set_default_size(360, 760);
        for _ in 0..10 {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            workspace_editor.width() <= 360,
            "workspace form width {}",
            workspace_editor.width()
        );
        let paintable = gtk::WidgetPaintable::new(Some(&workspace_editor));
        let snap = gtk::Snapshot::new();
        paintable.snapshot(
            &snap,
            workspace_editor.width() as f64,
            workspace_editor.height() as f64,
        );
        workspace_editor
            .renderer()
            .unwrap()
            .render_texture(snap.to_node().unwrap(), None)
            .save_to_png(format!("{}.legacy-workspaces.png", path.to_string_lossy()))
            .unwrap();
    }
    workspace_editor.destroy();
    let expected_workspaces = state.borrow().workspace_rules[BASELINE].clone();
    let animation_editor = super::animations::show(parent, &state, &status);
    let animation_root: gtk::Widget = animation_editor.clone().upcast();
    let settle = || {
        for _ in 0..5 {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let press = |name: &str| {
        named::<gtk::Button>(&animation_root, name).emit_clicked();
        settle();
    };
    assert!(
        named::<adw::ActionRow>(&animation_root, "animation-row-0").has_css_class("selected-rule")
    );
    assert!(widgets(&animation_root)
        .iter()
        .all(|w| w.widget_name() != "animation-add-spring"));
    named::<gtk::Entry>(&animation_root, "animation-point-0").set_text("2.5");
    press("animation-apply");
    {
        let hyprland_editor_core::animation::Operation::Curve(c) =
            &state.borrow().animations[BASELINE].declarations[0].operation
        else {
            panic!()
        };
        let hyprland_editor_core::animation::CurveKind::Bezier { points } = &c.shape else {
            panic!()
        };
        assert_eq!(points[0][0], Value::Float(2.5));
    }
    named::<adw::ActionRow>(&animation_root, "animation-row-1")
        .emit_by_name::<()>("activated", &[]);
    settle();
    named::<gtk::Entry>(&animation_root, "animation-speed").set_text("150");
    press("animation-apply");
    {
        let hyprland_editor_core::animation::Operation::Node(n) =
            &state.borrow().animations[BASELINE].declarations[1].operation
        else {
            panic!()
        };
        assert_eq!(n.speed, Some(Value::Float(150.)));
    }
    widgets(&named::<gtk::Widget>(&animation_root, "animation-row-1"))
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.tooltip_text().as_deref() == Some("Duplicate"))
        .unwrap()
        .emit_clicked();
    settle();
    assert_eq!(state.borrow().animations[BASELINE].declarations.len(), 4);
    press("animation-undo");
    assert_eq!(state.borrow().animations[BASELINE].declarations.len(), 3);
    if let Some(path) = std::env::var_os("HYPRLAND_EDITOR_TEST_CAPTURE") {
        named::<adw::ActionRow>(&animation_root, "animation-row-0")
            .emit_by_name::<()>("activated", &[]);
        settle();
        let (minimum, _, _, _) = animation_editor
            .content()
            .unwrap()
            .measure(gtk::Orientation::Horizontal, -1);
        assert!(
            minimum <= 350,
            "Expanded animation form requires {minimum}px"
        );
        animation_editor.set_default_size(360, 760);
        for _ in 0..10 {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            animation_editor.width() <= 360,
            "Animation width {}",
            animation_editor.width()
        );
        let paintable = gtk::WidgetPaintable::new(Some(&animation_editor));
        let snap = gtk::Snapshot::new();
        paintable.snapshot(
            &snap,
            animation_editor.width() as f64,
            animation_editor.height() as f64,
        );
        animation_editor
            .renderer()
            .unwrap()
            .render_texture(snap.to_node().unwrap(), None)
            .save_to_png(format!("{}.legacy-animations.png", path.to_string_lossy()))
            .unwrap();
    }
    animation_editor.destroy();
    let expected_animations = state.borrow().animations[BASELINE].clone();
    let gesture_editor = super::gestures::show(parent, &state, &status);
    let gesture_root: gtk::Widget = gesture_editor.clone().upcast();
    let settle = || {
        for _ in 0..5 {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let open_gesture = |i: usize| {
        named::<adw::ActionRow>(&gesture_root, &format!("gesture-row-{i}"))
            .emit_by_name::<()>("activated", &[]);
        settle();
    };
    let press = |name: &str| {
        named::<gtk::Button>(&gesture_root, name).emit_clicked();
        settle();
    };
    assert!(named::<adw::ActionRow>(&gesture_root, "gesture-row-0").has_css_class("selected-rule"));
    named::<gtk::Entry>(&gesture_root, "gesture-scale").set_text("20");
    press("gesture-scale-apply");
    assert_eq!(
        state.borrow().gestures[BASELINE].declarations[0]
            .identity(BASELINE)
            .unwrap()
            .scale_bits,
        10f32.to_bits()
    );
    open_gesture(1);
    named::<gtk::DropDown>(&gesture_root, "gesture-mode-preset").set_selected(7);
    press("gesture-extra-apply");
    assert_eq!(
        state.borrow().gestures[BASELINE].declarations[1].mode,
        Some(Value::String("live".into()))
    );
    open_gesture(2);
    named::<gtk::Entry>(&gesture_root, "legacy-bind-argument")
        .set_text("new gesture app, with,commas");
    press("gesture-action-apply");
    assert!(
        matches!(&state.borrow().gestures[BASELINE].declarations[2].action,hyprland_editor_core::gesture::GestureAction::NativeDispatcher{name,argument}if name=="exec"&&argument=="new gesture app, with,commas")
    );
    widgets(&named::<gtk::Widget>(&gesture_root, "gesture-row-2"))
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.tooltip_text().as_deref() == Some("Duplicate"))
        .unwrap()
        .emit_clicked();
    settle();
    assert_eq!(state.borrow().gestures[BASELINE].declarations.len(), 4);
    press("gesture-undo");
    assert_eq!(state.borrow().gestures[BASELINE].declarations.len(), 3);
    if let Some(path) = std::env::var_os("HYPRLAND_EDITOR_TEST_CAPTURE") {
        open_gesture(0);
        let (min, _, _, _) = gesture_editor
            .content()
            .unwrap()
            .measure(gtk::Orientation::Horizontal, -1);
        assert!(min <= 350, "Expanded gesture form requires {min}px");
        gesture_editor.set_default_size(360, 760);
        for _ in 0..10 {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            gesture_editor.width() <= 360,
            "Gesture width {}",
            gesture_editor.width()
        );
        let paintable = gtk::WidgetPaintable::new(Some(&gesture_editor));
        let snap = gtk::Snapshot::new();
        paintable.snapshot(
            &snap,
            gesture_editor.width() as f64,
            gesture_editor.height() as f64,
        );
        gesture_editor
            .renderer()
            .unwrap()
            .render_texture(snap.to_node().unwrap(), None)
            .save_to_png(format!("{}.legacy-gestures.png", path.to_string_lossy()))
            .unwrap();
    }
    gesture_editor.destroy();
    let expected_gestures = state.borrow().gestures[BASELINE].clone();
    let device_editor = super::devices::show(parent, &state, &status, None);
    let device_root: gtk::Widget = device_editor.clone().upcast();
    let settle = || {
        for _ in 0..5 {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let devices_now = || state.borrow().devices[BASELINE].clone();
    let field_row = |key: &str| -> gtk::Widget {
        let row: adw::ExpanderRow = named(&device_root, &format!("device-field-{key}"));
        row.set_expanded(true);
        row.upcast()
    };
    let apply_field = |key: &str| {
        named::<gtk::Button>(&field_row(key), &format!("device-field-apply-{key}")).emit_clicked();
        settle();
    };
    let selected_device = |i: usize| {
        named::<adw::ActionRow>(&device_root, &format!("device-row-{i}"))
            .has_css_class("selected-rule")
    };
    let open_device = |i: usize| {
        named::<adw::ActionRow>(&device_root, &format!("device-row-{i}"))
            .emit_by_name::<()>("activated", &[]);
        settle();
    };
    assert!(selected_device(0));
    assert_eq!(
        widgets(&device_root)
            .into_iter()
            .filter(|w| w.is::<adw::ExpanderRow>() && w.widget_name().starts_with("device-field-"))
            .count(),
        47
    );
    let number: gtk::Entry = named(&field_row("scroll_factor"), "device-native-number");
    assert_eq!(number.text(), "-1");
    // An invalid value keeps the device selected and the text in place.
    number.set_text("invalid");
    open_device(1);
    assert!(selected_device(0));
    assert_eq!(number.text(), "invalid");
    assert_eq!(devices_now()[0].fields["scroll_factor"], Value::Float(-1.));
    number.set_text("2.5");
    drop(number);
    apply_field("scroll_factor");
    assert_eq!(devices_now()[0].fields["scroll_factor"], Value::Float(2.5));
    named::<gtk::CheckButton>(&field_row("repeat_rate"), "device-native-value-mode")
        .set_active(true);
    named::<gtk::Entry>(&field_row("repeat_rate"), "device-native-number").set_text("500");
    apply_field("repeat_rate");
    assert_eq!(devices_now()[0].fields["repeat_rate"], Value::Int(500));
    assert!(
        named::<gtk::CheckButton>(&field_row("repeat_rate"), "device-native-value-mode")
            .is_active()
    );
    named::<gtk::Entry>(&field_row("enabled"), "device-native-number").set_text("3");
    apply_field("enabled");
    assert_eq!(devices_now()[0].fields["enabled"], Value::Int(3));
    named::<adw::ExpanderRow>(&device_root, "device-target-section").set_expanded(true);
    let name: gtk::Entry = named(&device_root, "device-name");
    name.set_text("");
    open_device(1);
    assert!(selected_device(0));
    assert_eq!(name.text(), "");
    name.set_text("renamed-pointer");
    drop(name);
    open_device(1);
    assert!(selected_device(1));
    assert_eq!(devices_now()[0].name, "renamed-pointer");
    named::<gtk::Entry>(&field_row("region_size"), "device-native-x").set_text("-2.5");
    named::<gtk::Entry>(&field_row("region_size"), "device-native-y").set_text("3.25");
    named::<gtk::Entry>(&field_row("pressure_range_min"), "device-native-number").set_text("-3");
    // Apply puts every open setting's form into the draft.
    apply_field("pressure_range_min");
    assert_eq!(
        devices_now()[1].fields["region_size"],
        Value::Vec2([-2.5, 3.25])
    );
    assert_eq!(
        devices_now()[1].fields["pressure_range_min"],
        Value::Float(-3.)
    );
    widgets(&named::<gtk::Widget>(&device_root, "device-row-1"))
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.tooltip_text().as_deref() == Some("Duplicate"))
        .unwrap()
        .emit_clicked();
    settle();
    assert_eq!(devices_now().len(), 3);
    named::<gtk::Button>(&device_root, "device-undo").emit_clicked();
    settle();
    assert_eq!(devices_now().len(), 2);
    if let Some(path) = std::env::var_os("HYPRLAND_EDITOR_TEST_CAPTURE") {
        open_device(0);
        field_row("enabled");
        let (min, _, _, _) = device_editor
            .content()
            .unwrap()
            .measure(gtk::Orientation::Horizontal, -1);
        assert!(min <= 350, "Native device form requires {min}px");
        device_editor.set_default_size(360, 760);
        for _ in 0..10 {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            device_editor.width() <= 360,
            "Device width {}",
            device_editor.width()
        );
        let paintable = gtk::WidgetPaintable::new(Some(&device_editor));
        let snap = gtk::Snapshot::new();
        paintable.snapshot(
            &snap,
            device_editor.width() as f64,
            device_editor.height() as f64,
        );
        device_editor
            .renderer()
            .unwrap()
            .render_texture(snap.to_node().unwrap(), None)
            .save_to_png(format!("{}.legacy-devices.png", path.to_string_lossy()))
            .unwrap();
    }
    device_editor.destroy();
    let rule_editor = super::rules::show(parent, &state, &status);
    let rule_root: gtk::Widget = rule_editor.clone().upcast();
    let settle = || {
        for _ in 0..5 {
            let context = gtk::glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let rules_now = || state.borrow().rules[BASELINE].clone();
    // Put native text into the effect at `at` of the selected rule.
    let native_effect = |at: usize, text: &str| {
        let row: adw::ExpanderRow = named(&rule_root, &format!("rule-effect-{at}"));
        let row: gtk::Widget = row.upcast();
        named::<gtk::CheckButton>(&row, "rule-native-text-mode").set_active(true);
        named::<gtk::Entry>(&row, "rule-native-text").set_text(text);
        named::<gtk::Button>(&row, &format!("rule-effect-apply-{at}")).emit_clicked();
        settle();
    };
    let add_effect: adw::ComboRow = named(&rule_root, "rule-add-effect");
    assert_eq!(add_effect.model().unwrap().n_items(), 58);
    drop(add_effect);
    let opacity = rules_now()[0]
        .effects
        .iter()
        .position(|e| e.key == "opacity")
        .unwrap();
    native_effect(opacity, "0.5 0.25 override");
    assert_eq!(
        rules_now()[0].effects[opacity].value,
        hyprland_editor_core::rule::EffectValue::Literal(Value::String("0.5 0.25 override".into()))
    );
    // A typed name is committed when switching rules.
    named::<adw::EntryRow>(&rule_root, "rule-name").set_text("renamed-browser");
    named::<adw::ActionRow>(&rule_root, "rule-row-1").emit_by_name::<()>("activated", &[]);
    settle();
    assert_eq!(rules_now()[0].name.as_deref(), Some("renamed-browser"));
    assert!(named::<adw::ActionRow>(&rule_root, "rule-row-1").has_css_class("selected-rule"));
    // An invalid enable integer keeps the rule selected.
    named::<gtk::DropDown>(&rule_root, "rule-native-enable-mode").set_selected(3);
    named::<gtk::Entry>(&rule_root, "rule-native-enable").set_text("x");
    named::<adw::ActionRow>(&rule_root, "rule-row-2").emit_by_name::<()>("activated", &[]);
    settle();
    assert!(named::<adw::ActionRow>(&rule_root, "rule-row-1").has_css_class("selected-rule"));
    assert!(!named::<gtk::Label>(&rule_root, "rule-feedback")
        .text()
        .is_empty());
    named::<gtk::DropDown>(&rule_root, "rule-native-enable-mode").set_selected(1);
    named::<gtk::Button>(&rule_root, "rule-native-enable-apply").emit_clicked();
    settle();
    assert_eq!(rules_now()[1].legacy.as_ref().unwrap().enable, Some(0));
    named::<adw::ActionRow>(&rule_root, "rule-row-2").emit_by_name::<()>("activated", &[]);
    settle();
    // Repeated inline effects are edited by position.
    native_effect(1, "+c");
    assert_eq!(
        rules_now()[2].effects[0].value,
        hyprland_editor_core::rule::EffectValue::Literal(Value::String("+a".into()))
    );
    assert_eq!(
        rules_now()[2].effects[1].value,
        hyprland_editor_core::rule::EffectValue::Literal(Value::String("+c".into()))
    );
    widgets(&named::<gtk::Widget>(&rule_root, "rule-row-2"))
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.tooltip_text().as_deref() == Some("Duplicate"))
        .unwrap()
        .emit_clicked();
    settle();
    assert_eq!(rules_now().len(), 4);
    named::<gtk::Button>(&rule_root, "rule-undo").emit_clicked();
    settle();
    assert_eq!(rules_now().len(), 3);
    if let Some(path) = std::env::var_os("HYPRLAND_EDITOR_TEST_CAPTURE") {
        named::<adw::ActionRow>(&rule_root, "rule-row-0").emit_by_name::<()>("activated", &[]);
        settle();
        let row: adw::ExpanderRow = named(&rule_root, &format!("rule-effect-{opacity}"));
        row.set_expanded(true);
        let (min, _, _, _) = rule_editor
            .content()
            .unwrap()
            .measure(gtk::Orientation::Horizontal, -1);
        assert!(min <= 350, "Native rule requires {min}px");
        rule_editor.set_default_size(360, 760);
        for _ in 0..10 {
            settle();
        }
        assert!(rule_editor.width() <= 360);
        let p = gtk::WidgetPaintable::new(Some(&rule_editor));
        let snap = gtk::Snapshot::new();
        p.snapshot(
            &snap,
            rule_editor.width() as f64,
            rule_editor.height() as f64,
        );
        rule_editor
            .renderer()
            .unwrap()
            .render_texture(snap.to_node().unwrap(), None)
            .save_to_png(format!("{}.legacy-rules.png", path.to_string_lossy()))
            .unwrap();
    }
    rule_editor.destroy();
    let expected_rules = state.borrow().rules[BASELINE].clone();
    let expected_devices = state.borrow().devices[BASELINE].clone();
    let expected = state.borrow().session[BASELINE].clone();
    let snapshot = captured_workspace(&state.borrow()).unwrap();
    assert!(snapshot.legacy_session_origin_sha256.is_some());
    assert!(snapshot.legacy_session_schema_sha256.is_some());
    assert!(snapshot.legacy_monitor_schema_sha256.is_some());
    assert!(snapshot.legacy_binding_schema_sha256.is_some());
    assert!(snapshot.legacy_workspace_schema_sha256.is_some());
    assert!(snapshot.legacy_animation_schema_sha256.is_some());
    assert!(snapshot.legacy_gesture_schema_sha256.is_some());
    assert!(snapshot.legacy_device_schema_sha256.is_some());
    assert!(snapshot.legacy_rule_schema_sha256.is_some());
    let expected_monitors = state.borrow().monitors[BASELINE].clone();
    let saved = root.path().join("current.hye");
    std::fs::write(&saved, snapshot.to_json(&catalogue).unwrap()).unwrap();
    let imported = read_import(saved, catalogue.clone(), BASELINE.into()).unwrap();
    assert_eq!(imported.session, expected);
    assert_eq!(imported.monitors, expected_monitors);
    assert_eq!(imported.bindings, expected_bindings);
    assert_eq!(imported.workspace_rules, expected_workspaces);
    assert_eq!(imported.animations, expected_animations);
    assert_eq!(imported.gestures, expected_gestures);
    assert_eq!(imported.devices, expected_devices);
    assert_eq!(imported.rules, expected_rules);
    assert!(imported.saved_json);
    let copy = gtk::Button::new();
    connect_source_copy(&copy, parent, &state);
    copy.emit_clicked();
    wait(|| copy.is_sensitive());
    let review = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| w.title().as_deref() == Some("Review edited legacy source copy"))
        .unwrap();
    let view = widgets(review.upcast_ref())
        .into_iter()
        .find_map(|w| w.downcast::<gtk::TextView>().ok())
        .unwrap();
    let buffer = view.buffer();
    let output = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    assert!(output.contains("execr-once = new startup application"));
    assert!(output.contains("new shortcut application,with,commas # shortcut"));
    assert!(output.contains("bindd = $mainMod,Return,Launch application,exec,new shortcut application,with,commas # shortcut"));
    assert!(output.contains("$terminal = old application\r\n"));
    assert_eq!(
        hyprland_editor_core::legacy_binding::inspect(&output)
            .unwrap()
            .draft,
        expected_bindings.legacy.clone().unwrap()
    );
    assert!(output.contains("border_size = 5"));
    assert!(output.contains("monitor = DP-1,transform,3 # rotation"));
    assert!(output.contains("max_luminance = 1300 # luminance\r\n"));
    assert!(output.contains("# keep HDR\r\n") && output.contains("} # close HDR\r\n"));
    assert_eq!(
        hyprland_editor_core::legacy_monitor::export(
            &hyprland_editor_core::legacy_monitor::inspect(&output)
                .unwrap()
                .rules
        )
        .unwrap(),
        hyprland_editor_core::legacy_monitor::export(&expected_monitors).unwrap()
    );
    assert!(output.contains("border:true"));
    assert!(output.contains("layoutopt:custom:one:two"));
    assert!(output.contains("# workspace\r\n"));
    assert_eq!(
        hyprland_editor_core::legacy_workspace::export(
            &hyprland_editor_core::legacy_workspace::inspect(&output)
                .unwrap()
                .rules
        )
        .unwrap(),
        hyprland_editor_core::legacy_workspace::export(&expected_workspaces).unwrap()
    );
    assert!(output.contains("animation = windows,1,150,ease,popin # branch\r\n"));
    assert!(output.contains("# curve\r\n"));
    assert_eq!(
        hyprland_editor_core::legacy_animation::export(
            &hyprland_editor_core::legacy_animation::inspect(&output)
                .unwrap()
                .draft
        )
        .unwrap(),
        hyprland_editor_core::legacy_animation::export(&expected_animations).unwrap()
    );
    assert!(output.contains("gesturep = 3,horizontal,mod:SUPER,scale:20,workspace # swipe\r\n"));
    assert!(output.contains("# gesture command\r\n"));
    assert_eq!(
        hyprland_editor_core::legacy_gesture::export(
            &hyprland_editor_core::legacy_gesture::inspect(&output)
                .unwrap()
                .draft
        )
        .unwrap(),
        hyprland_editor_core::legacy_gesture::export(&expected_gestures).unwrap()
    );
    assert!(output.contains("repeat_rate = 500 # rate\r\n"));
    assert!(output.contains("enabled = 3 # raw flag\r\n"));
    assert!(output.contains("tap-to-click = yes # native alias\r\n"));
    assert_eq!(
        hyprland_editor_core::legacy_device::export(
            &hyprland_editor_core::legacy_device::inspect(&output)
                .unwrap()
                .devices
        )
        .unwrap(),
        hyprland_editor_core::legacy_device::export(&expected_devices).unwrap()
    );
    assert!(output.contains("# startup\r\n"));
    assert!(output.contains("exec = $unresolved\r\n"));
    assert!(output.contains("source = missing.conf\r\n"));
    assert_eq!(legacy_session::inspect(&output).unwrap().draft, expected);
    review.destroy();
    // V1 projects retain literal-only removal intent until an explicit review.
    let mut literal_project = snapshot.clone();
    literal_project.bindings.legacy = Some(hyprland_editor_core::legacy_binding::Draft::literal());
    literal_project.legacy_binding_schema_sha256 =
        Some(hyprland_editor_core::legacy_binding::literal_schema_hash());
    let old_path = root.path().join("literal-bindings.hye");
    let old_bytes = literal_project.to_json(&catalogue).unwrap();
    std::fs::write(&old_path, &old_bytes).unwrap();
    let imported = read_import(old_path.clone(), catalogue.clone(), BASELINE.into()).unwrap();
    assert!(imported.saved_json);
    assert!(!imported.bindings.legacy.as_ref().unwrap().local_variables);
    assert!(imported.bindings.is_empty());
    let old_state = super::initial_state();
    apply_import(imported, &old_state, &status, &version, &selection, &panel);
    let old_window = super::bindings::show(parent, &old_state, &status);
    let upgrade: gtk::Button = named(old_window.upcast_ref(), "legacy-bind-upgrade");
    assert!(upgrade.is_visible());
    upgrade.emit_clicked();
    let review_window = || {
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Window>().ok())
            .find(|w| w.title().as_deref() == Some("Review Variable-Based Shortcuts"))
    };
    wait(|| review_window().is_some());
    let proposed = review_window().unwrap();
    button(proposed.upcast_ref(), "Keep Literal-Only View").emit_clicked();
    assert!(
        !old_state.borrow().bindings[BASELINE]
            .legacy
            .as_ref()
            .unwrap()
            .local_variables
    );
    upgrade.emit_clicked();
    wait(|| review_window().is_some());
    let proposed = review_window().unwrap();
    button(proposed.upcast_ref(), "Use Variable-Aware View").emit_clicked();
    assert!(
        old_state.borrow().bindings[BASELINE]
            .legacy
            .as_ref()
            .unwrap()
            .local_variables
    );
    assert_eq!(
        old_state.borrow().bindings[BASELINE]
            .legacy
            .as_ref()
            .unwrap()
            .entries
            .len(),
        1
    );
    assert!(!upgrade.is_visible());
    let upgraded_path = root.path().join("variable-bindings.hye");
    std::fs::write(
        &upgraded_path,
        captured_workspace(&old_state.borrow())
            .unwrap()
            .to_json(&catalogue)
            .unwrap(),
    )
    .unwrap();
    let imported = read_import(upgraded_path, catalogue.clone(), BASELINE.into()).unwrap();
    assert!(imported.saved_json);
    assert!(imported.bindings.legacy.as_ref().unwrap().local_variables);
    assert_eq!(imported.bindings.legacy.as_ref().unwrap().entries.len(), 1);
    named::<gtk::Button>(old_window.upcast_ref(), "legacy-bind-undo").emit_clicked();
    assert!(upgrade.is_visible());
    assert!(
        !old_state.borrow().bindings[BASELINE]
            .legacy
            .as_ref()
            .unwrap()
            .local_variables
    );
    assert!(old_state.borrow().bindings[BASELINE].is_empty());
    assert!(!old_state.borrow().dirty());
    assert_eq!(std::fs::read(old_path).unwrap(), old_bytes);
    old_window.destroy();
    // A recorded empty target is intentional removal and must not be reimported.
    state
        .borrow_mut()
        .replace_session(Session::default())
        .unwrap();
    state.borrow_mut().replace_monitors(vec![]).unwrap();
    let mut empty_bindings = expected_bindings.clone();
    empty_bindings.legacy = Some(Default::default());
    state.borrow_mut().replace_bindings(empty_bindings).unwrap();
    let empty = root.path().join("empty.hye");
    std::fs::write(
        &empty,
        captured_workspace(&state.borrow())
            .unwrap()
            .to_json(&catalogue)
            .unwrap(),
    )
    .unwrap();
    let reopened = read_import(empty, catalogue.clone(), BASELINE.into()).unwrap();
    assert!(reopened.session.is_empty());
    assert!(reopened.monitors.is_empty());
    assert!(reopened.bindings.is_empty());
    assert!(reopened.saved_json);
    // Older projects had separate session drafts, so retain source entries and
    // append those older drafts for explicit review rather than replacing them.
    let mut older_bindings = snapshot.clone();
    older_bindings.legacy_binding_origin_sha256 = None;
    older_bindings.legacy_binding_schema_sha256 = None;
    older_bindings.bindings =
        hyprland_editor_core::lua::parse("hl.bind('Q', hl.dsp.no_op())", BASELINE, &catalogue)
            .unwrap()
            .bindings;
    assert_eq!(older_bindings.bindings.binds.len(), 1);
    let retained_lua = older_bindings.bindings.binds.clone();
    let path = root.path().join("old-bindings.hye");
    std::fs::write(&path, older_bindings.to_json(&catalogue).unwrap()).unwrap();
    let rebuilt = read_import(path, catalogue.clone(), BASELINE.into()).unwrap();
    assert_eq!(rebuilt.bindings.binds, retained_lua);
    assert_eq!(rebuilt.bindings.legacy.as_ref().unwrap().entries.len(), 4);
    assert!(!rebuilt.bindings.legacy.as_ref().unwrap().local_variables);
    assert!(!rebuilt.saved_json);
    let mut older_monitor = snapshot.clone();
    older_monitor.legacy_monitor_origin_sha256 = None;
    older_monitor.legacy_monitor_schema_sha256 = None;
    older_monitor.monitors = vec![hyprland_editor_core::monitor::Rule::new("legacy-monitor-0")];
    let old_monitor_path = root.path().join("old-monitors.hye");
    std::fs::write(
        &old_monitor_path,
        older_monitor.to_json(&catalogue).unwrap(),
    )
    .unwrap();
    let rebuilt = read_import(old_monitor_path, catalogue.clone(), BASELINE.into()).unwrap();
    assert_eq!(rebuilt.monitors.len(), 6);
    assert_eq!(rebuilt.monitors[5].id, "legacy-monitor-0");
    assert_ne!(rebuilt.monitors[0].id, rebuilt.monitors[5].id);
    assert!(!rebuilt.saved_json);
    let mut previous_codec = snapshot.clone();
    previous_codec.monitors.clear();
    previous_codec.legacy_monitor_schema_sha256 = Some(hyprland_editor_core::lua::source_hash(
        include_str!("../../../data/legacy-monitors-v1.json"),
    ));
    let previous_path = root.path().join("classic-codec.hye");
    let previous_bytes = previous_codec.to_json(&catalogue).unwrap();
    std::fs::write(&previous_path, &previous_bytes).unwrap();
    let rebuilt = read_import(previous_path.clone(), catalogue.clone(), BASELINE.into()).unwrap();
    assert_eq!(rebuilt.monitors.len(), 1);
    assert_eq!(
        rebuilt.monitors[0].legacy_operation,
        Some(hyprland_editor_core::monitor::LegacyOperation::Block)
    );
    assert!(!rebuilt.saved_json);
    assert_eq!(std::fs::read(previous_path).unwrap(), previous_bytes);
    let mut empty_workspace = snapshot.clone();
    empty_workspace.workspace_rules.clear();
    let path = root.path().join("empty-workspaces.hye");
    std::fs::write(&path, empty_workspace.to_json(&catalogue).unwrap()).unwrap();
    let reopened = read_import(path, catalogue.clone(), BASELINE.into()).unwrap();
    assert!(reopened.workspace_rules.is_empty());
    assert!(reopened.saved_json);
    let mut older_workspace = snapshot.clone();
    older_workspace.legacy_workspace_origin_sha256 = None;
    older_workspace.legacy_workspace_schema_sha256 = None;
    older_workspace.workspace_rules = vec![hyprland_editor_core::workspace_rule::Rule::new(
        "legacy-workspace-0",
    )];
    let path = root.path().join("older-workspaces.hye");
    let bytes = older_workspace.to_json(&catalogue).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let reopened = read_import(path.clone(), catalogue.clone(), BASELINE.into()).unwrap();
    assert_eq!(reopened.workspace_rules.len(), 3);
    assert_ne!(
        reopened.workspace_rules[0].id,
        reopened.workspace_rules[2].id
    );
    assert!(!reopened.workspace_rules[2].legacy);
    assert!(!reopened.saved_json);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    let mut empty_animation = snapshot.clone();
    empty_animation.animations.declarations.clear();
    let path = root.path().join("empty-animations.hye");
    std::fs::write(&path, empty_animation.to_json(&catalogue).unwrap()).unwrap();
    let reopened = read_import(path, catalogue.clone(), BASELINE.into()).unwrap();
    assert!(reopened.animations.is_empty());
    assert!(reopened.saved_json);
    let mut old_animation = snapshot.clone();
    old_animation.legacy_animation_origin_sha256 = None;
    old_animation.legacy_animation_schema_sha256 = None;
    old_animation.animations = hyprland_editor_core::lua::parse(
        "hl.curve('separate',{type='bezier',points={{0,0},{1,1}}})",
        BASELINE,
        &catalogue,
    )
    .unwrap()
    .animations;
    old_animation.animations.declarations[0].id = "legacy-animation-0".into();
    let path = root.path().join("old-animations.hye");
    let bytes = old_animation.to_json(&catalogue).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let reopened = read_import(path.clone(), catalogue.clone(), BASELINE.into()).unwrap();
    assert_eq!(reopened.animations.declarations.len(), 4);
    assert_ne!(
        reopened.animations.declarations[0].id,
        reopened.animations.declarations[3].id
    );
    assert!(!reopened.animations.declarations[3].legacy);
    assert!(!reopened.saved_json);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert!(hyprland_editor_core::rule::same_declarations(
        &hyprland_editor_core::legacy_rule::inspect(&output)
            .unwrap()
            .rules,
        &expected_rules
    ));
    let mut empty = snapshot.clone();
    empty.gestures.declarations.clear();
    let path = root.path().join("empty-gestures.hye");
    std::fs::write(&path, empty.to_json(&catalogue).unwrap()).unwrap();
    let reopened = read_import(path, catalogue.clone(), BASELINE.into()).unwrap();
    assert!(reopened.gestures.is_empty());
    assert!(reopened.saved_json);
    let mut old_gestures = snapshot.clone();
    old_gestures.legacy_gesture_origin_sha256 = None;
    old_gestures.legacy_gesture_schema_sha256 = None;
    old_gestures.gestures = hyprland_editor_core::lua::parse(
        "hl.gesture{fingers=3,direction='left',action='workspace'}",
        BASELINE,
        &catalogue,
    )
    .unwrap()
    .gestures;
    old_gestures.gestures.declarations[0].id = "legacy-gesture-0".into();
    let path = root.path().join("older-gestures.hye");
    let bytes = old_gestures.to_json(&catalogue).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let reopened = read_import(path.clone(), catalogue.clone(), BASELINE.into()).unwrap();
    assert_eq!(reopened.gestures.declarations.len(), 4);
    assert_ne!(
        reopened.gestures.declarations[0].id,
        reopened.gestures.declarations[3].id
    );
    assert!(!reopened.gestures.declarations[3].legacy);
    assert!(!reopened.saved_json);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    let mut empty = snapshot.clone();
    empty.devices.clear();
    let path = root.path().join("empty-devices.hye");
    std::fs::write(&path, empty.to_json(&catalogue).unwrap()).unwrap();
    let reopened = read_import(path, catalogue.clone(), BASELINE.into()).unwrap();
    assert!(reopened.devices.is_empty());
    assert!(reopened.saved_json);
    let mut old_devices = snapshot.clone();
    old_devices.legacy_device_origin_sha256 = None;
    old_devices.legacy_device_schema_sha256 = None;
    old_devices.devices = vec![hyprland_editor_core::device::Spec::new(
        "legacy-device-0",
        "old-separate",
    )];
    let path = root.path().join("old-devices.hye");
    let bytes = old_devices.to_json(&catalogue).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let reopened = read_import(path.clone(), catalogue.clone(), BASELINE.into()).unwrap();
    assert_eq!(reopened.devices.len(), 3);
    assert_ne!(reopened.devices[0].id, reopened.devices[2].id);
    assert!(!reopened.devices[2].legacy);
    assert!(!reopened.saved_json);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    let mut empty = snapshot.clone();
    empty.rules.clear();
    let path = root.path().join("empty-rules.hye");
    std::fs::write(&path, empty.to_json(&catalogue).unwrap()).unwrap();
    let reopened = read_import(path, catalogue.clone(), BASELINE.into()).unwrap();
    assert!(reopened.rules.is_empty());
    assert!(reopened.saved_json);
    let mut old_rules = snapshot.clone();
    old_rules.legacy_rule_origin_sha256 = None;
    old_rules.legacy_rule_schema_sha256 = None;
    old_rules.rules = vec![hyprland_editor_core::rule::Rule::new(
        "legacy-rule-0",
        hyprland_editor_core::rule::Kind::Window,
    )];
    let path = root.path().join("older-rules.hye");
    let bytes = old_rules.to_json(&catalogue).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let reopened = read_import(path.clone(), catalogue.clone(), BASELINE.into()).unwrap();
    assert_eq!(reopened.rules.len(), 4);
    assert_ne!(reopened.rules[0].id, reopened.rules[3].id);
    assert!(reopened.rules[3].legacy.is_none());
    assert!(!reopened.saved_json);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    let mut old = snapshot;
    old.legacy_session_origin_sha256 = None;
    old.legacy_session_schema_sha256 = None;
    old.session = Session {
        entries: vec![Entry::Command {
            command: "previous separate draft".into(),
            trigger: Trigger::Start,
        }],
    };
    old.session_schema_sha256 = Some(hyprland_editor_core::lua::source_hash(include_str!(
        "../../../data/session-v1.json"
    )));
    let old_path = root.path().join("older.hye");
    let old_bytes = old.to_json(&catalogue).unwrap();
    std::fs::write(&old_path, &old_bytes).unwrap();
    let reopened = read_import(old_path.clone(), catalogue, BASELINE.into()).unwrap();
    assert_eq!(reopened.session.entries.len(), 4);
    assert!(!reopened.saved_json);
    assert!(
        matches!(&reopened.session.entries[3],Entry::Command{command,..}if command=="previous separate draft")
    );
    assert_eq!(std::fs::read(old_path).unwrap(), old_bytes);
    assert!(!original.exists());
    assert!(!marker.exists());
}

#[cfg(test)]
pub(super) fn test_legacy_variable_editing(parent: &adw::ApplicationWindow) {
    super::legacy_variables::test_template_boundaries();
    fn widgets(w: &gtk::Widget) -> Vec<gtk::Widget> {
        let mut all = vec![w.clone()];
        let mut c = w.first_child();
        while let Some(w) = c {
            all.extend(widgets(&w));
            c = w.next_sibling();
        }
        all
    }
    fn named<
        T: gtk::glib::object::IsA<gtk::Widget>
            + gtk::glib::object::IsA<gtk::glib::Object>
            + gtk::prelude::StaticType
            + Clone,
    >(
        w: &gtk::Widget,
        name: &str,
    ) -> T {
        widgets(w)
            .into_iter()
            .find(|w| w.widget_name() == name)
            .unwrap_or_else(|| panic!("Missing variable widget {name}"))
            .downcast()
            .ok()
            .unwrap()
    }
    fn button(w: &gtk::Widget, name: &str) -> gtk::Button {
        widgets(w)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.label().as_deref() == Some(name))
            .unwrap_or_else(|| panic!("Missing variable button {name}"))
    }
    fn wait(test: impl Fn() -> bool) {
        let start = std::time::Instant::now();
        while !test() {
            let c = gtk::glib::MainContext::default();
            while c.pending() {
                c.iteration(false);
            }
            assert!(start.elapsed() < Duration::from_secs(12));
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn proposal() -> Option<gtk::Window> {
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Window>().ok())
            .find(|w| w.title().as_deref() == Some("Review Variable Changes") && w.is_visible())
    }
    let root = super::test_support::TempDir::new("native-variables-ui");
    let original = root.path().join("original.conf");
    let marker = root.path().join("never-execute");
    let source=format!("# keep café\r\n$mainMod = SUPER # modifier\r\n$terminal = old application # command\r\n$accent = rgba(112233ff) # color\r\nbind = $mainMod,Q,exec,$terminal # first\r\nbind = $mainMod,W,exec,$terminal # second\r\ngeneral:border_size = 2\r\nenv = THEME,Nord\r\nexec-once = touch {}\r\nmonitor = DP-1,preferred,auto,1\r\ndevice {{\r\n name = fixture-keyboard\r\n kb_layout = us\r\n}}\r\nworkspace = 1,border:true\r\nwindowrule {{\r\n name = fixture-window\r\n match:class = ^foot$\r\n opacity = 0.9 override\r\n}}\r\nbezier = ease,0,0,1,1\r\nanimation = windows,1,8,ease\r\ngesture = 3,left,workspace\r\ngeneral:col.active_border = $accent # unresolved color reference\r\nsource = missing.conf\r\n",marker.display());
    std::fs::write(&original, &source).unwrap();
    let catalogue = hyprland_editor_core::catalogue();
    let imported = read_import(original.clone(), catalogue.clone(), BASELINE.into()).unwrap();
    std::fs::remove_file(&original).unwrap();
    let state = super::initial_state();
    {
        let mut s = state.borrow_mut();
        s.draft = imported.draft;
        s.source_origins
            .insert(BASELINE.into(), imported.origin.unwrap());
        s.legacy_sources.insert(
            BASELINE.into(),
            std::sync::Arc::new(imported.legacy.unwrap()),
        );
        s.monitors.insert(BASELINE.into(), imported.monitors);
        s.devices.insert(BASELINE.into(), imported.devices);
        s.bindings.insert(BASELINE.into(), imported.bindings);
        s.workspace_rules
            .insert(BASELINE.into(), imported.workspace_rules);
        s.rules.insert(BASELINE.into(), imported.rules);
        s.animations.insert(BASELINE.into(), imported.animations);
        s.gestures.insert(BASELINE.into(), imported.gestures);
        s.session.insert(BASELINE.into(), imported.session);
        s.devices.get_mut(BASELINE).unwrap()[0].kind = hyprland_editor_core::device::Kind::Keyboard;
        let hyprland_editor_core::session::Entry::Environment { dbus, .. } =
            &mut s.session.get_mut(BASELINE).unwrap().entries[0]
        else {
            panic!()
        };
        *dbus = Some(false);
        let hyprland_editor_core::legacy_binding::Entry::Bind { argument, .. } = &mut s
            .bindings
            .get_mut(BASELINE)
            .unwrap()
            .legacy
            .as_mut()
            .unwrap()
            .entries[0]
        else {
            panic!()
        };
        *argument = "explicit chosen application".into();
    }
    let saved = super::project_save::Snapshot::capture(&state.borrow()).unwrap();
    assert!(saved.mark_saved(&state));
    assert!(!state.borrow().dirty());
    let status = gtk::Label::new(None);
    let editor = super::legacy_variables::show(parent, &state, &status).unwrap();
    let settle = || {
        for _ in 0..5 {
            let c = gtk::glib::MainContext::default();
            while c.pending() {
                c.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let pick = |i: usize| {
        named::<adw::ActionRow>(editor.upcast_ref(), &format!("variable-row-{i}"))
            .emit_by_name::<()>("activated", &[]);
        settle();
    };
    let picked = |i: usize| {
        named::<adw::ActionRow>(editor.upcast_ref(), &format!("variable-row-{i}"))
            .has_css_class("selected-rule")
    };
    let count = || {
        widgets(editor.upcast_ref())
            .into_iter()
            .filter(|w| w.widget_name().starts_with("variable-row-"))
            .count()
    };
    let row_tip = |i: usize, tip: &str| {
        widgets(
            named::<gtk::Widget>(editor.upcast_ref(), &format!("variable-row-{i}")).upcast_ref(),
        )
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.tooltip_text().as_deref() == Some(tip))
        .unwrap_or_else(|| panic!("{tip}"))
        .emit_clicked();
        settle();
    };
    assert!(picked(0));
    assert_eq!(
        named::<gtk::DropDown>(editor.upcast_ref(), "variable-value-helper").selected(),
        3
    );
    for (label, active) in [("SUPER", false), ("CTRL", true), ("SHIFT", true)] {
        let toggle = widgets(editor.upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
            .find(|b| b.label().as_deref() == Some(label))
            .unwrap();
        toggle.set_active(active);
    }
    pick(1);
    named::<gtk::Entry>(editor.upcast_ref(), "variable-name").set_text("");
    pick(2);
    assert!(picked(1));
    assert_eq!(
        named::<gtk::Entry>(editor.upcast_ref(), "variable-name").text(),
        ""
    );
    named::<gtk::Entry>(editor.upcast_ref(), "variable-name").set_text("terminal");
    named::<gtk::TextView>(editor.upcast_ref(), "variable-template")
        .buffer()
        .set_text("updated application");
    pick(2);
    assert_eq!(
        named::<gtk::DropDown>(editor.upcast_ref(), "variable-value-helper").selected(),
        1
    );
    named::<gtk::ColorDialogButton>(editor.upcast_ref(), "variable-color")
        .set_rgba(&gtk::gdk::RGBA::new(0.1, 0.2, 0.3, 1.));
    row_tip(2, "Duplicate");
    assert_eq!(count(), 4);
    row_tip(3, "Remove");
    assert_eq!(count(), 3);
    named::<adw::ActionRow>(editor.upcast_ref(), "variable-add")
        .emit_by_name::<()>("activated", &[]);
    settle();
    assert!(picked(3));
    named::<gtk::Entry>(editor.upcast_ref(), "variable-name").set_text("custom_toggle");
    named::<gtk::DropDown>(editor.upcast_ref(), "variable-value-helper").set_selected(4);
    named::<gtk::Switch>(editor.upcast_ref(), "variable-switch").set_active(true);
    row_tip(3, "Move up");
    assert!(picked(2));
    row_tip(2, "Move down");
    assert!(picked(3));
    let initial_generation = state.borrow().generation;
    button(editor.upcast_ref(), "Review Variable Changes").emit_clicked();
    wait(|| proposal().is_some());
    let review = proposal().unwrap();
    button(review.upcast_ref(), "Keep Editing").emit_clicked();
    assert_eq!(state.borrow().generation, initial_generation);
    assert_eq!(state.borrow().legacy_sources[BASELINE].content, source);
    button(editor.upcast_ref(), "Review Variable Changes").emit_clicked();
    wait(|| proposal().is_some());
    let review = proposal().unwrap();
    {
        let mut s = state.borrow_mut();
        s.draft.values.insert(
            "general:border_size".into(),
            hyprland_editor_core::Value::Int(5),
        );
        s.generation += 1;
    }
    button(review.upcast_ref(), "Keep Private Changes").emit_clicked();
    assert!(
        named::<gtk::Label>(review.upcast_ref(), "variable-review-feedback")
            .text()
            .contains("changed")
    );
    assert_eq!(state.borrow().legacy_sources[BASELINE].content, source);
    review.destroy();
    let before = captured_workspace(&state.borrow())
        .unwrap()
        .to_json(&catalogue)
        .unwrap();
    let late_save = super::project_save::Snapshot::capture(&state.borrow()).unwrap();
    button(editor.upcast_ref(), "Review Variable Changes").emit_clicked();
    wait(|| proposal().is_some());
    let review = proposal().unwrap();
    button(review.upcast_ref(), "Keep Private Changes").emit_clicked();
    assert!(
        !editor.is_visible(),
        "{}",
        named::<gtk::Label>(review.upcast_ref(), "variable-review-feedback").text()
    );
    assert!(!late_save.mark_saved(&state));
    assert!(state.borrow().dirty());
    let kept = state.borrow().legacy_sources[BASELINE].clone();
    assert_eq!(kept.original.as_ref().unwrap().content, source);
    assert!(kept
        .content
        .contains("$terminal = updated application # command"));
    assert!(kept.content.contains("$custom_toggle = true\r\nbind ="));
    assert!(kept
        .content
        .contains("general:col.active_border = $accent # unresolved color reference"));
    assert!(kept.content.contains("general:border_size = 5"));
    assert!(!marker.exists());
    assert!(!original.exists());
    let s = state.borrow();
    assert_eq!(
        s.devices[BASELINE][0].kind,
        hyprland_editor_core::device::Kind::Keyboard
    );
    let hyprland_editor_core::session::Entry::Environment { dbus, .. } =
        &s.session[BASELINE].entries[0]
    else {
        panic!()
    };
    assert_eq!(*dbus, Some(false));
    let binding = s.bindings[BASELINE].legacy.as_ref().unwrap();
    let hyprland_editor_core::legacy_binding::Entry::Bind {
        chord, argument, ..
    } = &binding.entries[0]
    else {
        panic!()
    };
    assert_eq!(chord.modifiers.len(), 2);
    assert!(chord.modifiers.contains(&"CTRL".into()));
    assert!(chord.modifiers.contains(&"SHIFT".into()));
    assert_eq!(argument, "explicit chosen application");
    let hyprland_editor_core::legacy_binding::Entry::Bind { argument, .. } = &binding.entries[1]
    else {
        panic!()
    };
    assert_eq!(argument, "updated application");
    drop(s);
    state.borrow_mut().undo_last();
    assert_eq!(
        captured_workspace(&state.borrow())
            .unwrap()
            .to_json(&catalogue)
            .unwrap(),
        before
    );
    super::legacy_variables::keep(&mut state.borrow_mut(), kept.clone()).unwrap();
    let snapshot = captured_workspace(&state.borrow()).unwrap();
    assert_eq!(snapshot.root().unwrap().content, source);
    assert_eq!(snapshot.legacy_content(), Some(kept.content.as_str()));
    assert!(snapshot.legacy_revision.is_some());
    let path = root.path().join("variables.hye");
    std::fs::write(&path, snapshot.to_json(&catalogue).unwrap()).unwrap();
    let imported = read_import(path, catalogue.clone(), BASELINE.into()).unwrap();
    let reopened = imported.legacy.unwrap();
    assert_eq!(reopened.content, kept.content);
    assert_eq!(reopened.original.unwrap().content, source);
    assert_eq!(imported.devices, snapshot.devices);
    assert_eq!(imported.session, snapshot.session);
    assert_eq!(imported.bindings, snapshot.bindings);
    assert!(imported.saved_json);
    assert_eq!(kept.edited_copy(&snapshot).unwrap(), kept.content);
    let saved = super::project_save::Snapshot::capture(&state.borrow()).unwrap();
    assert!(saved.mark_saved(&state));
    assert!(!state.borrow().dirty());
    let editor = super::legacy_variables::show(parent, &state, &status).unwrap();
    named::<adw::ActionRow>(editor.upcast_ref(), "variable-row-2")
        .emit_by_name::<()>("activated", &[]);
    for _ in 0..5 {
        let c = gtk::glib::MainContext::default();
        while c.pending() {
            c.iteration(false);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    if let Some(path) = std::env::var_os("HYPRLAND_EDITOR_TEST_CAPTURE") {
        let (min, _, _, _) = editor
            .content()
            .unwrap()
            .measure(gtk::Orientation::Horizontal, -1);
        assert!(min <= 340, "Variable editor requires {min}px");
        editor.set_default_size(360, 760);
        for _ in 0..10 {
            let c = gtk::glib::MainContext::default();
            while c.pending() {
                c.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(editor.width() <= 360);
        let p = gtk::WidgetPaintable::new(Some(&editor));
        let snap = gtk::Snapshot::new();
        p.snapshot(&snap, editor.width() as f64, editor.height() as f64);
        editor
            .renderer()
            .unwrap()
            .render_texture(snap.to_node().unwrap(), None)
            .save_to_png(format!("{}.legacy-variables.png", path.to_string_lossy()))
            .unwrap();
    }
    editor.destroy();
    let includes = super::legacy_includes::open(parent, &state, &status).unwrap();
    let path: gtk::Entry = named(includes.upcast_ref(), "include-path");
    assert_eq!(path.text(), "missing.conf");
    path.set_text("themes/*.conf");
    button(includes.upcast_ref(), "Duplicate").emit_clicked();
    path.set_text("$theme/overrides.conf");
    button(includes.upcast_ref(), "Move Up").emit_clicked();
    let review = || {
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Window>().ok())
            .find(|w| w.title().as_deref() == Some("Review Include Changes") && w.is_visible())
    };
    button(includes.upcast_ref(), "Review Include Changes").emit_clicked();
    wait(|| review().is_some());
    assert!(!state.borrow().dirty());
    button(review().unwrap().upcast_ref(), "Keep Private Changes").emit_clicked();
    assert!(!includes.is_visible());
    let included = captured_workspace(&state.borrow()).unwrap();
    assert_eq!(included.root().unwrap().content, source);
    assert!(included
        .legacy_content()
        .unwrap()
        .ends_with("source = $theme/overrides.conf\r\nsource = themes/*.conf\r\n"));
    assert!(state.borrow().dirty());
    let saved_include = root.path().join("includes.hye");
    std::fs::write(&saved_include, included.to_json(&catalogue).unwrap()).unwrap();
    let reopened = read_import(saved_include, catalogue.clone(), BASELINE.into()).unwrap();
    assert_eq!(
        reopened.legacy.unwrap().content,
        included.legacy_content().unwrap()
    );
    state.borrow_mut().undo_last();
    assert!(!state.borrow().dirty());
    assert_eq!(
        state.borrow().legacy_sources[BASELINE].content,
        kept.content
    );
    let linked = root.path().join("missing.conf");
    let nested = root.path().join("palette.conf");
    let linked_content = "source = palette.conf\n";
    let nested_content = "general:border_size = 6\nsource = original.conf\n";
    std::fs::write(&linked, linked_content).unwrap();
    std::fs::write(&nested, nested_content).unwrap();
    let picked = super::capture_worker::read_selected(&linked).unwrap();
    super::legacy_capture::accept(&mut state.borrow_mut(), &linked, picked).unwrap();
    let picked = super::capture_worker::read_selected(&nested).unwrap();
    super::legacy_capture::accept(&mut state.borrow_mut(), &nested, picked).unwrap();
    assert!(state.borrow().dirty());
    let include_editor = super::legacy_includes::open(parent, &state, &status).unwrap();
    let files = super::legacy_capture::open(&include_editor, &state, &status).unwrap();
    let picker: gtk::DropDown = named(files.upcast_ref(), "include-capture-picker");
    let view: gtk::TextView = named(files.upcast_ref(), "include-capture-preview");
    assert_eq!(picker.model().unwrap().n_items(), 3);
    picker.set_selected(1);
    let buffer = view.buffer();
    assert_eq!(
        buffer.text(&buffer.start_iter(), &buffer.end_iter(), true),
        nested_content
    );
    button(files.upcast_ref(), "Edit Linked File…").emit_clicked();
    let find_window = |title: &str| {
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Window>().ok())
            .find(|w| w.title().as_deref() == Some(title) && w.is_visible())
    };
    wait(|| find_window("Edit Linked File").is_some());
    let child = find_window("Edit Linked File").unwrap();
    let search: gtk::SearchEntry = named(child.upcast_ref(), "linked-setting-search");
    search.set_text("general:border_size");
    search.emit_by_name::<()>("search-changed", &[]);
    let spin = widgets(child.upcast_ref())
        .into_iter()
        .find_map(|w| w.downcast::<gtk::SpinButton>().ok())
        .unwrap();
    spin.set_value(9.0);
    button(child.upcast_ref(), "Review File Changes").emit_clicked();
    wait(|| find_window("Review Linked File Changes").is_some());
    button(
        find_window("Review Linked File Changes")
            .unwrap()
            .upcast_ref(),
        "Keep Linked File Changes",
    )
    .emit_clicked();
    let kept_edit = "general:border_size = 9\nsource = original.conf\n";
    assert_eq!(
        buffer.text(&buffer.start_iter(), &buffer.end_iter(), true),
        kept_edit
    );
    let edited = captured_workspace(&state.borrow()).unwrap();
    assert_eq!(edited.legacy_include_files[1].content, nested_content);
    assert_eq!(
        edited.legacy_include_revisions[0].revision.content,
        kept_edit
    );
    assert_eq!(
        edited.draft.values["general:border_size"],
        hyprland_editor_core::Value::Int(5)
    );
    let edited_path = root.path().join("edited-linked-file.hye");
    std::fs::write(&edited_path, edited.to_json(&catalogue).unwrap()).unwrap();
    state.borrow_mut().undo_last();
    assert!(state
        .borrow()
        .legacy_include_files
        .as_ref()
        .unwrap()
        .revisions
        .is_empty());
    // Reopen the stale snapshot browser before testing removal and Undo.
    files.destroy();
    let files = super::legacy_capture::open(&include_editor, &state, &status).unwrap();
    let picker: gtk::DropDown = named(files.upcast_ref(), "include-capture-picker");
    picker.set_selected(1);
    let snapshot = captured_workspace(&state.borrow()).unwrap();
    assert_eq!(snapshot.legacy_include_files.len(), 2);
    assert_eq!(
        snapshot.draft.values["general:border_size"],
        hyprland_editor_core::Value::Int(5)
    );
    button(files.upcast_ref(), "Remove Snapshot").emit_clicked();
    assert_eq!(
        state
            .borrow()
            .legacy_include_files
            .as_ref()
            .unwrap()
            .files
            .len(),
        1
    );
    state.borrow_mut().undo_last();
    assert_eq!(
        state
            .borrow()
            .legacy_include_files
            .as_ref()
            .unwrap()
            .files
            .len(),
        2
    );
    files.destroy();
    include_editor.destroy();
    std::fs::remove_file(&linked).unwrap();
    std::fs::remove_file(&nested).unwrap();
    let path = root.path().join("captured-includes.hye");
    std::fs::write(&path, snapshot.to_json(&catalogue).unwrap()).unwrap();
    let reopened = read_import(path, catalogue.clone(), BASELINE.into()).unwrap();
    let preserved = reopened.legacy_include_files.unwrap();
    assert_eq!(preserved.files[0].content, linked_content);
    assert_eq!(preserved.files[1].content, nested_content);
    let reopened_edit = read_import(edited_path, catalogue.clone(), BASELINE.into()).unwrap();
    let reopened_edit = reopened_edit.legacy_include_files.unwrap();
    assert_eq!(reopened_edit.files[1].content, nested_content);
    assert_eq!(reopened_edit.revisions[0].revision.content, kept_edit);

    let report = hyprland_editor_core::legacy_includes::captures::inspect(
        &reopened.origin.unwrap().selected_path,
        &reopened.legacy.unwrap().content,
        &preserved.files,
        &preserved.revisions,
    )
    .unwrap();
    assert_eq!(report.reached.len(), 2);
    assert_eq!(
        report.rows[2].outcome,
        hyprland_editor_core::legacy_includes::captures::Outcome::RootCycle
    );

    // Review a just-reopened linked revision with all original paths gone.
    state.borrow_mut().legacy_include_files = Some(reopened_edit);
    let include_editor = super::legacy_includes::open(parent, &state, &status).unwrap();
    let files = super::legacy_capture::open(&include_editor, &state, &status).unwrap();
    let export = button(files.upcast_ref(), "Review Entire Configuration Folder…");
    let feedback: gtk::Label = named(files.upcast_ref(), "include-capture-feedback");
    let trace_button = button(files.upcast_ref(), "Trace Source Settings…");
    trace_button.emit_clicked();
    let trace = find_window("Source Setting Trace").unwrap();
    let query: gtk::SearchEntry = named(trace.upcast_ref(), "source-trace-search");
    query.set_text("general:border_size");
    query.emit_by_name::<()>("search-changed", &[]);
    let result: gtk::Label = named(trace.upcast_ref(), "source-trace-result");
    let history: gtk::TextView = named(trace.upcast_ref(), "source-trace-history");
    wait(|| result.text().contains("Trace is incomplete"));
    let trace_text = || {
        let buffer = history.buffer();
        buffer.text(&buffer.start_iter(), &buffer.end_iter(), true)
    };
    assert!(trace_text().contains("Include cycle"));
    assert!(trace_text().contains("palette.conf:2"));
    trace.destroy();
    export.emit_clicked();
    wait(|| feedback.text().contains("Remove the cycle"));
    assert!(feedback.text().contains("palette.conf:2"));
    assert!(find_window("Review Native Configuration Folder").is_none());
    let state_before = state.borrow().generation;
    super::legacy_capture::keep_revision(
        &mut state.borrow_mut(),
        std::os::unix::ffi::OsStrExt::as_bytes(nested.as_os_str()),
        "general:border_size = 9\n# retained nested edit\n".into(),
    )
    .unwrap();
    assert!(state.borrow().generation > state_before);
    {
        let mut s = state.borrow_mut();
        s.draft.values.insert(
            "general:border_size".into(),
            hyprland_editor_core::Value::Int(7),
        );
        s.generation += 1;
    }
    export.emit_clicked();
    let review = || find_window("Review Native Configuration Folder");
    wait(|| review().is_some());
    let review = review().unwrap();
    let picker: gtk::DropDown = named(review.upcast_ref(), "native-folder-copy-files");
    let view: gtk::TextView = named(review.upcast_ref(), "native-folder-copy-source");
    assert_eq!(picker.model().unwrap().n_items(), 3);
    let output = || {
        let buffer = view.buffer();
        buffer.text(&buffer.start_iter(), &buffer.end_iter(), true)
    };
    assert!(output().contains("general:border_size = 7"));
    assert!(output().ends_with("source = 01-missing.conf\r\n"));
    picker.set_selected(1);
    assert_eq!(output(), "source = 02-palette.conf\n");
    picker.set_selected(2);
    assert_eq!(
        output(),
        "general:border_size = 9\n# retained nested edit\n"
    );
    let panel = review.child().unwrap();
    let (min, _, _, _) = panel.measure(gtk::Orientation::Horizontal, -1);
    assert!(min <= 360, "Native folder review requires {min}px");
    button(review.upcast_ref(), "Save New Folder…").emit_clicked();
    let destination = find_window("Save Combined Copy").unwrap();
    destination.destroy();
    state.borrow_mut().generation += 1;
    button(review.upcast_ref(), "Save New Folder…").emit_clicked();
    let export_status: gtk::Label = named(review.upcast_ref(), "native-folder-copy-status");
    assert!(export_status.text().contains("draft changed"));
    review.destroy();

    // Route the last source assignment to the specific linked setting.
    trace_button.emit_clicked();
    let trace = find_window("Source Setting Trace").unwrap();
    let query: gtk::SearchEntry = named(trace.upcast_ref(), "source-trace-search");
    query.set_text("general:border_size");
    query.emit_by_name::<()>("search-changed", &[]);
    let result: gtk::Label = named(trace.upcast_ref(), "source-trace-result");
    wait(|| result.text().contains("Last captured literal"));
    let trace_history: gtk::TextView = named(trace.upcast_ref(), "source-trace-history");
    let trace_text = || {
        let buffer = trace_history.buffer();
        buffer.text(&buffer.start_iter(), &buffer.end_iter(), true)
    };
    assert!(trace_text().starts_with("9\n"));
    assert!(trace_text().contains("palette.conf:1"));
    assert!(trace_text().contains("\n7\n"));
    let edit = button(trace.upcast_ref(), "Edit in Linked File…");
    assert!(edit.is_sensitive());
    edit.emit_clicked();
    wait(|| find_window("Edit Linked File").is_some());
    let child = find_window("Edit Linked File").unwrap();
    let search: gtk::SearchEntry = named(child.upcast_ref(), "linked-setting-search");
    assert_eq!(search.text(), "general:border_size");
    let spin = widgets(child.upcast_ref())
        .into_iter()
        .find_map(|widget| widget.downcast::<gtk::SpinButton>().ok())
        .unwrap();
    assert_eq!(spin.value_as_int(), 9);
    spin.set_value(11.0);
    button(child.upcast_ref(), "Review File Changes").emit_clicked();
    wait(|| find_window("Review Linked File Changes").is_some());
    button(
        find_window("Review Linked File Changes")
            .unwrap()
            .upcast_ref(),
        "Keep Linked File Changes",
    )
    .emit_clicked();
    wait(|| trace_text().starts_with("11\n"));
    assert_eq!(
        state.borrow().draft.values["general:border_size"],
        hyprland_editor_core::Value::Int(7)
    );
    trace.destroy();
    files.destroy();
    include_editor.destroy();

    // A source-defined include is selectable before its file exists in the
    // draft. Accept only the exact path and continue from the captured bytes.
    let (current, draft) = {
        let s = state.borrow();
        (s.legacy_sources[BASELINE].clone(), draft_workspace(&s))
    };
    let materialized = current.edited_copy(&draft).unwrap();
    let mut ordered = super::legacy_source::Document::new(
        format!(
            "{materialized}\r\n$ordered_file = expanded.conf\r\n$ordered_px = 12\r\nsource = $ordered_file\r\n"
        ),
        &catalogue,
    )
    .unwrap();
    ordered.original = Some(current.original.clone().unwrap_or(current));
    super::legacy_variables::keep(&mut state.borrow_mut(), std::sync::Arc::new(ordered)).unwrap();
    let include_editor = super::legacy_includes::open(parent, &state, &status).unwrap();
    let files = super::legacy_capture::open(&include_editor, &state, &status).unwrap();
    let picker: gtk::DropDown = named(files.upcast_ref(), "include-capture-picker");
    assert_eq!(picker.model().unwrap().n_items(), 3);
    picker.set_selected(2);
    let expected: gtk::Label = named(files.upcast_ref(), "include-capture-path");
    let chosen = root.path().join("expanded.conf");
    assert_eq!(expected.text().as_str(), chosen.to_str().unwrap());
    assert!(!chosen.exists());
    assert!(button(files.upcast_ref(), "Choose Linked File…").is_sensitive());
    std::fs::write(&chosen, "general:border_size = {{ ordered_px + 2 }}\n").unwrap();
    let captured = super::capture_worker::read_selected(&chosen).unwrap();
    super::legacy_capture::accept(&mut state.borrow_mut(), &chosen, captured).unwrap();
    std::fs::remove_file(&chosen).unwrap();
    button(files.upcast_ref(), "Trace Source Settings…").emit_clicked();
    let trace = find_window("Source Setting Trace").unwrap();
    let query: gtk::SearchEntry = named(trace.upcast_ref(), "source-trace-search");
    query.set_text("general:border_size");
    query.emit_by_name::<()>("search-changed", &[]);
    let result: gtk::Label = named(trace.upcast_ref(), "source-trace-result");
    wait(|| result.text().contains("Last value resolved from source"));
    let view: gtk::TextView = named(trace.upcast_ref(), "source-trace-history");
    let buffer = view.buffer();
    let summary = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
    assert!(summary.starts_with("{{ ordered_px + 2 }} → 14\n"));
    assert!(summary.contains("expanded.conf:1"));
    assert!(summary.contains("$ordered_px · "));
    assert!(summary.contains("original.conf:"));
    trace.destroy();
    button(files.upcast_ref(), "Review Entire Configuration Folder…").emit_clicked();
    wait(|| find_window("Review Native Configuration Folder").is_some());
    let review = find_window("Review Native Configuration Folder").unwrap();
    let output: gtk::TextView = named(review.upcast_ref(), "native-folder-copy-source");
    let text = output.buffer().text(
        &output.buffer().start_iter(),
        &output.buffer().end_iter(),
        true,
    );
    assert!(text.contains("$ordered_file = expanded.conf"));
    assert!(text.ends_with("source = 03-expanded.conf\r\n"));
    review.destroy();
    files.destroy();
    include_editor.destroy();

    assert!(!marker.exists());
    assert!(!original.exists());
}

/// Read `path` and make it the draft (the edited source), then say `done`.
#[allow(clippy::too_many_arguments)]
pub(super) fn import_path(
    path: PathBuf,
    win: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
    version: &gtk::DropDown,
    selection: &gtk::SingleSelection,
    panel: &gtk::Box,
    done: &'static str,
) {
    let (catalogue, selected) = {
        let s = state.borrow();
        (s.catalogue.clone(), s.draft.version.clone())
    };
    let win = win.downgrade();
    let (state, status, selection, panel, version) = (
        state.clone(),
        status.clone(),
        selection.clone(),
        panel.clone(),
        version.downgrade(),
    );
    status.set_text("Reading the config…");
    background(
        move || read_import_for_review(path, catalogue, selected, true),
        move |result| {
            let (Some(win), Some(version)) = (win.upgrade(), version.upgrade()) else {
                return;
            };
            match result {
                Ok(imported) => {
                    apply_import(imported, &state, &status, &version, &selection, &panel);
                    status.set_text(done);
                }
                Err(e) => notice(&win, "Cannot read the config", &e),
            }
        },
    );
}

/// A yes/no dialog; `yes` runs on the `action` response.
fn confirm(
    win: &adw::ApplicationWindow,
    title: &str,
    body: &str,
    action: &str,
    destructive: bool,
    yes: impl Fn() + 'static,
) {
    let dialog = adw::MessageDialog::new(Some(win), Some(title), Some(body));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("yes", action);
    dialog.set_response_appearance(
        "yes",
        if destructive {
            adw::ResponseAppearance::Destructive
        } else {
            adw::ResponseAppearance::Suggested
        },
    );
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.connect_response(Some("yes"), move |_, _| yes());
    dialog.present();
}

/// Design from scratch: Start From Scratch, Make It My Config, Restore Old
/// Configs and Delete Backup (buttons bridged to window actions).
#[allow(clippy::too_many_arguments)]
pub(super) fn connect_scratch(
    [start, mine, restore, delete]: [&gtk::Button; 4],
    window: &adw::ApplicationWindow,
    state: &Shared,
    status: &gtk::Label,
    version: &gtk::DropDown,
    selection: &gtk::SingleSelection,
    panel: &gtk::Box,
) {
    use super::scratch;
    let ctx = Rc::new((
        window.downgrade(),
        state.clone(),
        status.clone(),
        version.downgrade(),
        selection.clone(),
        panel.clone(),
    ));
    let stamp = || {
        gtk::glib::DateTime::now_local()
            .and_then(|now| now.format("%Y-%m-%d-%H%M"))
            .map_or_else(|_| "backup".into(), |s| s.to_string())
    };
    // Re-read `path` into the draft once the window is still there.
    let reload = {
        let ctx = ctx.clone();
        move |path: PathBuf, done: &'static str| {
            let (win, state, status, version, selection, panel) = &*ctx;
            if let (Some(win), Some(version)) = (win.upgrade(), version.upgrade()) {
                import_path(path, &win, state, status, &version, selection, panel, done);
            }
        }
    };
    {
        let (ctx, reload) = (ctx.clone(), reload.clone());
        start.connect_clicked(move |_| {
            let Some(win) = ctx.0.upgrade() else { return };
            let Some(config) = scratch::config_dir() else { return };
            let path = scratch::staging(&config);
            let reload = reload.clone();
            let body = format!(
                "Your draft becomes Hyprland's own default config, kept in {} (Hyprland does not read it). Design from there; Apply writes into that file. Your current config keeps running until Make It My Config.{}",
                path.display(),
                if path.exists() { "\n\nThe scratch design you started before is opened again." } else { "" }
            );
            let w = win.downgrade();
            confirm(&win, "Start from scratch?", &body, "Start From Scratch", false, move || {
                match scratch::create_staging(&config) {
                    Ok(path) => reload(path, "Designing from scratch: Hyprland's default config is your starting point."),
                    Err(e) => {
                        if let Some(w) = w.upgrade() {
                            notice(&w, "Cannot start from scratch", &e);
                        }
                    }
                }
            });
        });
    }
    {
        let (ctx, reload) = (ctx.clone(), reload.clone());
        mine.connect_clicked(move |_| {
            let Some(win) = ctx.0.upgrade() else { return };
            let (Some(config), Some(root)) = (scratch::config_dir(), scratch::backups_root()) else {
                return;
            };
            let staging = scratch::staging(&config);
            let changed = {
                let s = ctx.1.borrow();
                let editing = s
                    .source_origins
                    .get(&s.draft.version)
                    .map(SourceIdentity::display_path);
                if !editing.as_deref().is_some_and(scratch::is_staging) {
                    notice(&win, "Not designing from scratch", "Start From Scratch first.");
                    return;
                }
                super::changes::rows(&s).len()
            };
            // A config made from scratch starts nothing: add the desktop
            // parts' start lines to the draft first.
            let added: Vec<&str> = super::desktop::startup_commands()
                .into_iter()
                .filter(|(_, command)| super::desktop::add_start_command(command).is_ok())
                .map(|(part, _)| part)
                .collect();
            if !added.is_empty() {
                notice(
                    &win,
                    "Startup lines added",
                    &format!(
                        "Your draft now starts your {} with Hyprland. Apply, then Make It My Config.",
                        added.join(", ")
                    ),
                );
                return;
            }
            if changed > 0 {
                notice(&win, "Apply your changes first", "Apply writes the draft into the scratch file; Make It My Config then turns that file into your config.");
                return;
            }
            let list = scratch::candidates(&config);
            let shown: Vec<String> = list.iter().take(12).map(|p| format!("• ~/.config/{}", p.display())).collect();
            let body = format!(
                "{} becomes your Hyprland config and Hyprland reloads. Apply Whole Desktop (Desktop → Theme) first if you designed a bar, launcher or other parts; their start lines are in the draft.\n\nThese move into a backup folder in {} (nothing is deleted; Restore puts them back):\n{}{}\n\nhyprlock.conf, hypridle.conf and this app's Quickshell configs stay. Programs started by your old config keep running until you log in again.",
                staging.display(),
                root.display(),
                if shown.is_empty() { "• nothing".to_string() } else { shown.join("\n") },
                if list.len() > 12 { format!("\n• and {} more", list.len() - 12) } else { String::new() }
            );
            let reload = reload.clone();
            let w = win.downgrade();
            confirm(&win, "Make this your config?", &body, "Make It My Config", true, move || {
                match scratch::make_mine(&config, &staging, &root, &stamp()) {
                    Ok(_) => {
                        std::thread::spawn(|| {
                            let _ = hyprland_editor_discovery::live_reload();
                        });
                        let ext = staging.extension().and_then(|e| e.to_str()).unwrap_or("conf");
                        reload(
                            config.join("hypr").join(format!("hyprland.{ext}")),
                            "This is your config now; the old files are in the backup (Restore or Delete Backup on the home page).",
                        );
                    }
                    Err(e) => {
                        if let Some(w) = w.upgrade() {
                            notice(&w, "Nothing was changed", &e);
                        }
                    }
                }
            });
        });
    }
    {
        let (ctx, reload) = (ctx.clone(), reload.clone());
        restore.connect_clicked(move |_| {
            let Some(win) = ctx.0.upgrade() else { return };
            let (Some(config), Some(backup)) = (
                scratch::config_dir(),
                scratch::backups_root().and_then(|r| scratch::latest_backup(&r)),
            ) else {
                notice(&win, "No backup", "There is no backup of old configs.");
                return;
            };
            let body = format!(
                "The old configs in {} go back where they were and Hyprland reloads. The config you made from scratch becomes the scratch file again, so you can keep designing.",
                backup.display()
            );
            let reload = reload.clone();
            let w = win.downgrade();
            confirm(&win, "Restore your old configs?", &body, "Restore", false, move || {
                match scratch::restore(&config, &backup) {
                    Ok(staging) => {
                        std::thread::spawn(|| {
                            let _ = hyprland_editor_discovery::live_reload();
                        });
                        reload(staging, "Your old configs are back; the scratch design is open again.");
                    }
                    Err(e) => {
                        if let Some(w) = w.upgrade() {
                            notice(&w, "Nothing was restored", &e);
                        }
                    }
                }
            });
        });
    }
    {
        let ctx = ctx.clone();
        delete.connect_clicked(move |_| {
            let Some(win) = ctx.0.upgrade() else { return };
            let Some((root, backup)) = scratch::backups_root()
                .and_then(|r| scratch::latest_backup(&r).map(|b| (r, b)))
            else {
                return;
            };
            let body = format!(
                "{} and everything in it is deleted for good. Do this only once your new config works the way you want.",
                backup.display()
            );
            let (state, w) = (ctx.1.clone(), win.downgrade());
            confirm(&win, "Delete the old configs?", &body, "Delete Backup", true, move || {
                let Some(w) = w.upgrade() else { return };
                match scratch::delete_backup(&root, &backup) {
                    Ok(()) => super::refresh_home(&state),
                    Err(e) => notice(&w, "Nothing was deleted", &e),
                }
            });
        });
    }
}
