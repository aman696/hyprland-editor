mod animations;
mod bind_forms;
mod bindings;
mod capture_worker;
mod changes;
mod choices;
mod compiler_check;
#[allow(dead_code)] // Separate installed role; never selects a saved Lua 5.4 model.
mod compiler_client;
mod controls;
mod desktop;
mod detected_devices;
mod detected_outputs;
mod device_forms;
mod devices;
mod directory_worker;
mod fd_channel;
mod gestures;
mod graph_migration;
#[cfg(test)]
mod graph_transaction_tests;
mod history;
mod hyprlock;
mod legacy_binding_editor;
mod legacy_capture;
mod legacy_file_editor;
mod legacy_includes;
mod legacy_source;
mod legacy_trace;
mod legacy_tree_export;
mod legacy_variables;
mod live_binds;
mod live_native;
mod lockscreen;
mod monitors;
mod native_build;
mod overrides;
mod pages;
mod presentation;
mod preview;
mod preview_layers;
mod preview_preparation;
mod process_policy;
mod project_copy;
mod project_export;
mod project_save;
mod projection_worker;
mod reconciliation;
mod replace;
mod review;
mod rule_forms;
mod rules;
mod scratch;
mod selector_forms;
mod session_editor;
mod settings_preview;
mod setup;
mod source_access;
mod source_analysis;
mod source_changes;
mod source_compound_forms;
mod source_context;
mod source_declarations;
mod source_family_editor;
mod source_graph;
mod source_modules;
mod source_monitors;
mod source_overrides;
mod source_pending;
mod source_provenance;
mod source_reconcile;
mod source_submap_header;
mod studio;
#[cfg(test)]
mod test_support;
mod text_export;
mod theme;
mod worker;
mod worker_budget;
mod workflow;
mod workspaces;
use adw::prelude::*;
use hyprland_editor_core::{
    catalogue, source::SourceIdentity, Draft, Setting, Value, AUDITED_MAIN, BASELINE,
};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc, sync::Arc};

type Shared = Rc<RefCell<State>>;
struct State {
    main_status: gtk::glib::WeakRef<gtk::Label>,
    /// The Overview page, refreshed after imports and page switches.
    home: gtk::glib::WeakRef<gtk::Box>,
    catalogue: Vec<Setting>,
    draft: Draft,
    undo: history::History,
    drafts: BTreeMap<String, Draft>,
    visible: Vec<Setting>,
    category: Option<String>,
    sources: BTreeMap<String, Arc<hyprland_editor_core::lua::LuaDocument>>,
    legacy_sources: BTreeMap<String, Arc<legacy_source::Document>>,
    saved_legacy_sources: BTreeMap<String, Option<String>>,
    legacy_include_files: Option<Arc<legacy_capture::Snapshot>>,
    saved_legacy_include_files: Option<String>,
    source_origins: BTreeMap<String, SourceIdentity>,
    source_graphs: BTreeMap<String, Arc<source_graph::Saved>>,
    saved_source_graphs: BTreeMap<String, Option<String>>,
    saved_source_origins: BTreeMap<String, Option<SourceIdentity>>,
    active: Option<hyprland_editor_discovery::Snapshot>,
    generation: u64,
    saved: BTreeMap<String, BTreeMap<String, Value>>,
    monitors: BTreeMap<String, Vec<hyprland_editor_core::monitor::Rule>>,
    saved_monitors: BTreeMap<String, Vec<hyprland_editor_core::monitor::Rule>>,
    devices: BTreeMap<String, Vec<hyprland_editor_core::device::Spec>>,
    saved_devices: BTreeMap<String, Vec<hyprland_editor_core::device::Spec>>,
    bindings: BTreeMap<String, hyprland_editor_core::binding::Draft>,
    saved_bindings: BTreeMap<String, hyprland_editor_core::binding::Draft>,
    gestures: BTreeMap<String, hyprland_editor_core::gesture::Draft>,
    saved_gestures: BTreeMap<String, hyprland_editor_core::gesture::Draft>,
    session: BTreeMap<String, hyprland_editor_core::session::Draft>,
    saved_session: BTreeMap<String, hyprland_editor_core::session::Draft>,
    animations: BTreeMap<String, hyprland_editor_core::animation::Draft>,
    saved_animations: BTreeMap<String, hyprland_editor_core::animation::Draft>,
    rules: BTreeMap<String, Vec<hyprland_editor_core::rule::Rule>>,
    saved_rules: BTreeMap<String, Vec<hyprland_editor_core::rule::Rule>>,
    workspace_rules: BTreeMap<String, Vec<hyprland_editor_core::workspace_rule::Rule>>,
    saved_workspace_rules: BTreeMap<String, Vec<hyprland_editor_core::workspace_rule::Rule>>,
    /// Every family as last imported, for "What Changes" and previews.
    imported: BTreeMap<String, changes::Baseline>,
}
/// Whether one version's family differs from its saved copy; a missing entry
/// compares as `empty`.
fn family_changed<T, U: PartialEq + ?Sized>(
    live: &BTreeMap<String, T>,
    saved: &BTreeMap<String, T>,
    version: &str,
    empty: &U,
    view: impl Fn(&T) -> &U,
) -> bool {
    live.get(version).map_or(empty, &view) != saved.get(version).map_or(empty, &view)
}
impl State {
    fn dirty_version(&self, version: &str) -> bool {
        let draft = if self.draft.version == version {
            Some(&self.draft)
        } else {
            self.drafts.get(version)
        };
        let values_changed = draft.is_some_and(|d| {
            self.saved
                .get(version)
                .map_or(!d.values.is_empty(), |saved| saved != &d.values)
        });
        let source_changed = self.source_origins.get(version)
            != self
                .saved_source_origins
                .get(version)
                .and_then(Option::as_ref);
        let empty_bindings = hyprland_editor_core::binding::Draft::default();
        family_changed(
            &self.rules,
            &self.saved_rules,
            version,
            &[][..],
            Vec::as_slice,
        ) || family_changed(
            &self.animations,
            &self.saved_animations,
            version,
            &[][..],
            |a| a.declarations.as_slice(),
        ) || family_changed(
            &self.gestures,
            &self.saved_gestures,
            version,
            &[][..],
            |g| g.declarations.as_slice(),
        ) || family_changed(&self.session, &self.saved_session, version, &[][..], |d| {
            d.entries.as_slice()
        }) || family_changed(
            &self.bindings,
            &self.saved_bindings,
            version,
            &empty_bindings,
            |b| b,
        ) || family_changed(
            &self.workspace_rules,
            &self.saved_workspace_rules,
            version,
            &[][..],
            Vec::as_slice,
        ) || values_changed
            || self
                .source_graphs
                .get(version)
                .map(|g| g.fingerprint.as_str())
                != self
                    .saved_source_graphs
                    .get(version)
                    .and_then(Option::as_deref)
            || source_changed
            || self
                .legacy_sources
                .get(version)
                .map(|d| d.session.source_sha256.as_str())
                != self
                    .saved_legacy_sources
                    .get(version)
                    .and_then(Option::as_deref)
            || (version == BASELINE
                && self
                    .legacy_include_files
                    .as_ref()
                    .map(|snapshot| snapshot.fingerprint.as_str())
                    != self.saved_legacy_include_files.as_deref())
            || family_changed(
                &self.monitors,
                &self.saved_monitors,
                version,
                &[][..],
                Vec::as_slice,
            )
            || family_changed(
                &self.devices,
                &self.saved_devices,
                version,
                &[][..],
                Vec::as_slice,
            )
    }
    fn dirty(&self) -> bool {
        let current = &self.draft.version;
        // A config opened and not changed since has nothing to lose: its file
        // still holds every value. (Captured dependency files are kept only
        // in the draft, so they still count.)
        let untouched_import = self.imported.contains_key(current)
            && !self.source_graphs.contains_key(current)
            && self.legacy_include_files.is_none()
            && changes::rows(self).is_empty();
        (self.dirty_version(current) && !untouched_import)
            || self
                .drafts
                .keys()
                .filter(|v| *v != current)
                .any(|v| self.dirty_version(v))
    }
    fn remember(&mut self, id: &str) -> Result<(), String> {
        self.undo.field(id, self.draft.values.get(id).cloned())?;
        self.generation += 1;
        Ok(())
    }
    fn replace_source(
        &mut self,
        document: Arc<hyprland_editor_core::lua::LuaDocument>,
        origin: SourceIdentity,
        draft: Draft,
    ) -> Result<(), String> {
        if self.source_graphs.contains_key(&self.draft.version) {
            return Err("This workspace retains a source graph. Single-file replacement would invalidate its inputs; graph reconciliation is still required.".into());
        }
        draft.validate(&self.catalogue)?;
        origin.validate(&document.source)?;
        if draft.version != self.draft.version || document.report.draft.version != draft.version {
            return Err("Source revision belongs to a different snapshot".into());
        }
        let version = self.draft.version.clone();
        let old_doc = self
            .sources
            .get(&version)
            .cloned()
            .ok_or("Source snapshot missing")?;
        let old_origin = self
            .source_origins
            .get(&version)
            .cloned()
            .ok_or("Source identity missing")?;
        self.undo.source(&self.draft, &draft, old_doc, old_origin)?;
        self.sources.insert(version.clone(), document);
        self.source_origins.insert(version, origin);
        self.draft = draft;
        self.generation += 1;
        Ok(())
    }
    fn keep_graph(&mut self, graph: Arc<source_graph::Saved>) -> Result<(), String> {
        self.keep_graph_and_overrides(graph, self.draft.clone())
    }
    fn check_graph_root(&self, graph: &source_graph::Saved) -> Result<(), String> {
        let version = &self.draft.version;
        let root = graph
            .bundle
            .sources
            .iter()
            .find(|s| s.id == graph.bundle.graph.root)
            .ok_or("Graph root missing")?;
        if graph.version != *version
            || self.source_origins.get(version) != Some(&root.origin)
            || self
                .sources
                .get(version)
                .is_none_or(|d| d.source != root.content)
        {
            return Err("Analyze the imported root at its exact recorded revision before retaining the graph.".into());
        }
        Ok(())
    }
    fn keep_graph_and_monitors(
        &mut self,
        graph: Arc<source_graph::Saved>,
        monitors: Vec<hyprland_editor_core::monitor::Rule>,
    ) -> Result<(), String> {
        hyprland_editor_core::monitor::validate(&monitors, &self.draft.version)?;
        self.check_graph_root(&graph)?;
        let version = self.draft.version.clone();
        self.undo.graph_monitors(
            self.source_graphs.get(&version).cloned(),
            self.monitors.get(&version).cloned(),
        )?;
        self.source_graphs.insert(version.clone(), graph);
        self.monitors.insert(version, monitors);
        self.generation += 1;
        Ok(())
    }
    fn keep_graph_and_overrides(
        &mut self,
        graph: Arc<source_graph::Saved>,
        draft: Draft,
    ) -> Result<(), String> {
        self.check_graph_root(&graph)?;
        let version = &self.draft.version;
        let document = self
            .sources
            .get(version)
            .cloned()
            .ok_or("Source snapshot missing")?;
        let origin = self
            .source_origins
            .get(version)
            .cloned()
            .ok_or("Source identity missing")?;
        self.keep_graph_revision(graph, draft, document, origin, self.generation)
    }
    /// Commit a freshly rebuilt graph and its captured root under one inverse.
    /// Callers must separately reconstruct dependencies and review merge choices.
    fn keep_graph_revision(
        &mut self,
        graph: Arc<source_graph::Saved>,
        draft: Draft,
        document: Arc<hyprland_editor_core::lua::LuaDocument>,
        origin: SourceIdentity,
        expected_generation: u64,
    ) -> Result<(), String> {
        if self.generation != expected_generation {
            return Err("The draft changed while its graph revision was being reviewed".into());
        }
        draft.validate(&self.catalogue)?;
        origin.validate(&document.source)?;
        let root = graph
            .bundle
            .sources
            .iter()
            .find(|s| s.id == graph.bundle.graph.root)
            .ok_or("Graph root missing")?;
        if graph.version != self.draft.version
            || document.report.draft.version != self.draft.version
            || document.report.source_sha256
                != hyprland_editor_core::lua::source_hash(&document.source)
            || root.content != document.source
            || root.origin != origin
        {
            return Err(
                "The graph and parsed root must use the same captured bytes, identity and snapshot"
                    .into(),
            );
        }
        if draft.version != self.draft.version
            || draft.values.iter().any(|(id, value)| {
                self.draft
                    .values
                    .get(id)
                    .is_none_or(|old| match (old, value) {
                        (Value::Float(a), Value::Float(b)) => a.to_bits() != b.to_bits(),
                        _ => old != value,
                    })
            })
        {
            return Err(
                "Source reconciliation can only remove explicitly reviewed overrides".into(),
            );
        }
        let changes = self
            .draft
            .values
            .iter()
            .filter(|(id, _)| !draft.values.contains_key(*id))
            .map(|(id, v)| (id.clone(), Some(v.clone())))
            .collect::<Vec<_>>();
        let version = &self.draft.version;
        let old_document = self
            .sources
            .get(version)
            .cloned()
            .ok_or("Source snapshot missing")?;
        let old_origin = self
            .source_origins
            .get(version)
            .cloned()
            .ok_or("Source identity missing")?;
        let source_changed = old_document.source != document.source || old_origin != origin;
        if changes.is_empty()
            && !source_changed
            && self
                .source_graphs
                .get(version)
                .is_some_and(|g| g.fingerprint == graph.fingerprint)
        {
            return Ok(());
        }
        self.undo.graph(
            self.source_graphs.get(version).cloned(),
            changes,
            source_changed.then_some((old_document, old_origin)),
        )?;
        if source_changed {
            self.sources.insert(version.clone(), document);
            self.source_origins.insert(version.clone(), origin);
        }
        self.source_graphs.insert(version.clone(), graph);
        self.draft = draft;
        self.generation += 1;
        Ok(())
    }
    fn undo_last(&mut self) {
        let Some(operation) = self.undo.pop() else {
            return;
        };
        match operation {
            history::Undo::LegacyIncludeFiles { previous } => self.legacy_include_files = previous,
            history::Undo::LegacyRevision { previous, .. } => {
                legacy_variables::restore(self, *previous)
            }
            history::Undo::Graph {
                previous,
                source,
                changes,
                monitor_changed,
                previous_monitors,
                ..
            } => {
                if let Some(source) = source {
                    self.sources
                        .insert(self.draft.version.clone(), source.document);
                    self.source_origins
                        .insert(self.draft.version.clone(), source.origin);
                }
                if let Some(graph) = previous {
                    self.source_graphs.insert(self.draft.version.clone(), graph);
                } else {
                    self.source_graphs.remove(&self.draft.version);
                }
                for (id, previous) in changes {
                    if let Some(value) = previous {
                        self.draft.values.insert(id, value);
                    } else {
                        self.draft.values.remove(&id);
                    }
                }
                if monitor_changed {
                    if let Some(monitors) = previous_monitors {
                        self.monitors.insert(self.draft.version.clone(), monitors);
                    } else {
                        self.monitors.remove(&self.draft.version);
                    }
                }
            }
            history::Undo::Field { id, previous } => {
                if let Some(value) = previous {
                    self.draft.values.insert(id, value);
                } else {
                    self.draft.values.remove(&id);
                }
            }
            history::Undo::Source {
                changes,
                document,
                origin,
                ..
            } => {
                for (id, previous) in changes {
                    if let Some(value) = previous {
                        self.draft.values.insert(id, value);
                    } else {
                        self.draft.values.remove(&id);
                    }
                }
                let version = self.draft.version.clone();
                self.sources.insert(version.clone(), document);
                self.source_origins.insert(version, origin);
            }
            history::Undo::Session { previous, .. } => {
                self.session.insert(self.draft.version.clone(), previous);
            }
            history::Undo::Gestures { previous, .. } => {
                self.gestures.insert(self.draft.version.clone(), previous);
            }
            history::Undo::Animations { previous, .. } => {
                self.animations.insert(self.draft.version.clone(), previous);
            }
            history::Undo::Rules { previous, .. } => {
                self.rules.insert(self.draft.version.clone(), previous);
            }
            history::Undo::Workspaces { previous, .. } => {
                self.workspace_rules
                    .insert(self.draft.version.clone(), previous);
            }
            history::Undo::Bindings { inverse, .. } => {
                inverse.restore(self.bindings.entry(self.draft.version.clone()).or_default());
            }
            history::Undo::Devices { previous, .. } => {
                self.devices.insert(self.draft.version.clone(), previous);
            }
            history::Undo::Monitors { previous, .. } => {
                self.monitors.insert(self.draft.version.clone(), previous);
            }
        }
        self.generation += 1;
    }
    fn export_lua(&self) -> Result<String, String> {
        if self
            .source_graphs
            .get(&self.draft.version)
            .is_some_and(|g| {
                !g.bundle.graph.revisions.is_empty() || !g.bundle.graph.private.is_empty()
            })
        {
            return Err("This draft includes private source revisions. Save the full workspace; override-only export would omit them. Full source export is not available yet.".into());
        }
        let mut text = self.draft.export_lua(&self.catalogue)?;
        if let Some(rules) = self.monitors.get(&self.draft.version) {
            if !rules.is_empty() {
                text.push_str(&hyprland_editor_core::monitor::export_lua(
                    rules,
                    &self.draft.version,
                )?);
            }
        }
        if let Some(specs) = self.devices.get(&self.draft.version) {
            text.push_str(&hyprland_editor_core::device::export_lua(
                specs,
                &self.draft.version,
            )?);
        }
        if let Some(rules) = self.workspace_rules.get(&self.draft.version) {
            text.push_str(&hyprland_editor_core::workspace_rule::export_lua(
                rules,
                &self.draft.version,
            )?);
        }
        if let Some(rules) = self.rules.get(&self.draft.version) {
            text.push_str(&hyprland_editor_core::rule::export_lua(
                rules,
                &self.draft.version,
            )?);
        }
        if let Some(bindings) = self.bindings.get(&self.draft.version) {
            text.push_str(&bindings.export_lua(&self.draft.version)?);
        }
        if let Some(animations) = self.animations.get(&self.draft.version) {
            text.push_str(&animations.export_lua(&self.draft.version)?);
        }
        if let Some(gestures) = self.gestures.get(&self.draft.version) {
            text.push_str(&gestures.export_lua(&self.draft.version)?);
        }
        if let Some(session) = self.session.get(&self.draft.version) {
            text.push_str(&session.export_lua(&self.draft.version)?);
        }
        Ok(text)
    }
    fn replace_session(
        &mut self,
        session: hyprland_editor_core::session::Draft,
    ) -> Result<(), String> {
        session.validate(&self.draft.version)?;
        let before = self
            .session
            .get(&self.draft.version)
            .cloned()
            .unwrap_or_default();
        if before == session {
            return Ok(());
        }
        self.undo.session(before)?;
        self.session.insert(self.draft.version.clone(), session);
        self.generation += 1;
        Ok(())
    }
    fn replace_gestures(
        &mut self,
        gestures: hyprland_editor_core::gesture::Draft,
    ) -> Result<(), String> {
        gestures.validate(&self.draft.version)?;
        let before = self
            .gestures
            .get(&self.draft.version)
            .cloned()
            .unwrap_or_default();
        if before == gestures {
            return Ok(());
        }
        self.undo.gestures(before)?;
        self.gestures.insert(self.draft.version.clone(), gestures);
        self.generation += 1;
        Ok(())
    }
    fn replace_animations(
        &mut self,
        animations: hyprland_editor_core::animation::Draft,
    ) -> Result<(), String> {
        animations.validate(&self.draft.version)?;
        let before = self
            .animations
            .get(&self.draft.version)
            .cloned()
            .unwrap_or_default();
        if before == animations {
            return Ok(());
        }
        self.undo.animations(before)?;
        self.animations
            .insert(self.draft.version.clone(), animations);
        self.generation += 1;
        Ok(())
    }
    fn replace_rules(
        &mut self,
        rules: Vec<hyprland_editor_core::rule::Rule>,
    ) -> Result<(), String> {
        hyprland_editor_core::rule::validate(&rules, &self.draft.version)?;
        let before = self
            .rules
            .get(&self.draft.version)
            .cloned()
            .unwrap_or_default();
        if before == rules {
            return Ok(());
        }
        self.undo.rules(before)?;
        self.rules.insert(self.draft.version.clone(), rules);
        self.generation += 1;
        Ok(())
    }
    fn replace_workspaces(
        &mut self,
        rules: Vec<hyprland_editor_core::workspace_rule::Rule>,
    ) -> Result<(), String> {
        hyprland_editor_core::workspace_rule::validate(&rules, &self.draft.version)?;
        let before = self
            .workspace_rules
            .get(&self.draft.version)
            .cloned()
            .unwrap_or_default();
        if before == rules {
            return Ok(());
        }
        self.undo.workspaces(before)?;
        self.workspace_rules
            .insert(self.draft.version.clone(), rules);
        self.generation += 1;
        Ok(())
    }
    fn replace_bindings(
        &mut self,
        bindings: hyprland_editor_core::binding::Draft,
    ) -> Result<(), String> {
        bindings.validate(&self.draft.version)?;
        let before = self
            .bindings
            .get(&self.draft.version)
            .cloned()
            .unwrap_or_default();
        if before == bindings {
            return Ok(());
        }
        self.undo.bindings(&before, &bindings)?;
        self.bindings.insert(self.draft.version.clone(), bindings);
        self.generation += 1;
        Ok(())
    }
    fn replace_devices(
        &mut self,
        specs: Vec<hyprland_editor_core::device::Spec>,
    ) -> Result<(), String> {
        hyprland_editor_core::device::validate(&specs, &self.draft.version)?;
        let before = self
            .devices
            .get(&self.draft.version)
            .cloned()
            .unwrap_or_default();
        if before == specs {
            return Ok(());
        }
        self.undo.devices(before)?;
        self.devices.insert(self.draft.version.clone(), specs);
        self.generation += 1;
        Ok(())
    }
    fn replace_monitors(
        &mut self,
        rules: Vec<hyprland_editor_core::monitor::Rule>,
    ) -> Result<(), String> {
        hyprland_editor_core::monitor::validate(&rules, &self.draft.version)?;
        let before = self
            .monitors
            .get(&self.draft.version)
            .cloned()
            .unwrap_or_default();
        if before == rules {
            return Ok(());
        }
        self.undo.monitors(before)?;
        self.monitors.insert(self.draft.version.clone(), rules);
        self.generation += 1;
        Ok(())
    }
}
fn human_name(id: &str) -> String {
    presentation::setting_name(id)
}

fn label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.)
        .selectable(true)
        // Not a focus stop: a window's first label would otherwise open with
        // a text cursor in it.
        .focusable(false)
        .build()
}

fn summary(state: &Shared, status: &gtk::Label) {
    let s = state.borrow();
    status.set_text(&format!(
        "{} {} in draft{}{}{}{}{}{}{}{}{}. {}",
        s.draft.values.len(),
        if s.draft.values.len() == 1 {
            "setting"
        } else {
            "settings"
        },
        s.monitors
            .get(&s.draft.version)
            .filter(|m| !m.is_empty())
            .map_or(String::new(), |m| format!(", {} monitor rules", m.len())),
        s.devices
            .get(&s.draft.version)
            .filter(|d| !d.is_empty())
            .map_or(String::new(), |d| format!(", {} device rules", d.len())),
        s.bindings
            .get(&s.draft.version)
            .filter(|b| !b.is_empty())
            .map_or(String::new(), |b| format!(
                ", {} binding declarations",
                b.order.len() + b.legacy.as_ref().map_or(0, |d| d.entries.len())
            )),
        s.workspace_rules
            .get(&s.draft.version)
            .filter(|r| !r.is_empty())
            .map_or(String::new(), |r| format!(", {} workspace rules", r.len())),
        s.rules
            .get(&s.draft.version)
            .filter(|r| !r.is_empty())
            .map_or(String::new(), |r| format!(
                ", {} window/layer declarations",
                r.len()
            )),
        s.animations
            .get(&s.draft.version)
            .filter(|a| !a.is_empty())
            .map_or(String::new(), |a| format!(
                ", {} animation declarations",
                a.declarations.len()
            )),
        s.gestures
            .get(&s.draft.version)
            .filter(|g| !g.is_empty())
            .map_or(String::new(), |g| format!(
                ", {} gesture declarations",
                g.declarations.len()
            )),
        s.session
            .get(&s.draft.version)
            .filter(|d| !d.is_empty())
            .map_or(String::new(), |d| format!(
                ", {} session entries",
                d.entries.len()
            )),
        s.source_graphs
            .get(&s.draft.version)
            .filter(|g| !g.bundle.graph.revisions.is_empty() || !g.bundle.graph.private.is_empty())
            .map_or(String::new(), |g| if !g.bundle.graph.private.is_empty() {
                ", private source data".into()
            } else {
                format!(", {} source revisions", g.bundle.graph.revisions.len())
            }),
        if s.dirty_version(&s.draft.version) {
            "Unsaved changes"
        } else {
            "Saved"
        }
    ));
}
fn notice(window: &impl IsA<gtk::Window>, title: &str, body: &str) {
    // Error text may contain untrusted JSON keys; bound it before constructing GTK labels.
    let bounded: String = body.chars().take(4096).collect();
    let dialog = adw::MessageDialog::new(Some(window), Some(title), Some(&bounded));
    dialog.add_response("close", "Close");
    dialog.set_close_response("close");
    dialog.present();
}

/// Redraw the Overview page from the current state.
/// The two section groups, each with its sections in order: (group, title, sections).
type SectionGroup = (
    &'static str,
    &'static str,
    Vec<(&'static str, &'static str)>,
);
fn section_groups() -> [SectionGroup; 2] {
    let mut hyprland = vec![("overview", "Overview")];
    hyprland.extend(pages::PAGES.iter().map(|(n, t, _, _)| (*n, *t)));
    let desktop = desktop::SECTIONS
        .iter()
        .map(|s| (s.name, s.title))
        .collect();
    [
        ("hyprland", "Hyprland", hyprland),
        ("desktop", "Desktop", desktop),
    ]
}

/// Section navigation: a Hyprland | Desktop switch, and a row of section
/// chips for the chosen group under the header.
struct Nav {
    segments: Vec<(&'static str, gtk::ToggleButton)>,
    chips: Vec<(&'static str, &'static str, gtk::ToggleButton)>,
    chip_stack: gtk::Stack,
    /// The section last shown in each group, reopened by the group switch.
    last: RefCell<BTreeMap<&'static str, &'static str>>,
    syncing: std::cell::Cell<bool>,
}

fn navigation(
    stack: &adw::ViewStack,
    all_toggle: &gtk::ToggleButton,
) -> (std::rc::Rc<Nav>, gtk::Box) {
    let switch = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    switch.add_css_class("segmented");
    switch.set_widget_name("group-switch");
    let chip_stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(120)
        .build();
    let mut segments = Vec::new();
    let mut chips = Vec::new();
    let mut last = BTreeMap::new();
    let mut lead: Option<gtk::ToggleButton> = None;
    for (group, title, sections) in section_groups() {
        let segment = gtk::ToggleButton::with_label(title);
        segment.set_widget_name(&format!("group-{group}"));
        segment.set_group(lead.as_ref());
        lead.get_or_insert_with(|| segment.clone());
        switch.append(&segment);
        segments.push((group, segment));
        let flow = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let mut first: Option<gtk::ToggleButton> = None;
        for (name, label) in &sections {
            let chip = gtk::ToggleButton::with_label(label);
            chip.add_css_class("chip");
            chip.set_widget_name(name);
            chip.set_group(first.as_ref());
            first.get_or_insert_with(|| chip.clone());
            flow.append(&chip);
            chips.push((*name, group, chip));
        }
        last.insert(group, sections[0].0);
        // One line of chips; scrolls sideways when the window is narrow.
        let line = gtk::ScrolledWindow::builder()
            .child(&flow)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .hscrollbar_policy(gtk::PolicyType::External)
            .build();
        chip_stack.add_named(&line, Some(group));
    }
    // One row: the group switch, then that group's chips.
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    bar.add_css_class("chip-bar");
    bar.set_widget_name("section-chips");
    switch.set_valign(gtk::Align::Center);
    bar.append(&switch);
    chip_stack.set_hexpand(true);
    chip_stack.set_valign(gtk::Align::Center);
    bar.append(&chip_stack);
    let nav = std::rc::Rc::new(Nav {
        segments,
        chips,
        chip_stack,
        last: RefCell::new(last),
        syncing: std::cell::Cell::new(false),
    });
    for (name, _, chip) in &nav.chips {
        let (stack, all, nav, name) = (
            stack.downgrade(),
            all_toggle.downgrade(),
            std::rc::Rc::downgrade(&nav),
            *name,
        );
        chip.connect_clicked(move |chip| {
            if nav.upgrade().is_some_and(|n| n.syncing.get()) {
                return;
            }
            chip.set_active(true);
            if let Some(all) = all.upgrade() {
                all.set_active(false);
            }
            if let Some(stack) = stack.upgrade() {
                stack.set_visible_child_name(name);
            }
        });
    }
    for (group, segment) in &nav.segments {
        let (stack, all, weak, group) = (
            stack.downgrade(),
            all_toggle.downgrade(),
            std::rc::Rc::downgrade(&nav),
            *group,
        );
        segment.connect_clicked(move |segment| {
            let Some(nav) = weak.upgrade() else { return };
            if nav.syncing.get() {
                return;
            }
            segment.set_active(true);
            if let Some(all) = all.upgrade() {
                all.set_active(false);
            }
            let target = nav.last.borrow().get(group).copied();
            if let (Some(stack), Some(target)) = (stack.upgrade(), target) {
                stack.set_visible_child_name(target);
            }
        });
    }
    select_section(&nav, "overview");
    (nav, bar)
}

/// Add `command` to the draft's commands run when Hyprland starts (once).
fn add_start_command(state: &Shared, command: &str) -> Result<(), String> {
    use hyprland_editor_core::session::{Entry, Trigger};
    let mut s = state.borrow_mut();
    let mut draft = s.session.get(&s.draft.version).cloned().unwrap_or_default();
    let present = draft.entries.iter().any(|e| {
        matches!(e, Entry::Command { command: c, .. } | Entry::LegacyCommand { command: c, .. } if c == command)
    });
    if present {
        return Err("The Hyprland draft already starts it".into());
    }
    draft.entries.push(Entry::Command {
        command: command.to_owned(),
        trigger: Trigger::Start,
    });
    s.replace_session(draft)
}

/// Show `name` as the current section: its group's switch and chip.
fn select_section(nav: &Nav, name: &str) {
    let Some((section, group, chip)) = nav.chips.iter().find(|c| c.0 == name) else {
        return;
    };
    nav.syncing.set(true);
    nav.last.borrow_mut().insert(group, section);
    for (g, segment) in &nav.segments {
        if g == group {
            segment.set_active(true);
        }
    }
    chip.set_active(true);
    nav.chip_stack.set_visible_child_name(group);
    nav.syncing.set(false);
}

fn refresh_home(state: &Shared) {
    let home = state.borrow().home.upgrade();
    if let Some(home) = home {
        theme::home(&home, &overview(&state.borrow()));
    }
}
/// The Hyprland config in the usual place (`hyprland.lua` first, as
/// Hyprland itself prefers it), if there is one.
fn found_config() -> Option<std::path::PathBuf> {
    ["hypr/hyprland.lua", "hypr/hyprland.conf"]
        .into_iter()
        .filter_map(desktop::run::config_path)
        .find(|p| p.is_file())
}
/// What the home page shows: the imported file, entries per editor, changes.
fn overview(s: &State) -> theme::Overview {
    let v = &s.draft.version;
    let mut counts = BTreeMap::new();
    counts.insert(
        "binds",
        s.bindings.get(v).map_or(0, |b| {
            b.binds.len() + b.unbinds.len() + b.legacy.as_ref().map_or(0, |l| l.entries.len())
        }),
    );
    counts.insert("devices", s.devices.get(v).map_or(0, Vec::len));
    counts.insert(
        "gestures",
        s.gestures.get(v).map_or(0, |g| g.declarations.len()),
    );
    counts.insert("rules", s.rules.get(v).map_or(0, Vec::len));
    counts.insert("workspaces", s.workspace_rules.get(v).map_or(0, Vec::len));
    counts.insert("monitors", s.monitors.get(v).map_or(0, Vec::len));
    counts.insert(
        "animations",
        s.animations.get(v).map_or(0, |a| a.declarations.len()),
    );
    counts.insert("session", s.session.get(v).map_or(0, |e| e.entries.len()));
    theme::Overview {
        found: found_config().map(|p| presentation::tilde(&p.display().to_string())),
        backup: scratch::backups_root()
            .and_then(|r| scratch::latest_backup(&r))
            .map(|b| presentation::tilde(&b.display().to_string())),
        source: s
            .source_origins
            .get(v)
            .map(|o| presentation::tilde(&o.display_path())),
        counts,
        changes: changes::rows(s).len(),
        // Unresolved `require` calls and no module graph kept yet.
        modules: !s.source_graphs.contains_key(v)
            && s.sources.get(v).is_some_and(|doc| {
                let lines: Vec<&str> = doc.source.lines().collect();
                doc.report.diagnostics.iter().any(|d| {
                    lines
                        .get(d.line.wrapping_sub(1))
                        .is_some_and(|l| l.contains("require"))
                })
            }),
    }
}
/// What Try on Hyprland sends for one setting: a keyword line for native
/// `.conf` configs (`true`), or a Lua `hl.config` otherwise.
fn live_payload(s: &State, setting: &Setting, value: Value) -> Result<(bool, String), String> {
    let mut draft = Draft::new(&setting.version);
    draft.values.insert(setting.id.clone(), value);
    if s.legacy_sources.contains_key(&setting.version) {
        let workspace = hyprland_editor_core::workspace::Workspace::new(draft);
        Ok((true, live_native::keywords(&workspace, &s.catalogue)?))
    } else {
        Ok((false, draft.export_lua(&s.catalogue)?))
    }
}
fn live_job(
    s: &State,
    setting: &Setting,
    value: Value,
) -> Result<Box<dyn FnOnce() -> Result<String, String> + Send>, String> {
    Ok(match live_payload(s, setting, value)? {
        (true, lines) => Box::new(move || hyprland_editor_discovery::live_keywords(&lines)),
        (false, lua) => Box::new(move || hyprland_editor_discovery::live_eval(&lua)),
    })
}

/// Try on Hyprland applies the form's value to the running compositor now;
/// Revert reloads the config from disk. Files are not changed.
fn live_row(
    state: &Shared,
    setting: &Setting,
    getter: Rc<dyn Fn() -> Result<Value, String>>,
) -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let try_it = gtk::Button::with_label("Try on Hyprland");
    try_it.add_css_class("suggested-action");
    try_it.set_tooltip_text(Some(
        "Apply this value to your running Hyprland now. Files are not changed.",
    ));
    let revert = gtk::Button::with_label("Revert");
    revert.set_tooltip_text(Some("Reload your config from disk (hyprctl reload)"));
    buttons.append(&try_it);
    buttons.append(&revert);
    column.append(&buttons);
    let note = label("See the change on your desktop right away; Revert or closing the app goes back to your config.");
    note.add_css_class("dim-label");
    column.append(&note);
    let (state, setting) = (state.clone(), setting.clone());
    let report = note.downgrade();
    try_it.connect_clicked(move |button| {
        let job = getter().and_then(|value| live_job(&state.borrow(), &setting, value));
        let job = match job {
            Ok(job) => job,
            Err(e) => {
                if let Some(note) = report.upgrade() {
                    note.set_text(&e);
                }
                return;
            }
        };
        button.set_sensitive(false);
        let (button, report) = (button.downgrade(), report.clone());
        gtk::glib::spawn_future_local(async move {
            let result = gtk::gio::spawn_blocking(job)
                .await
                .unwrap_or_else(|_| Err("Live worker failed".into()));
            if let Some(button) = button.upgrade() {
                button.set_sensitive(true);
            }
            let text = match result {
                Ok(reply) if hyprland_editor_discovery::live_accepted(&reply) => {
                    studio::LIVE_TRIAL.store(true, std::sync::atomic::Ordering::Relaxed);
                    "Applied to Hyprland. Revert or close the app to go back to your config."
                        .to_string()
                }
                Ok(reply) => format!(
                    "Hyprland replied: {}",
                    reply.lines().next().unwrap_or_default()
                ),
                Err(e) => format!("Could not reach Hyprland: {e}"),
            };
            if let Some(note) = report.upgrade() {
                note.set_text(&text);
            }
        });
    });
    let report = note.downgrade();
    revert.connect_clicked(move |_| {
        let report = report.clone();
        gtk::glib::spawn_future_local(async move {
            let result = gtk::gio::spawn_blocking(hyprland_editor_discovery::live_reload)
                .await
                .unwrap_or_else(|_| Err("Live worker failed".into()));
            if result.is_ok() {
                studio::LIVE_TRIAL.store(false, std::sync::atomic::Ordering::Relaxed);
            }
            if let Some(note) = report.upgrade() {
                note.set_text(&match result {
                    Ok(_) => "Hyprland reloaded your config from disk.".to_string(),
                    Err(e) => format!("Revert failed: {e}"),
                });
            }
        });
    });
    column
}

/// Imported (or saved) values against the draft, drawn on a mock desktop.
/// The preview follows the form as you type: each frame draws the draft with
/// the form's current value.
fn preview_group(
    s: &State,
    setting: &Setting,
    getter: Rc<dyn Fn() -> Result<Value, String>>,
) -> adw::PreferencesGroup {
    let version = setting.version.clone();
    let saved = changes::baseline_values(s, &version);
    let before = settings_preview::Look::of(&saved, &s.catalogue, &version);
    let (values, catalogue, id) = (
        s.draft.values.clone(),
        s.catalogue.clone(),
        setting.id.clone(),
    );
    let after = move || {
        let mut values = values.clone();
        if let Ok(value) = getter() {
            values.insert(id.clone(), value);
        }
        settings_preview::Look::of(&values, &catalogue, &version)
    };
    let group = adw::PreferencesGroup::new();
    group.set_title("Preview");
    group.set_description(Some(
        "A simulation of the imported (or saved) values against the draft. Use Try on Hyprland above, or Live in the header, to see it on your desktop.",
    ));
    let frame = gtk::Frame::new(None);
    frame.set_child(Some(&settings_preview::widget(before, after)));
    group.add(&frame);
    group
}
fn detail(state: &Shared, panel: &gtk::Box, setting: &Setting, status: &gtk::Label) {
    while let Some(child) = panel.first_child() {
        panel.remove(&child);
    }
    let context = label(&presentation::context(&setting.id));
    context.add_css_class("dim-label");
    panel.append(&context);
    let title = label(&human_name(&setting.id));
    title.add_css_class("title-1");
    panel.append(&title);
    let current = state.borrow().draft.values.get(&setting.id).cloned();
    let observed = state
        .borrow()
        .active
        .as_ref()
        .filter(|a| a.version.as_deref() == Some(setting.version.as_str()))
        .and_then(|a| a.values.get(&setting.id))
        .cloned();
    let description = observed
        .as_ref()
        .map(|o| o.description.as_str())
        .filter(|d| !d.is_empty())
        .unwrap_or(presentation::help(setting));
    let description: String = description.chars().take(320).collect();
    let help = label(&description);
    help.add_css_class("dim-label");
    panel.append(&help);
    let group = adw::PreferencesGroup::new();
    group.set_title("Value");
    let initial = current
        .clone()
        .or_else(|| observed.as_ref().and_then(|o| o.current.clone()))
        .or_else(|| setting.known_default());
    // The live row and the preview follow the draft, else what the row shows.
    let getter: Rc<dyn Fn() -> Result<Value, String>> = {
        let (state, id, initial) = (state.clone(), setting.id.clone(), initial.clone());
        Rc::new(move || {
            state
                .borrow()
                .draft
                .values
                .get(&id)
                .cloned()
                .or_else(|| initial.clone())
                .ok_or_else(|| "Choose a value first.".to_string())
        })
    };
    let message = label("");
    message.add_css_class("error");
    message.set_visible(false);
    let is_set: Rc<dyn Fn() -> bool> = {
        let (state, id) = (state.clone(), setting.id.clone());
        Rc::new(move || state.borrow().draft.values.contains_key(&id))
    };
    let apply: Rc<dyn Fn(Option<Value>)> = {
        let (state, status, spec) = (state.clone(), status.clone(), setting.clone());
        let (panel, group, message) = (panel.downgrade(), group.downgrade(), message.downgrade());
        Rc::new(move |value: Option<Value>| {
            let removed = value.is_none();
            let result = pages::set(&state, &status, &spec, value);
            if let Some(message) = message.upgrade() {
                message.set_text(result.as_ref().err().map_or("", String::as_str));
                message.set_visible(result.is_err());
            }
            if result.is_err() {
                return;
            }
            if removed {
                // The row still shows the removed value; rebuild the panel.
                let (state, status, spec, panel) =
                    (state.clone(), status.clone(), spec.clone(), panel.clone());
                gtk::glib::idle_add_local_once(move || {
                    if let Some(panel) = panel.upgrade() {
                        detail(&state, &panel, &spec, &status);
                    }
                });
            } else if let Some(group) = group.upgrade() {
                group.set_description(Some("This value is in the draft"));
            }
        })
    };
    let control = pages::control_row(
        setting,
        &human_name(&setting.id),
        "",
        initial,
        "Remove Override (use your config's value)",
        is_set,
        apply,
    );
    control.set_widget_name("detail-value");
    group.add(&control);
    let origin = if current.is_some() {
        "This value is in the draft".into()
    } else if observed.as_ref().is_some_and(|o| o.current.is_some()) {
        "Starting from the desktop snapshot".into()
    } else if let Some(value) = setting.known_default() {
        format!("Default: {}", presentation::value_text(&value))
    } else {
        "Default unavailable. Choose a value explicitly.".into()
    };
    group.set_description(Some(&origin));
    panel.append(&group);
    panel.append(&live_row(state, setting, getter.clone()));
    if settings_preview::COVERED.contains(&setting.id.as_str()) {
        panel.append(&preview_group(&state.borrow(), setting, getter.clone()));
    }
    if state.borrow().legacy_sources.contains_key(&setting.version)
        && panel
            .root()
            .and_downcast::<adw::ApplicationWindow>()
            .is_some()
    {
        let trace = gtk::Button::with_label("Trace This Setting…");
        trace.set_halign(gtk::Align::Start);
        trace.add_css_class("flat");
        let (panel_ref, state, status, id) = (
            panel.downgrade(),
            state.clone(),
            status.clone(),
            setting.id.clone(),
        );
        trace.connect_clicked(move |_| {
            if let Some(parent) = panel_ref
                .upgrade()
                .and_then(|panel| panel.root().and_downcast::<adw::ApplicationWindow>())
            {
                legacy_trace::open(&parent, &state, &status, Some(&id));
            }
        });
        panel.append(&trace);
    }
    panel.append(&message);
    let advanced = gtk::Expander::builder()
        .label("Technical Details")
        .margin_top(8)
        .build();
    let details = gtk::Box::new(gtk::Orientation::Vertical, 8);
    details.set_margin_top(12);
    details.append(&label(&format!("Setting: {}", setting.id)));
    details.append(&label(&format!(
        "Type: {} · Version: {}",
        setting.kind, setting.version
    )));
    details.append(&label(&format!(
        "Default expression: {}",
        setting.default_expression
    )));
    if let Some(origin) = state.borrow().source_origins.get(&setting.version) {
        details.append(&label(&format!(
            "Recorded source: {}",
            origin.display_path()
        )));
        if let Some(resolved) = &origin.resolved_path {
            details.append(&label(&format!(
                "Resolved target: {}",
                hyprland_editor_core::source::display_path_bytes(resolved)
            )));
        }
        for link in &origin.links {
            details.append(&label(&format!(
                "Recorded link: {} → {}",
                hyprland_editor_core::source::display_path_bytes(&link.encountered_path),
                hyprland_editor_core::source::display_path_bytes(&link.target)
            )));
        }
        details.append(&label(&format!("Source revision: {}", origin.sha256)));
        details.append(&label(&format!(
            "Recorded ownership: {:?} (not write authorization)",
            origin.recorded_ownership
        )));
        details.append(&label("The editor uses a private source snapshot. Verify Source File checks an explicitly selected original or identical copy."));
    }
    if let Some(observation) = observed {
        let raw = serde_json::to_string(&observation.raw_current).unwrap_or_default();
        let raw: String = raw.chars().take(2048).collect();
        details.append(&label(&format!("Desktop snapshot: {raw}")));
        details.append(&label(
            "Snapshot values may be stale. Refresh them from the menu.",
        ));
    }
    let source = gtk::LinkButton::with_label(&setting.source, "View Audited Source");
    source.set_halign(gtk::Align::Start);
    details.append(&source);
    advanced.set_child(Some(&details));
    panel.append(&advanced);
}

fn refill(
    state: &Shared,
    model: &gtk::StringList,
    search: &gtk::SearchEntry,
    version: &gtk::DropDown,
) {
    let selected = if version.selected() == 0 {
        BASELINE
    } else {
        AUDITED_MAIN
    };
    let query = search.text().to_lowercase();
    let mut s = state.borrow_mut();
    let version_changed = s.visible.first().is_some_and(|x| x.version != selected);
    s.visible = s
        .catalogue
        .iter()
        .filter(|x| {
            x.version == selected
                && s.category
                    .as_ref()
                    .is_none_or(|cat| x.id.split(':').next() == Some(cat.as_str()))
                && (x.id.to_lowercase().contains(&query)
                    || human_name(&x.id).to_lowercase().contains(&query)
                    || presentation::context(&x.id).to_lowercase().contains(&query))
        })
        .cloned()
        .collect();
    let labels: Vec<String> = s.visible.iter().map(|x| x.id.clone()).collect();
    drop(s);
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    // SearchEntry can report the same query twice; keep the selected editor alive.
    if version_changed
        || model.n_items() as usize != labels.len()
        || labels
            .iter()
            .enumerate()
            .any(|(i, id)| model.string(i as u32).as_deref() != Some(*id))
    {
        model.splice(0, model.n_items(), &labels);
    }
}
/// Header navigation (group switch and chips) reaches every section; the Bar designer reads a
/// Waybar config, moves modules between zones and keeps keys it doesn't edit.
#[cfg(test)]
fn test_desktop(window: &adw::ApplicationWindow) {
    let widgets = test_support::descendants(window.upcast_ref());
    let stack = widgets
        .iter()
        .find_map(|w| w.clone().downcast::<adw::ViewStack>().ok())
        .unwrap();
    let chips: Vec<gtk::ToggleButton> = widgets
        .iter()
        .filter(|w| w.has_css_class("chip"))
        .filter_map(|w| w.clone().downcast::<gtk::ToggleButton>().ok())
        .collect();
    let names: Vec<String> = chips.iter().map(|c| c.widget_name().to_string()).collect();
    assert_eq!(names.first().map(String::as_str), Some("overview"));
    for section in &desktop::SECTIONS {
        assert!(
            names.iter().any(|n| n == section.name),
            "{} chip",
            section.name
        );
    }
    let segment = |group: &str| {
        widgets
            .iter()
            .find(|w| w.widget_name() == format!("group-{group}").as_str())
            .and_then(|w| w.clone().downcast::<gtk::ToggleButton>().ok())
            .unwrap()
    };
    // An in-memory design: nothing here may save into the real config folder.
    desktop::theme::replace(Default::default(), None);
    // The Desktop switch opens its first section; a chip opens its own.
    segment("desktop").emit_clicked();
    assert_eq!(stack.visible_child_name().as_deref(), Some("theme"));
    let chip = |name: &str| {
        chips
            .iter()
            .find(|c| c.widget_name() == name)
            .unwrap()
            .clone()
    };
    chip("launcher").emit_clicked();
    assert_eq!(stack.visible_child_name().as_deref(), Some("launcher"));
    let page = test_support::descendants(stack.visible_child().unwrap().upcast_ref());
    assert!(page.iter().any(|w| w.widget_name() == "tool-fuzzel"));
    assert!(page.iter().any(|w| w.widget_name() == "launcher-preview"));
    let grid = page
        .iter()
        .find(|w| w.widget_name() == "launcher-design-grid")
        .and_then(|w| w.clone().downcast::<gtk::ToggleButton>().ok())
        .unwrap();
    grid.set_active(true);
    grid.emit_clicked();
    assert_eq!(
        desktop::theme::with(|c| c.design.parts["launcher"].design.clone()).as_deref(),
        Some("grid")
    );
    desktop::theme::with(|c| c.design.parts.remove("launcher"));
    chip("notifications").emit_clicked();
    let page = test_support::descendants(stack.visible_child().unwrap().upcast_ref());
    assert!(page
        .iter()
        .any(|w| w.widget_name() == "notifications-preview"));
    assert!(page
        .iter()
        .any(|w| w.widget_name() == "notifications-design-banner"));
    chip("wallpaper").emit_clicked();
    let page = test_support::descendants(stack.visible_child().unwrap().upcast_ref());
    assert!(page.iter().any(|w| w.widget_name() == "wallpaper-preview"));
    assert!(page.iter().any(|w| w.widget_name() == "tool-awww"));
    chip("power").emit_clicked();
    let page = test_support::descendants(stack.visible_child().unwrap().upcast_ref());
    assert!(page.iter().any(|w| w.widget_name() == "power-preview"));
    assert!(page
        .iter()
        .any(|w| w.widget_name() == "power-button-shutdown"));
    chip("launcher").emit_clicked();
    desktop::theme::save_now();
    // Back to Hyprland, then Desktop again remembers Launcher.
    segment("hyprland").emit_clicked();
    assert_eq!(stack.visible_child_name().as_deref(), Some("overview"));
    segment("desktop").emit_clicked();
    assert_eq!(stack.visible_child_name().as_deref(), Some("launcher"));
    stack.set_visible_child_name("layout");
    assert!(
        chip("layout").is_active() && segment("hyprland").is_active(),
        "the chips follow the stack"
    );
    stack.set_visible_child_name("overview");

    let dir = test_support::TempDir::new("bar");
    // Theme: a palette replaces the colours; the bar follows unless it overrides.
    let design_path = dir.path().join("test.hyedesign");
    desktop::theme::replace(Default::default(), Some(design_path.clone()));
    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    desktop::show(&host, desktop::section("theme").unwrap());
    let named = |host: &gtk::Box, name: &str| {
        test_support::descendants(host.upcast_ref())
            .into_iter()
            .find(|w| w.widget_name() == name)
            .unwrap_or_else(|| panic!("{name}"))
    };
    let _ = named(&host, "theme-preview");
    let _ = named(&host, "theme-memory-total");
    // No part has a design yet: Apply All writes nothing.
    named(&host, "theme-apply-all")
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    named(&host, "palette-ember")
        .downcast::<gtk::ToggleButton>()
        .unwrap()
        .emit_clicked();
    let ember = desktop::theme::palette("ember").unwrap();
    assert!(desktop::theme::with(|c| ember.matches(&c.design.theme)));
    desktop::theme::save_now();
    assert!(desktop::theme::load(&design_path).is_ok_and(|d| ember.matches(&d.theme)));
    named(&host, "token-radius")
        .downcast::<adw::SpinRow>()
        .unwrap()
        .set_value(3.);
    assert_eq!(desktop::theme::resolved("bar").radius, 3);
    std::fs::create_dir_all(dir.path().join("waybar")).unwrap();
    let file = dir.path().join("waybar").join("config");
    std::fs::write(
        &file,
        "// mine\n{ \"modules-center\": [\"clock\"], \"custom/x\": { \"exec\": \"date\" }, }\n",
    )
    .unwrap();
    let previous = std::env::var_os("XDG_CONFIG_HOME");
    // SAFETY: the GUI test runs on one thread and restores the variable below.
    unsafe { std::env::set_var("XDG_CONFIG_HOME", dir.path()) };
    // Opening the Desktop group above already read the real Waybar files.
    desktop::forget_bar();
    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    desktop::show(&host, desktop::section("bar").unwrap());
    match previous {
        // SAFETY: as above.
        Some(v) => unsafe { std::env::set_var("XDG_CONFIG_HOME", v) },
        None => unsafe { std::env::remove_var("XDG_CONFIG_HOME") },
    }
    let widgets = test_support::descendants(host.upcast_ref());
    assert!(widgets.iter().any(|w| w.widget_name() == "bar-preview"));
    let clock = widgets
        .iter()
        .filter_map(|w| w.clone().downcast::<adw::ActionRow>().ok())
        .find(|r| r.title() == "Clock")
        .expect("clock row");
    let later = test_support::descendants(clock.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.icon_name().as_deref() == Some("go-next-symbolic"))
        .unwrap();
    // The last module of a section can't move further: the arrows never
    // carry it into another section.
    assert!(!later.is_sensitive());
    let section = test_support::descendants(clock.upcast_ref())
        .into_iter()
        .find(|w| w.widget_name() == "bar-zone-clock")
        .and_then(|w| w.downcast::<gtk::DropDown>().ok())
        .expect("section picker");
    section.set_selected(2);
    // The rebuild runs once the dropdown's signal has finished.
    while gtk::glib::MainContext::default().iteration(false) {}
    let right = test_support::descendants(host.upcast_ref())
        .into_iter()
        .find(|w| w.widget_name() == "modules-right")
        .unwrap();
    assert!(
        test_support::descendants(&right)
            .iter()
            .filter_map(|w| w.clone().downcast::<adw::ActionRow>().ok())
            .any(|r| r.title() == "Clock"),
        "clock moved to the right zone"
    );
    let text = desktop::bar_text().unwrap();
    assert!(
        text.contains("custom/x") && text.contains("\"modules-right\""),
        "{text}"
    );
    // The bar's Look rows override the theme for the bar only, and reset back.
    let radius = test_support::descendants(host.upcast_ref())
        .into_iter()
        .find(|w| w.widget_name() == "token-radius")
        .and_then(|w| w.downcast::<adw::SpinRow>().ok())
        .unwrap();
    assert_eq!(radius.subtitle().as_deref(), Some("From theme"));
    radius.set_value(12.);
    assert_eq!(desktop::theme::resolved("bar").radius, 12);
    assert_eq!(desktop::theme::resolved("launcher").radius, 3);
    assert_eq!(radius.subtitle().as_deref(), Some("Changed for this part"));
    let reset = test_support::descendants(radius.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.icon_name().as_deref() == Some("edit-undo-symbolic"))
        .unwrap();
    reset.emit_clicked();
    assert_eq!(radius.value(), 3.);
    assert_eq!(desktop::theme::resolved("bar").radius, 3);
    assert!(!reset.is_visible());
    // Quickshell is the default program; its layout is kept in the design file.
    assert!(widgets.iter().any(|w| w.widget_name() == "bar-program"));
    let layout = desktop::theme::with(|c| c.design.parts["bar"].options.get("layout").cloned());
    assert!(
        layout.is_some_and(|l| l["modules-right"]
            .as_array()
            .is_some_and(|m| m.iter().any(|x| x == "clock"))),
        "the moved clock is stored"
    );
    // A design card sets the design and its layout.
    let pills = test_support::descendants(host.upcast_ref())
        .into_iter()
        .find(|w| w.widget_name() == "bar-design-vertical")
        .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
        .unwrap();
    pills.set_active(true);
    pills.emit_clicked();
    assert_eq!(
        desktop::theme::with(|c| c.design.parts["bar"].design.clone()).as_deref(),
        Some("vertical")
    );
    assert!(desktop::bar_text()
        .unwrap()
        .contains("\"position\": \"left\""));
    desktop::forget_bar();
    desktop::theme::save_now();
    desktop::test_custom(window);
    desktop::theme::forget();
    setup::window::test_window(window);
}
/// Lock Screen: a switch edits hyprlock.conf in memory; Save writes it with a backup.
#[cfg(test)]
fn test_lockscreen(window: &adw::ApplicationWindow) {
    let dir = test_support::TempDir::new("lock");
    std::fs::create_dir_all(dir.path().join("hypr")).unwrap();
    let file = dir.path().join("hypr").join("hyprlock.conf");
    std::fs::write(&file, hyprlock::EXAMPLE).unwrap();
    let previous = std::env::var_os("XDG_CONFIG_HOME");
    // SAFETY: the GUI test runs on one thread and restores the variable below.
    unsafe { std::env::set_var("XDG_CONFIG_HOME", dir.path()) };
    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let session: lockscreen::Shared = std::rc::Rc::new(std::cell::RefCell::new(None));
    lockscreen::show(&host, &session, window);
    match previous {
        // SAFETY: as above.
        Some(v) => unsafe { std::env::set_var("XDG_CONFIG_HOME", v) },
        None => unsafe { std::env::remove_var("XDG_CONFIG_HOME") },
    }
    let widgets = test_support::descendants(host.upcast_ref());
    let hide = widgets
        .iter()
        .filter_map(|w| w.clone().downcast::<adw::SwitchRow>().ok())
        .find(|r| r.title() == "Hide Cursor")
        .expect("hide cursor row");
    let save = widgets
        .iter()
        .filter_map(|w| w.clone().downcast::<gtk::Button>().ok())
        .find(|b| b.label().as_deref() == Some("Save"))
        .unwrap();
    assert!(!save.is_sensitive());
    hide.set_active(true);
    assert!(save.is_sensitive());
    save.emit_clicked();
    assert!(!save.is_sensitive());
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(saved.contains("hide_cursor = true"), "{saved}");
    assert_eq!(
        saved.lines().count(),
        hyprlock::EXAMPLE.lines().count(),
        "only the edited line changes"
    );
    assert_eq!(
        std::fs::read_dir(file.parent().unwrap())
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
    // A design replaces the config in memory; Match Theme recolours it.
    let named = |name: &str| {
        test_support::descendants(host.upcast_ref())
            .into_iter()
            .find(|w| w.widget_name() == name)
            .unwrap_or_else(|| panic!("{name}"))
    };
    named("lock-design-split")
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    let text = || session.borrow().as_ref().unwrap().doc.text();
    assert!(
        text().contains("halign = right") && text().contains("$TIME"),
        "{}",
        text()
    );
    named("lock-match-theme")
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    let accent = desktop::theme::resolved("lock").accent;
    assert!(
        text().contains(&format!("check_color = rgba({}ff)", &accent[1..])),
        "{}",
        text()
    );
    // Idle: steps edit hypridle.conf in memory and enable its Save.
    let lock_row = named("idle-lock").downcast::<adw::SpinRow>().unwrap();
    assert_eq!(
        lock_row.value(),
        5.,
        "a new config starts at hypridle's example times"
    );
    lock_row.set_value(0.);
    assert_eq!(lock_row.subtitle().as_deref(), Some("Off"));
    assert!(named("idle-save").is_sensitive());
    desktop::idle::forget();
}
/// The home card offers Start From Scratch, Make It My Config while
/// designing from scratch, and Restore / Delete Backup once there is one.
#[cfg(test)]
fn test_scratch_home() {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let named = |name: &str| {
        test_support::descendants(panel.upcast_ref())
            .into_iter()
            .find(|w| w.widget_name() == name)
    };
    let labels = || -> Vec<String> {
        test_support::descendants(panel.upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .filter_map(|b| b.label().map(|l| l.to_string()))
            .collect()
    };
    theme::home(&panel, &theme::Overview::default());
    assert!(
        named("home-setup").is_some(),
        "the guided setup comes first"
    );
    assert!(
        named("home-start-scratch").is_none(),
        "Design From Scratch is in the menu"
    );
    assert!(named("home-old-backup").is_none());
    assert!(labels().contains(&"Import…".to_string()));
    theme::home(
        &panel,
        &theme::Overview {
            found: Some("~/.config/hypr/hyprland.lua".into()),
            ..Default::default()
        },
    );
    assert!(
        labels().contains(&"Open".to_string()),
        "a found config opens in one click"
    );
    theme::home(
        &panel,
        &theme::Overview {
            source: Some("~/.config/hypr/hyprland-editor-scratch.lua".into()),
            backup: Some("/b/2026-12-03-1200".into()),
            ..Default::default()
        },
    );
    assert!(named("home-start-scratch").is_none());
    assert!(labels().contains(&"Make It My Config…".to_string()));
    assert!(named("home-old-backup").is_some());
    assert!(labels().contains(&"Delete Backup…".to_string()));
}
/// Grouped pages: rows change the draft at once and reset removes the override.
#[cfg(test)]
fn test_pages() {
    // The bar's start command lands in the draft once, with undo.
    {
        let state = initial_state();
        add_start_command(&state, "quickshell -p /q").unwrap();
        assert!(
            add_start_command(&state, "quickshell -p /q").is_err(),
            "not twice"
        );
        let s = state.borrow();
        let entries = &s.session[&s.draft.version].entries;
        assert!(matches!(
            entries.last(),
            Some(hyprland_editor_core::session::Entry::Command { command, trigger: hyprland_editor_core::session::Trigger::Start }) if command == "quickshell -p /q"
        ));
    }
    let state = initial_state();
    let status = gtk::Label::new(None);
    for (name, _, _, groups) in pages::PAGES {
        let page = pages::build(&state, &status, name, groups);
        let rows = test_support::descendants(page.upcast_ref())
            .into_iter()
            .filter(|w| w.is::<adw::PreferencesRow>())
            .count();
        assert!(
            rows >= if name == "animations" { 3 } else { 10 },
            "{name}: {rows} rows"
        );
    }
    let (name, _, _, groups) = pages::PAGES[0];
    let page = pages::build(&state, &status, name, groups);
    let widgets = test_support::descendants(page.upcast_ref());
    let border = widgets
        .iter()
        .find(|w| w.widget_name() == "general:border_size")
        .and_then(|w| w.clone().downcast::<adw::SpinRow>().ok())
        .expect("border size row");
    border.set_value(4.);
    assert_eq!(
        state.borrow().draft.values.get("general:border_size"),
        Some(&Value::Int(4))
    );
    let reset = test_support::descendants(border.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.icon_name().as_deref() == Some("edit-undo-symbolic"))
        .expect("reset button");
    assert!(reset.is_visible());
    reset.emit_clicked();
    assert!(!state
        .borrow()
        .draft
        .values
        .contains_key("general:border_size"));
    assert!(!reset.is_visible());
    let (name, _, _, groups) = pages::PAGES[2];
    let page = pages::build(&state, &status, name, groups);
    let layout = test_support::descendants(page.upcast_ref())
        .into_iter()
        .find(|w| w.widget_name() == "general:layout")
        .and_then(|w| w.downcast::<adw::ComboRow>().ok())
        .expect("layout row");
    layout.set_selected(1);
    assert_eq!(
        state.borrow().draft.values.get("general:layout"),
        Some(&Value::String("master".into()))
    );
}
/// Your Shortcuts: Disable, Restore and Replace… on binds read from Hyprland.
#[cfg(test)]
fn test_live_binds(window: &adw::ApplicationWindow) {
    use hyprland_editor_discovery::LiveBind;
    let state = initial_state();
    let status = gtk::Label::new(None);
    let bind = |keys: &str, description: Option<&str>| LiveBind {
        keys: keys.into(),
        submap: String::new(),
        description: description.map(str::to_owned),
        action: "Lua function".into(),
        flags: vec![],
    };
    let live = vec![
        bind("SUPER + Q", Some("Terminal")),
        bind("SUPER + E", None),
        bind("SUPER + SHIFT + S", Some("Screenshot")),
    ];
    // A config edited directly: the list is read-only and points to Edit Bindings.
    let plain = live_binds::show(window, &state, &status, Some(live.clone()));
    let labels: Vec<String> = test_support::descendants(plain.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .filter(|b| b.is_visible())
        .filter_map(|b| b.label().map(|l| l.to_string()))
        .collect();
    assert!(labels.contains(&"Edit Bindings…".to_string()), "{labels:?}");
    assert!(
        !labels
            .iter()
            .any(|l| l == "Disable" || l == "Replace…" || l == "Add Shortcut…"),
        "{labels:?}"
    );
    plain.destroy();
    // Overrides mode: the edited source is hyprland-editor.lua.
    let dir = test_support::TempDir::new("shortcuts");
    let file = dir.path().join("hyprland-editor.lua");
    std::fs::write(&file, "-- overrides\n").unwrap();
    let origin = hyprland_editor_core::storage::read_source(&file)
        .unwrap()
        .identity;
    state
        .borrow_mut()
        .source_origins
        .insert(BASELINE.into(), origin);
    let win = live_binds::show(window, &state, &status, Some(live));
    let settle = || {
        let context = gtk::glib::MainContext::default();
        for _ in 0..10 {
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let buttons = |root: &gtk::Widget, label: &str| -> Vec<gtk::Button> {
        test_support::descendants(root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .filter(|b| b.label().as_deref() == Some(label))
            .collect()
    };
    let unbinds = |state: &Shared| {
        state.borrow().bindings.get(BASELINE).map_or(vec![], |b| {
            b.unbinds.iter().map(|c| c.text()).collect::<Vec<_>>()
        })
    };
    settle();
    assert_eq!(buttons(win.upcast_ref(), "Disable").len(), 3);
    buttons(win.upcast_ref(), "Disable")[0].emit_clicked();
    settle();
    assert_eq!(unbinds(&state), ["SUPER + Q"]);
    // Both the change row and the config row offer Restore.
    assert_eq!(buttons(win.upcast_ref(), "Restore").len(), 2);
    test_support::capture(&win, "your-shortcuts.png");
    buttons(win.upcast_ref(), "Restore")[0].emit_clicked();
    settle();
    assert!(unbinds(&state).is_empty());
    // Replace SUPER + E (the second config row) with "Do Nothing".
    buttons(win.upcast_ref(), "Replace…")[1].emit_clicked();
    settle();
    let dialog = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| w.title().as_deref() == Some("Replace Shortcut"))
        .expect("replace dialog");
    let kind = test_support::descendants(dialog.upcast_ref())
        .into_iter()
        .find_map(|w| w.downcast::<gtk::DropDown>().ok())
        .expect("action kind");
    let names = kind.model().and_downcast::<gtk::StringList>().unwrap();
    let no_op = (0..names.n_items())
        .find(|i| names.string(*i).as_deref() == Some("Do Nothing"))
        .unwrap();
    kind.set_selected(no_op);
    settle();
    buttons(dialog.upcast_ref(), "Save Shortcut")[0].emit_clicked();
    settle();
    assert_eq!(unbinds(&state), ["SUPER + E"]);
    let binds = state.borrow().bindings[BASELINE].binds.clone();
    assert_eq!(binds.len(), 1);
    assert_eq!(binds[0].chord.text(), "SUPER + E");
    assert!(dialog.root().is_none() || !dialog.is_visible());
    win.destroy();
}
/// Every previewed setting shows a drawn preview in its detail panel.
#[cfg(test)]
fn test_settings_previews(window: &adw::ApplicationWindow) {
    let state = initial_state();
    state
        .borrow_mut()
        .draft
        .values
        .insert("general:border_size".into(), Value::Int(6));
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let host = adw::Window::builder()
        .transient_for(window)
        .default_width(640)
        .default_height(900)
        .content(&gtk::ScrolledWindow::builder().child(&panel).build())
        .build();
    host.present();
    let status = gtk::Label::new(None);
    let catalogue = state.borrow().catalogue.clone();
    for id in settings_preview::COVERED {
        let setting = catalogue
            .iter()
            .find(|s| s.version == BASELINE && s.id == id)
            .unwrap_or_else(|| panic!("{id} missing"));
        detail(&state, &panel, setting, &status);
        let context = gtk::glib::MainContext::default();
        for _ in 0..5 {
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let area = test_support::descendants(panel.upcast_ref())
            .into_iter()
            .find_map(|w| w.downcast::<gtk::DrawingArea>().ok())
            .unwrap_or_else(|| panic!("{id}: no preview"));
        assert!(
            area.is_drawable() && area.width() > 100,
            "{id}: preview not drawn"
        );
        assert!(test_support::descendants(panel.upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .any(|b| b.label().as_deref() == Some("Try on Hyprland")));
        if ["general:layout", "master:orientation"].contains(&id) {
            let picker = test_support::descendants(panel.upcast_ref())
                .into_iter()
                .find_map(|w| w.downcast::<adw::ComboRow>().ok())
                .unwrap_or_else(|| panic!("{id}: no choice row"));
            assert!(picker.model().unwrap().n_items() >= 4, "{id}");
        }
    }
    let border = catalogue
        .iter()
        .find(|s| s.version == BASELINE && s.id == "general:border_size")
        .unwrap();
    let (native, lua) = live_payload(&state.borrow(), border, Value::Int(6)).unwrap();
    assert!(
        !native && lua.contains("border_size") && lua.contains('6'),
        "{lua}"
    );
    test_support::capture(&host, "settings-preview-border_size.png");
    host.destroy();
    // A new floating window rule shows its effect in What Changes.
    use hyprland_editor_core::rule::{Effect, EffectValue, Kind, Rule};
    let mut rule = Rule::new("float-pavucontrol", Kind::Window);
    rule.effects = vec![Effect {
        key: "float".into(),
        value: EffectValue::Literal(Value::Bool(true)),
    }];
    state.borrow_mut().rules.insert(BASELINE.into(), vec![rule]);
    let (_, before, after) = changes::rule_preview(&state.borrow()).expect("a rule preview");
    assert_ne!(before, after);
    // A workspace rule that drops decoration shows its effect too.
    let mut workspace = hyprland_editor_core::workspace_rule::Rule::new("bare-two");
    workspace.selector = "2".into();
    workspace
        .fields
        .insert("decorate".into(), Value::Bool(false));
    state
        .borrow_mut()
        .workspace_rules
        .insert(BASELINE.into(), vec![workspace]);
    let (selector, before, after) =
        changes::workspace_preview(&state.borrow()).expect("a workspace preview");
    assert_eq!(selector, "2");
    assert_ne!(before, after);
    let changes = changes::show(window, &state, &status, None);
    assert_eq!(
        test_support::descendants(changes.upcast_ref())
            .into_iter()
            .filter(|w| w.is::<gtk::DrawingArea>())
            .count(),
        2,
        "a window rule and a workspace rule preview"
    );
    changes.destroy();
}
fn initial_state() -> Shared {
    Rc::new(RefCell::new(State {
        main_status: gtk::glib::WeakRef::new(),
        home: gtk::glib::WeakRef::new(),
        catalogue: catalogue(),
        draft: Draft::new(BASELINE),
        undo: history::History::default(),
        drafts: BTreeMap::new(),
        visible: vec![],
        category: None,
        sources: BTreeMap::new(),
        legacy_sources: BTreeMap::new(),
        saved_legacy_sources: BTreeMap::new(),
        legacy_include_files: None,
        saved_legacy_include_files: None,
        source_origins: BTreeMap::new(),
        source_graphs: BTreeMap::new(),
        saved_source_graphs: BTreeMap::new(),
        saved_source_origins: BTreeMap::new(),
        active: None,
        generation: 0,
        saved: BTreeMap::new(),
        monitors: BTreeMap::new(),
        saved_monitors: BTreeMap::new(),
        devices: BTreeMap::new(),
        saved_devices: BTreeMap::new(),
        bindings: BTreeMap::new(),
        saved_bindings: BTreeMap::new(),
        gestures: BTreeMap::new(),
        saved_gestures: BTreeMap::new(),
        session: BTreeMap::new(),
        saved_session: BTreeMap::new(),
        animations: BTreeMap::new(),
        saved_animations: BTreeMap::new(),
        rules: BTreeMap::new(),
        saved_rules: BTreeMap::new(),
        workspace_rules: BTreeMap::new(),
        saved_workspace_rules: BTreeMap::new(),
        imported: BTreeMap::new(),
    }))
}
fn build(app: &adw::Application) -> adw::ApplicationWindow {
    // A selectable label that takes initial focus would otherwise show all of
    // its text selected when a window opens.
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_label_select_on_focus(false);
    }
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Hyprland Editor")
        .default_width(1100)
        .default_height(760)
        .build();
    let state = initial_state();
    let open = gtk::Button::builder()
        .icon_name("document-open-symbolic")
        .tooltip_text("Import Configuration (Ctrl+O)")
        .build();
    let save = gtk::Button::with_label("Save Draft");
    save.set_tooltip_text(Some(
        "Save a new backup in the editor's state folder (Ctrl+S)",
    ));
    let save_as = gtk::Button::with_label("Save Project As…");
    let review = gtk::Button::with_label("Review Draft");
    review.set_tooltip_text(Some("Review and Export Draft (Ctrl+Return)"));
    let review_child = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    review_child.append(&gtk::Image::from_icon_name("document-properties-symbolic"));
    let review_label = gtk::Label::new(Some("Review Draft"));
    review_child.append(&review_label);
    review.update_property(&[gtk::accessible::Property::Label("Review Draft")]);
    review.set_child(Some(&review_child));
    let undo = gtk::Button::with_label("Undo");
    let coverage = gtk::Button::with_label("Feature Coverage");
    undo.set_sensitive(false);
    review.set_sensitive(false);
    let version = gtk::DropDown::from_strings(&["Hyprland 0.56.2", "Development Snapshot"]);
    version.set_widget_name("compatibility-version");
    let search = gtk::SearchEntry::builder()
        .placeholder_text("Search settings")
        .build();
    search.set_widget_name("settings-search");
    let mut categories: Vec<String> = state
        .borrow()
        .catalogue
        .iter()
        .map(|s| s.id.split(':').next().unwrap().into())
        .collect();
    categories.sort_by_key(|c| presentation::category_name(c));
    categories.dedup();
    let mut names = vec!["All Settings".into()];
    names.extend(categories.iter().map(|c| presentation::category_name(c)));
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let category = gtk::DropDown::from_strings(&refs);
    category.set_widget_name("category-filter");
    category.set_tooltip_text(Some("Filter by Category"));
    let sidebar_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let filters = gtk::Box::new(gtk::Orientation::Vertical, 8);
    filters.set_margin_start(12);
    filters.set_margin_end(12);
    filters.set_margin_top(8);
    filters.set_margin_bottom(12);
    filters.append(&search);
    filters.append(&category);
    sidebar_box.append(&filters);
    let model = gtk::StringList::new(&[]);
    let selection = gtk::SingleSelection::new(Some(model.clone()));
    selection.set_autoselect(false);
    selection.set_can_unselect(true);
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().unwrap();
        let row = gtk::Box::new(gtk::Orientation::Vertical, 4);
        row.set_margin_top(10);
        row.set_margin_bottom(10);
        row.set_margin_start(16);
        row.set_margin_end(16);
        let name = gtk::Label::builder()
            .xalign(0.)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        let context = gtk::Label::builder()
            .xalign(0.)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        context.add_css_class("caption");
        context.add_css_class("dim-label");
        row.append(&name);
        row.append(&context);
        item.set_child(Some(&row));
    });
    factory.connect_bind(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().unwrap();
        let id = item
            .item()
            .and_downcast::<gtk::StringObject>()
            .unwrap()
            .string();
        let row = item.child().and_downcast::<gtk::Box>().unwrap();
        let first = row.first_child().and_downcast::<gtk::Label>().unwrap();
        first.set_text(&human_name(&id));
        first.set_tooltip_text(Some(&human_name(&id)));
        first
            .next_sibling()
            .and_downcast::<gtk::Label>()
            .unwrap()
            .set_text(&presentation::context(&id));
    });
    let list = gtk::ListView::new(Some(selection.clone()), Some(factory));
    list.add_css_class("navigation-sidebar");
    // Not single-click activate: in GTK that also selects rows on hover, which
    // opened settings just by moving the pointer over the sidebar.
    let list_scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    let no_results = label("No matching settings. Try another search or category.");
    no_results.set_margin_start(16);
    no_results.set_margin_end(16);
    no_results.set_margin_top(16);
    no_results.add_css_class("dim-label");
    sidebar_box.append(&no_results);
    let empty_label = no_results.downgrade();
    model.connect_items_changed(move |model, _, _, _| {
        if let Some(label) = empty_label.upgrade() {
            label.set_visible(model.n_items() == 0);
        }
    });
    sidebar_box.append(&list_scroll);
    let scope = gtk::Label::builder()
        .label("Hyprland 0.56.2, draft")
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    scope.add_css_class("caption");
    scope.add_css_class("dim-label");
    sidebar_box.append(&scope);
    // All Settings: the full catalogue as a searchable list beside the
    // selected setting's details. The inner header only shows Back when narrow.
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let header = adw::HeaderBar::builder()
        .show_start_title_buttons(false)
        .show_end_title_buttons(false)
        .visible(false)
        .build();
    content.append(&header);
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 24);
    panel.set_margin_start(24);
    panel.set_margin_end(24);
    panel.set_margin_top(24);
    panel.set_margin_bottom(24);
    presentation::empty(
        &panel,
        "Choose a Setting",
        "Search or pick a section on the left. Common settings are grouped on the Appearance, Layout and Input pages.",
    );
    let clamp = adw::Clamp::builder()
        .child(&panel)
        .maximum_size(760)
        .tightening_threshold(500)
        .build();
    let detail_scroll = gtk::ScrolledWindow::builder()
        .child(&clamp)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    content.append(&detail_scroll);
    let status = gtk::Label::builder()
        .xalign(0.)
        .margin_start(18)
        .margin_end(18)
        .margin_top(8)
        .margin_bottom(8)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    status.add_css_class("caption");
    state.borrow_mut().main_status = status.downgrade();
    status.add_css_class("dim-label");
    let sidebar_page = adw::NavigationPage::new(&sidebar_box, "All Settings");
    let content_page = adw::NavigationPage::new(&content, "Setting");
    let split = adw::NavigationSplitView::builder()
        .sidebar(&sidebar_page)
        .content(&content_page)
        .min_sidebar_width(240.)
        .max_sidebar_width(300.)
        .sidebar_width_fraction(0.3)
        .show_content(false)
        .build();

    // Top-level pages, switched from the header.
    let stack = adw::ViewStack::new();
    let home_box = gtk::Box::new(gtk::Orientation::Vertical, 24);
    home_box.set_margin_start(24);
    home_box.set_margin_end(24);
    home_box.set_margin_top(24);
    home_box.set_margin_bottom(24);
    state.borrow_mut().home = home_box.downgrade();
    theme::home(&home_box, &overview(&state.borrow()));
    let home_scroll = gtk::ScrolledWindow::builder()
        .child(
            &adw::Clamp::builder()
                .child(&home_box)
                .maximum_size(760)
                .build(),
        )
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    stack.add_titled_with_icon(
        &home_scroll,
        Some("overview"),
        "Overview",
        "go-home-symbolic",
    );
    // Grouped pages are rebuilt when shown after the draft changed elsewhere.
    let built = std::rc::Rc::new(std::cell::RefCell::new(BTreeMap::<&'static str, u64>::new()));
    for (name, title, icon, _) in pages::PAGES {
        let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
        host.set_widget_name(&format!("page-{name}"));
        stack.add_titled_with_icon(&host, Some(name), title, icon);
    }
    // Lock Screen: hyprlock.conf, its own file, edited and saved on its page.
    let lock_host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let lock_session: lockscreen::Shared = std::rc::Rc::new(std::cell::RefCell::new(None));
    // Desktop sections: the programs around Hyprland. Lock & Idle is the lock
    // screen page; the others are rebuilt when shown so install status is fresh.
    for section in &desktop::SECTIONS {
        let child = if section.name == "lockscreen" {
            lock_host.clone()
        } else {
            gtk::Box::new(gtk::Orientation::Vertical, 0)
        };
        stack.add_titled_with_icon(&child, Some(section.name), section.title, section.icon);
    }
    // All Settings is reached by search, not a tab: the header's search
    // toggle swaps the pages for the full list.
    let outer = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .build();
    outer.add_named(&stack, Some("pages"));
    outer.add_named(&split, Some("all"));
    let all_toggle = gtk::ToggleButton::builder()
        .icon_name("system-search-symbolic")
        .tooltip_text("All Settings: search every setting (Ctrl+F)")
        .build();
    {
        let outer = outer.downgrade();
        all_toggle.connect_toggled(move |t| {
            if let Some(outer) = outer.upgrade() {
                outer.set_visible_child_name(if t.is_active() { "all" } else { "pages" });
            }
        });
    }
    {
        let (state, status, built) = (state.clone(), status.clone(), built.clone());
        let (lock_host, lock_session, lock_window) =
            (lock_host.clone(), lock_session.clone(), window.downgrade());
        let all_off = all_toggle.downgrade();
        stack.connect_visible_child_name_notify(move |stack| {
            if let Some(t) = all_off.upgrade() {
                t.set_active(false);
            }
            let Some(name) = stack.visible_child_name() else {
                return;
            };
            if name == "overview" {
                refresh_home(&state);
            }
            if name == "lockscreen" {
                if let Some(window) = lock_window.upgrade() {
                    lockscreen::show(&lock_host, &lock_session, &window);
                }
                return;
            }
            if let Some(section) = desktop::section(&name) {
                if let Some(host) = stack.visible_child().and_downcast::<gtk::Box>() {
                    desktop::show(&host, section);
                }
                return;
            }
            let Some((key, _, _, groups)) = pages::PAGES.iter().find(|p| p.0 == name.as_str())
            else {
                return;
            };
            let generation = state.borrow().generation;
            if built.borrow().get(key) == Some(&generation) {
                return;
            }
            let Some(host) = stack.visible_child().and_downcast::<gtk::Box>() else {
                return;
            };
            while let Some(child) = host.first_child() {
                host.remove(&child);
            }
            let page = pages::build(&state, &status, key, groups);
            page.set_vexpand(true);
            host.append(&page);
            built.borrow_mut().insert(key, state.borrow().generation);
        });
    }
    // Sections: under the header, a Hyprland | Desktop switch and the chosen
    // group's sections as chips.
    // Desktop pages add startup commands (the bar) to the Hyprland draft.
    {
        let (state, status) = (Rc::downgrade(&state), status.downgrade());
        desktop::set_start_hook(Rc::new(move |command| {
            let (Some(state), Some(status)) = (state.upgrade(), status.upgrade()) else {
                return Err("The Hyprland draft is not open".into());
            };
            add_start_command(&state, command)?;
            summary(&state, &status);
            Ok(())
        }));
    }
    let (nav, chip_bar) = navigation(&stack, &all_toggle);
    {
        let nav = nav.clone();
        stack.connect_visible_child_name_notify(move |stack| {
            if let Some(name) = stack.visible_child_name() {
                select_section(&nav, &name);
            }
        });
    }
    let window_title = adw::WindowTitle::new("Hyprland Editor", "");
    let top = adw::HeaderBar::builder()
        .title_widget(&window_title)
        .build();
    top.pack_start(&open);
    top.pack_start(&all_toggle);
    let root = adw::ToolbarView::new();
    root.add_top_bar(&top);
    root.add_top_bar(&chip_bar);
    root.set_content(Some(&outer));
    root.add_bottom_bar(&status);
    let menu = presentation::menu_model();
    let menu_button = presentation::menu_button(&menu);
    top.pack_end(&menu_button);
    let breakpoint =
        adw::Breakpoint::new(adw::BreakpointCondition::parse("max-width: 1150sp").unwrap());
    breakpoint.add_setters(&[(&split, "collapsed", true)]);
    breakpoint.add_setters(&[(&header, "visible", true)]);
    breakpoint.add_setters(&[(&review_label, "visible", false)]);
    breakpoint.add_setters(&[(&window_title, "visible", false)]);
    window.add_breakpoint(breakpoint.clone());
    window.set_size_request(360, 480);
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&root));
    window.set_content(Some(&toasts));
    // Try the whole draft live, and go back to the config on disk.
    let try_live = gtk::Button::builder()
        .icon_name("media-playback-start-symbolic")
        .tooltip_text(
            "Try on Hyprland: apply the whole draft to your running Hyprland (files untouched)",
        )
        .build();
    // Header: Live (changes go to the running Hyprland as you make them;
    // off reloads your config) and Apply (write the draft into your config).
    let live = gtk::ToggleButton::builder()
        .label("Live")
        .tooltip_text("Live: try changes on your running Hyprland as you make them. Turn off to go back to your config. Files are not changed.")
        .build();
    let apply = gtk::Button::builder()
        .label("Apply")
        .tooltip_text("Write the draft into your config file (backed up first) and reload Hyprland")
        .build();
    apply.add_css_class("suggested-action");
    top.pack_end(&apply);
    top.pack_end(&live);
    breakpoint.add_setters(&[(&live, "visible", false)]);
    // Live and Apply act on the Hyprland draft: hidden on Desktop sections,
    // which have their own Try and Apply.
    {
        let (live, apply) = (live.downgrade(), apply.downgrade());
        stack.connect_visible_child_name_notify(move |stack| {
            let hyprland = stack
                .visible_child_name()
                .is_none_or(|n| desktop::section(&n).is_none());
            for button in [
                live.upgrade().map(|b| b.upcast::<gtk::Widget>()),
                apply.upgrade().map(|b| b.upcast()),
            ]
            .into_iter()
            .flatten()
            {
                button.set_visible(hyprland);
            }
        });
    }
    {
        let (t, tl) = (toasts.clone(), try_live.downgrade());
        live.connect_toggled(move |live| {
            pages::LIVE_FOLLOW.store(live.is_active(), std::sync::atomic::Ordering::Relaxed);
            if live.is_active() {
                if let Some(tl) = tl.upgrade() {
                    tl.emit_clicked();
                }
            } else {
                studio::revert_live(&t);
            }
        });
    }
    workflow::connect_apply(
        &apply, &window, &state, &status, &version, &selection, &panel,
    );
    presentation::bridge(&window, "try-live", &try_live);
    {
        let s = state.clone();
        let t = toasts.clone();
        try_live.connect_clicked(move |_| {
            type Job = Box<dyn FnOnce() -> Result<String, String> + Send>;
            let (job, held): (Job, Vec<&'static str>) = {
                let state = s.borrow();
                if state.legacy_sources.contains_key(&state.draft.version) {
                    let plan = live_native::plan(&state);
                    let catalogue = state.catalogue.clone();
                    let workspace = plan.workspace;
                    let job: Job = Box::new(move || {
                        let lines = live_native::keywords(&workspace, &catalogue)?;
                        if lines.is_empty() {
                            return Err("Nothing in this draft can be tried live yet".into());
                        }
                        hyprland_editor_discovery::live_keywords(&lines)
                    });
                    (job, plan.held)
                } else {
                    let lua = match state.export_lua() {
                        Ok(lua) if lua.trim().is_empty() => {
                            t.add_toast(adw::Toast::new(
                                "Your draft is empty — nothing to try yet",
                            ));
                            return;
                        }
                        Ok(lua) => lua,
                        Err(e) => {
                            t.add_toast(adw::Toast::new(&e));
                            return;
                        }
                    };
                    let job: Job = Box::new(move || hyprland_editor_discovery::live_eval(&lua));
                    (job, vec![])
                }
            };
            let t = t.clone();
            gtk::glib::spawn_future_local(async move {
                let result = gtk::gio::spawn_blocking(job)
                    .await
                    .unwrap_or_else(|_| Err("Live worker failed".into()));
                let toast = match result {
                    Ok(reply) => {
                        let mut text = if hyprland_editor_discovery::live_accepted(&reply) {
                            studio::LIVE_TRIAL.store(true, std::sync::atomic::Ordering::Relaxed);
                            "Draft applied to Hyprland (not saved to disk)".to_string()
                        } else {
                            format!("Hyprland: {}", reply.lines().next().unwrap_or_default())
                        };
                        if !held.is_empty() {
                            text.push_str(&format!(
                                ". Save to apply {}: trying them live would add duplicates",
                                held.join(", ")
                            ));
                        }
                        let toast = adw::Toast::new(&text);
                        toast.set_button_label(Some("Revert"));
                        toast.set_timeout(8);
                        let overlay = t.clone();
                        toast.connect_button_clicked(move |_| studio::revert_live(&overlay));
                        toast
                    }
                    Err(e) => adw::Toast::new(&e),
                };
                t.add_toast(toast);
            });
        });
    }
    let category_action =
        gtk::gio::SimpleAction::new("category", Some(gtk::glib::VariantTy::UINT32));
    {
        let c = category.downgrade();
        let nav = split.downgrade();
        let q = search.downgrade();
        let pages = all_toggle.downgrade();
        category_action.connect_activate(move |_, value| {
            let (Some(c), Some(value)) = (c.upgrade(), value.and_then(|v| v.get::<u32>())) else {
                return;
            };
            if let Some(pages) = pages.upgrade() {
                pages.set_active(true);
            }
            c.set_selected(value);
            if let Some(nav) = nav.upgrade() {
                nav.set_show_content(false);
            }
            if let Some(q) = q.upgrade() {
                q.grab_focus();
            }
        });
    }
    window.add_action(&category_action);
    let studio_action = gtk::gio::SimpleAction::new("animation-studio", None);
    {
        let (s, st, w) = (state.clone(), status.clone(), window.downgrade());
        studio_action.connect_activate(move |_, _| {
            if let Some(w) = w.upgrade() {
                studio::open(&w, &s, &st);
            }
        });
    }
    window.add_action(&studio_action);
    presentation::bind_feedback(&status, &state, &undo, &review, &scope);
    presentation::connect_compatibility(&window, &version);
    refill(&state, &model, &search, &version);
    summary(&state, &status);
    let s = state.clone();
    let m = model.clone();
    let q = search.downgrade();
    let v = version.downgrade();
    category.connect_selected_notify(move |category| {
        s.borrow_mut().category = if category.selected() == 0 {
            None
        } else {
            categories.get(category.selected() as usize - 1).cloned()
        };
        if let (Some(q), Some(v)) = (q.upgrade(), v.upgrade()) {
            refill(&s, &m, &q, &v);
        }
    });
    let s = state.clone();
    let p = panel.clone();
    let st = status.clone();
    let nav = split.downgrade();
    let pages = all_toggle.downgrade();
    selection.connect_selected_notify(move |selection| {
        let setting = s
            .borrow()
            .visible
            .get(selection.selected() as usize)
            .cloned();
        if let Some(setting) = setting {
            detail(&s, &p, &setting, &st);
            if let Some(pages) = pages.upgrade() {
                pages.set_active(true);
            }
            if let Some(nav) = nav.upgrade() {
                nav.set_show_content(true);
            }
        } else if s.borrow().visible.is_empty() {
            presentation::empty(
                &p,
                "No Matching Settings",
                "Try another search or category.",
            );
        } else {
            presentation::empty(
                &p,
                "Choose a Setting",
                "Search or pick a section on the left.",
            );
        }
    });
    // Reopening the selected row after Back must not depend on selection changing.
    let nav = split.downgrade();
    list.connect_activate(move |_, _| {
        if let Some(nav) = nav.upgrade() {
            nav.set_show_content(true);
        }
    });
    let click = gtk::GestureClick::new();
    let nav = split.downgrade();
    click.connect_released(move |_, _, _, _| {
        if let Some(nav) = nav.upgrade() {
            nav.set_show_content(true);
        }
    });
    list.add_controller(click);
    let s = state.clone();
    let m = model.clone();
    let v = version.downgrade();
    search.connect_search_changed(move |search| {
        if let Some(v) = v.upgrade() {
            refill(&s, &m, search, &v);
        }
    });
    let s = state.clone();
    let m = model.clone();
    let search_c = search.downgrade();
    let st = status.clone();
    let p = panel.clone();
    version.connect_selected_notify(move |v| {
        let name = if v.selected() == 0 {
            BASELINE
        } else {
            AUDITED_MAIN
        };
        if s.borrow().draft.version != name {
            let mut s = s.borrow_mut();
            let old = s.draft.clone();
            s.drafts.insert(old.version.clone(), old);
            s.draft = s
                .drafts
                .get(name)
                .cloned()
                .unwrap_or_else(|| Draft::new(name));
            s.undo.clear();
            s.generation += 1;
        }
        if let Some(search) = search_c.upgrade() {
            refill(&s, &m, &search, v);
        }
        let _ = &p;
        refresh_home(&s);
        summary(&s, &st);
    });
    let s = state.clone();
    let sel = selection.clone();
    let p = panel.clone();
    let st = status.clone();
    undo.connect_clicked(move |_| {
        let mut state = s.borrow_mut();
        state.undo_last();
        let spec = state.visible.get(sel.selected() as usize).cloned();
        drop(state);
        if let Some(spec) = spec {
            detail(&s, &p, &spec, &st);
        }
        summary(&s, &st);
    });
    workflow::connect_save(&save, &window, &state, &status);
    project_save::connect(&save_as, &window, &state, &status);
    let s = state.clone();
    let win = window.downgrade();
    review.connect_clicked(move |_|{
        let Some(win) = win.upgrade() else { return; };
        let state=s.borrow();let result=state.export_lua();match result{Ok(lua)=>{
            text_export::review(&win,"Review draft overrides","Review the current draft overrides, then save a separate Lua copy or copy the text. This export contains the reviewed snapshot.","hyprland-overrides.lua",lua);
        },Err(e)=>notice(&win,"Invalid draft",&e)}
    });
    workflow::connect_import(
        &open, &window, &state, &status, &version, &selection, &panel,
    );
    let live = gtk::Button::with_label("Refresh Desktop Values");
    let source_copy = gtk::Button::with_label("Review Source Copy");
    let what_changes = gtk::Button::with_label("What Changes");
    let use_overrides = gtk::Button::with_label("Use Overrides File");
    let import_found = gtk::Button::with_label("Open Your Config");
    {
        let (win, state, status, version, selection, panel) = (
            window.downgrade(),
            state.clone(),
            status.clone(),
            version.downgrade(),
            selection.clone(),
            panel.clone(),
        );
        import_found.connect_clicked(move |_| {
            let (Some(win), Some(version), Some(path)) =
                (win.upgrade(), version.upgrade(), found_config())
            else {
                return;
            };
            workflow::import_path(
                path,
                &win,
                &state,
                &status,
                &version,
                &selection,
                &panel,
                "Your config is open: the editors show what it sets.",
            );
        });
    }
    let setup_button = gtk::Button::with_label("Set Up Your Desktop");
    {
        let win = window.downgrade();
        setup_button.connect_clicked(move |_| {
            if let Some(win) = win.upgrade() {
                setup::window::open(&win);
            }
        });
    }
    let scratch_buttons = [
        gtk::Button::with_label("Start From Scratch"),
        gtk::Button::with_label("Make It My Config"),
        gtk::Button::with_label("Restore Old Configs"),
        gtk::Button::with_label("Delete Backup"),
    ];
    workflow::connect_scratch(
        [
            &scratch_buttons[0],
            &scratch_buttons[1],
            &scratch_buttons[2],
            &scratch_buttons[3],
        ],
        &window,
        &state,
        &status,
        &version,
        &selection,
        &panel,
    );
    let shortcuts = gtk::Button::with_label("Your Shortcuts");
    let diagnostics = gtk::Button::with_label("Import Diagnostics");
    let source_modules = gtk::Button::with_label("Inspect Source Modules");
    let prepare_preview = gtk::Button::with_label("Prepare Preview Draft");
    preview_preparation::connect(&prepare_preview, &window, &state);
    source_modules::connect(&source_modules, &window, &state);
    let reattach = gtk::Button::with_label("Verify Source File");
    let reconcile = gtk::Button::with_label("Compare Changed Source");
    let include_editor = gtk::Button::with_label("Included Files");
    legacy_includes::connect(&include_editor, &window, &state, &status);
    let variable_editor = gtk::Button::with_label("Shared Variables");
    legacy_variables::connect(&variable_editor, &window, &state, &status);
    let binding_editor = gtk::Button::with_label("Edit Bindings");
    bindings::connect(&binding_editor, &window, &state, &status);
    let session_editor = gtk::Button::with_label("Environment and Startup");
    session_editor::connect(&session_editor, &window, &state, &status);
    let gesture_editor = gtk::Button::with_label("Gestures");
    gestures::connect(&gesture_editor, &window, &state, &status);
    let animation_editor = gtk::Button::with_label("Animations");
    animations::connect(&animation_editor, &window, &state, &status);
    let rule_editor = gtk::Button::with_label("Rules");
    rules::connect(&rule_editor, &window, &state, &status);
    let workspace_editor = gtk::Button::with_label("Workspaces");
    workspaces::connect(&workspace_editor, &window, &state, &status);
    let device_editor = gtk::Button::with_label("Edit Devices");
    devices::connect(&device_editor, &window, &state, &status);
    let monitor_editor = gtk::Button::with_label("Edit Monitors");
    workflow::connect_live(&live, &window, &state, &status, &selection, &panel);
    workflow::connect_source_copy(&source_copy, &window, &state);
    changes::connect(&what_changes, &window, &state, &status, &selection);
    live_binds::connect(&shortcuts, &window, &state, &status);
    workflow::connect_overrides(
        &use_overrides,
        &window,
        &state,
        &status,
        &version,
        &selection,
        &panel,
    );
    workflow::connect_diagnostics(&diagnostics, &window, &state);
    workflow::connect_reattach(&reattach, &window, &state, &status);
    reconciliation::connect(&reconcile, &window, &state, &status, &selection, &panel);
    monitors::connect(&monitor_editor, &window, &state, &status);
    for (name, button) in [
        ("import", &open),
        ("save-draft", &save),
        ("save-project-as", &save_as),
        ("review", &review),
        ("undo", &undo),
        ("coverage", &coverage),
        ("read-live", &live),
        ("source-copy", &source_copy),
        ("what-changes", &what_changes),
        ("use-overrides", &use_overrides),
        ("setup", &setup_button),
        ("import-found", &import_found),
        ("start-scratch", &scratch_buttons[0]),
        ("make-mine", &scratch_buttons[1]),
        ("restore-old", &scratch_buttons[2]),
        ("delete-old", &scratch_buttons[3]),
        ("shortcuts", &shortcuts),
        ("diagnostics", &diagnostics),
        ("source-modules", &source_modules),
        ("prepare-preview", &prepare_preview),
        ("reattach-source", &reattach),
        ("reconcile-source", &reconcile),
        ("monitors", &monitor_editor),
        ("devices", &device_editor),
        ("bindings", &binding_editor),
        ("variables", &variable_editor),
        ("includes", &include_editor),
        ("workspaces", &workspace_editor),
        ("rules", &rule_editor),
        ("animations", &animation_editor),
        ("gestures", &gesture_editor),
        ("session", &session_editor),
    ] {
        presentation::bridge(&window, name, button);
    }
    let mode = gtk::gio::SimpleAction::new("draft-mode", None);
    let win = window.downgrade();
    mode.connect_activate(move|_,_|{if let Some(win)=win.upgrade(){notice(&win,"Draft Mode","Changes stay in editor drafts. Desktop inspection is read-only. Applying changes and compositor preview are not available in this release.");}});
    window.add_action(&mode);
    compiler_check::connect(&window, &state);
    app.set_accels_for_action("win.import", &["<Primary>o"]);
    app.set_accels_for_action("win.save-draft", &["<Primary>s"]);
    app.set_accels_for_action("win.save-project-as", &["<Primary><Shift>s"]);
    app.set_accels_for_action("win.undo", &["<Primary>z"]);
    app.set_accels_for_action("win.review", &["<Primary>Return"]);
    let focus = gtk::gio::SimpleAction::new("search", None);
    let search_focus = search.downgrade();
    let nav = split.downgrade();
    let pages = all_toggle.downgrade();
    focus.connect_activate(move |_, _| {
        if let Some(pages) = pages.upgrade() {
            pages.set_active(true);
        }
        if let Some(nav) = nav.upgrade() {
            nav.set_show_content(false);
        }
        if let Some(search) = search_focus.upgrade() {
            search.grab_focus();
        }
    });
    window.add_action(&focus);
    app.set_accels_for_action("win.search", &["<Primary>f"]);
    let win = window.downgrade();
    coverage.connect_clicked(move |_|{
        let Some(win) = win.upgrade() else { return; };
        let dialog=adw::Window::builder().title("Audited feature coverage").transient_for(&win).default_width(850).default_height(600).build();let b=gtk::Box::new(gtk::Orientation::Vertical,12);b.set_margin_top(16);b.set_margin_start(16);b.set_margin_end(16);b.set_margin_bottom(16);b.append(&label("1,453 original audit contracts plus 5 source-discovered requirements. Draft editors cover parts of these families; full acceptance remains unproven."));
        // Loaded on demand. A single text buffer avoids constructing 1,453 widgets.
        let data:serde_json::Value=serde_json::from_str(include_str!("../../../data/features.json")).unwrap();let mut text=String::new();for feature in data.as_array().unwrap(){text.push_str(&format!("{}  ·  {}  ·  {}\n",feature["id"].as_str().unwrap_or("?"),feature["engine"].as_str().unwrap_or("?"),feature["version_membership"]));}
        let additions:serde_json::Value=serde_json::from_str(include_str!("../../../data/source-additions.json")).unwrap();text.push_str("\nAdditional source-discovered requirements (full acceptance unproven)\n");for requirement in additions["requirements"].as_array().unwrap(){text.push_str(&format!("{}  ·  {}  ·  {}\n",requirement["id"].as_str().unwrap(),requirement["engine"].as_str().unwrap(),requirement["versions"]));}
        let view=gtk::TextView::builder().editable(false).monospace(true).build();view.buffer().set_text(&text);b.append(&gtk::ScrolledWindow::builder().child(&view).vexpand(true).build());dialog.set_content(Some(&b));dialog.present();
    });
    workflow::connect_close(&window, &state);
    window.present();
    window
}
fn main() {
    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new("--check-preview-projection-selected"))
    {
        let args: Vec<_> = std::env::args_os().skip(2).collect();
        let result = if args.len() == 3 {
            projection_worker::check_selected(
                args[0].clone().into(),
                args[1].clone().into(),
                Some(args[2].clone().into()),
            )
        } else {
            Err("Specify workspace, scenario and scalar selection files".into())
        };
        match result {
            Ok(report) => println!("{report}"),
            Err(error) => {
                eprintln!("{}", error.chars().take(1024).collect::<String>());
                std::process::exit(1);
            }
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-preview-layers"))
    {
        let args: Vec<_> = std::env::args_os().skip(2).collect();
        let result = if args.len() == 1 {
            projection_worker::check_layers(args[0].clone().into())
        } else {
            Err("Specify one saved workspace for read-only layer review".into())
        };
        match result {
            Ok(report) => println!("{report}"),
            Err(error) => {
                eprintln!("{}", error.chars().take(1024).collect::<String>());
                std::process::exit(1);
            }
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new("--projection-policy-probe"))
    {
        projection_worker::policy_probe();
        return;
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--projection-worker")) {
        projection_worker::entry();
        return;
    }
    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new("--check-preview-projection"))
    {
        let args: Vec<_> = std::env::args_os().skip(2).collect();
        let result = if args.len() == 2 {
            projection_worker::check(args[0].clone().into(), args[1].clone().into())
        } else {
            Err("Specify a saved workspace and private scenario file".into())
        };
        match result {
            Ok(report) => println!("{report}"),
            Err(error) => {
                eprintln!("{}", error.chars().take(1024).collect::<String>());
                std::process::exit(1);
            }
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new("--directory-source-worker"))
    {
        directory_worker::entry();
        return;
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-source-graph")) {
        use std::os::unix::ffi::OsStrExt;
        let args: Vec<_> = std::env::args_os().skip(2).collect();
        let result = if (3..=4).contains(&args.len()) {
            args[2]
                .to_str()
                .ok_or_else(|| "Source graph needs an audited UTF-8 version identifier".into())
                .and_then(|version| {
                    source_graph::check(
                        std::path::Path::new(&args[0]),
                        args[1].as_bytes(),
                        version.to_owned(),
                        args.get(3).map(|cwd| cwd.as_bytes().to_vec()),
                    )
                })
        } else {
            Err("--check-source-graph requires an approved folder, root file, audited version and optional captured working directory".into())
        };
        match result {
            Ok(value) => println!("{value}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if matches!(std::env::args_os().nth(1).as_deref(),Some(flag) if flag==std::ffi::OsStr::new("--check-source-folder") || flag==std::ffi::OsStr::new("--probe-source-folder"))
    {
        use std::os::unix::ffi::OsStrExt;
        let args: Vec<_> = std::env::args_os().skip(2).collect();
        let result = if args.len() == 2 {
            if std::env::args_os().nth(1).as_deref()
                == Some(std::ffi::OsStr::new("--probe-source-folder"))
            {
                directory_worker::check_probe(std::path::Path::new(&args[0]), args[1].as_bytes())
            } else {
                directory_worker::check(std::path::Path::new(&args[0]), args[1].as_bytes())
            }
        } else {
            Err(
                "Folder diagnostics require an explicitly selected folder and a candidate path"
                    .into(),
            )
        };
        match result {
            Ok(value) => println!("{value}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new("--capture-source-worker"))
    {
        capture_worker::entry();
        return;
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--lua-source-worker")) {
        worker::entry();
        return;
    }
    let first = std::env::args_os().nth(1);
    if let Some(mode @ ("--ui-tour" | "--preview-frames")) = first.as_ref().and_then(|a| a.to_str())
    {
        let dir = std::env::args_os()
            .nth(2)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| "review".into());
        if mode == "--ui-tour" {
            review::tour(dir);
        } else {
            gtk::init().expect("GTK initialisation");
            review::frames(dir);
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new("--check-workspace-migration"))
    {
        let args: Vec<_> = std::env::args_os().skip(2).collect();
        let result = if args.len() == 1 {
            graph_migration::check(args[0].clone().into())
        } else {
            Err("Specify one saved .hye workspace for read-only migration review".into())
        };
        match result {
            Ok(report) => println!("{report}"),
            Err(error) => {
                eprintln!("{}", error.chars().take(1024).collect::<String>());
                std::process::exit(1);
            }
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-workspace")) {
        let result = std::env::args_os()
            .nth(2)
            .ok_or_else(|| "Specify a saved .hye workspace".to_string())
            .and_then(|path| workflow::check_workspace(path.into()));
        match result {
            Ok(report) => println!("{}", report),
            Err(error) => {
                eprintln!("{}", error.chars().take(1024).collect::<String>());
                std::process::exit(1);
            }
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new("--check-source-comparison"))
    {
        let args: Vec<_> = std::env::args_os().skip(2).collect();
        let result = if args.len() == 2 {
            reconciliation::check(args[0].clone().into(), args[1].clone().into())
        } else {
            Err("Specify a saved .hye workspace and an explicitly selected Lua source".into())
        };
        match result {
            Ok(report) => println!("{}", report),
            Err(error) => {
                eprintln!("{}", error.chars().take(1024).collect::<String>());
                std::process::exit(1);
            }
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new("--check-preview-delegation"))
    {
        let result = (|| {
            use std::os::{fd::AsFd, unix::fs::OpenOptionsExt};
            let args = std::env::args_os().skip(2).collect::<Vec<_>>();
            if args.len() != 1 {
                return Err("Specify one explicitly selected delegation directory".to_string());
            }
            let file = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(&args[0])
                .map_err(|e| e.to_string())?;
            let delegation =
                hyprland_editor_preview::cgroup::Delegation::from_directory(file.as_fd())
                    .map_err(|e| e.to_string())?;
            let observation = delegation.observe().map_err(|e| e.to_string())?;
            serde_json::to_string(&observation).map_err(|e| e.to_string())
        })();
        match result {
            Ok(value) => println!("{value}"),
            Err(error) => {
                eprintln!("{}", error.chars().take(1024).collect::<String>());
                std::process::exit(1);
            }
        }
        return;
    }
    let app = adw::Application::builder()
        .application_id("io.github.aman696.HyprlandEditor")
        .build();
    app.connect_startup(|_| theme::install());
    app.connect_activate(|app| {
        build(app);
    });
    app.run();
}

#[cfg(test)]
mod tests {
    use super::test_support::descendants;
    use super::*;
    #[test]
    #[ignore = "requires a graphical display; runs no compositor commands"]
    fn native_forms_and_draft_workflow() {
        adw::init().unwrap();
        // Construct every version-scoped form, including types outside the first visible page.
        for setting in catalogue() {
            let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let value = setting.known_default();
            let getter = controls::form(&setting, value.clone(), &panel);
            let actual = getter().unwrap();
            if let Some(expected) = value {
                assert_eq!(actual, expected, "{} {}", setting.version, setting.id);
            }
            setting
                .validate(&actual)
                .unwrap_or_else(|e| panic!("{}: {e}", setting.id));
        }
        let app = adw::Application::builder()
            .application_id("io.github.aman696.HyprlandEditor.Test")
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gtk::gio::Cancellable>).unwrap();
        let window = build(&app);
        if std::env::var("HYE_PENDING_INPUTS_ONLY").as_deref() == Ok("1") {
            source_pending::test_workflow(&window);
            window.destroy();
            return;
        }
        if std::env::var("HYE_STOCK_ONLY").as_deref() == Ok("1") {
            workflow::test_stock_configs(&window);
            test_live_binds(&window);
            test_pages();
            test_scratch_home();
            test_scratch_home();
            test_lockscreen(&window);
            test_desktop(&window);
            window.destroy();
            return;
        }
        if std::env::var("HYE_EXTERNAL_MERGE_ONLY").as_deref() == Ok("1") {
            graph_transaction_tests::test_external_merge_ui(&window);
            window.destroy();
            return;
        }
        let widgets = descendants(window.upcast_ref());
        let list = widgets
            .iter()
            .filter_map(|w| w.clone().downcast::<gtk::ListView>().ok())
            .find(|list| list.model().is_some_and(|m| m.n_items() == 353))
            .unwrap();
        let selection = list.model().and_downcast::<gtk::SingleSelection>().unwrap();
        assert_eq!(selection.n_items(), 353);
        selection.set_selected(0);
        assert!(!window.lookup_action("review").unwrap().is_enabled());
        let detail_value = || {
            descendants(window.upcast_ref())
                .into_iter()
                .find(|w| w.widget_name() == "detail-value")
                .and_downcast::<adw::SpinRow>()
                .expect("border size row")
        };
        detail_value().set_value(3.);
        assert!(window.lookup_action("review").unwrap().is_enabled());
        window
            .lookup_action("compatibility")
            .unwrap()
            .activate(None);
        let dialog = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Window>().ok())
            .find(|w| w.title().as_deref() == Some("Hyprland Version"))
            .unwrap();
        let dropdown = descendants(dialog.upcast_ref())
            .into_iter()
            .find(|w| w.widget_name() == "version-picker")
            .unwrap()
            .downcast::<gtk::DropDown>()
            .unwrap();
        dropdown.set_selected(1);
        assert_eq!(selection.n_items(), 402);
        assert!(!window.lookup_action("review").unwrap().is_enabled());
        dropdown.set_selected(0);
        dialog.destroy();
        selection.set_selected(0);
        detail_value().set_value(3.);
        descendants(detail_value().upcast_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.tooltip_text()
                    .is_some_and(|t| t.starts_with("Remove Override"))
            })
            .unwrap()
            .emit_clicked();
        window.lookup_action("undo").unwrap().activate(None);
        let labels: Vec<String> = descendants(window.upcast_ref())
            .iter()
            .filter_map(|w| w.clone().downcast::<gtk::Label>().ok())
            .map(|l| l.text().into())
            .collect();
        assert!(labels.iter().any(|s| s.contains("1 setting in draft")));
        let advanced = descendants(window.upcast_ref())
            .into_iter()
            .find_map(|w| w.downcast::<gtk::Expander>().ok())
            .unwrap();
        assert!(!advanced.is_expanded());
        let category = widgets
            .iter()
            .find(|w| w.widget_name() == "category-filter")
            .unwrap()
            .clone()
            .downcast::<gtk::DropDown>()
            .unwrap();
        category.set_selected(1);
        assert!(selection.n_items() > 0 && selection.n_items() < 353);
        category.set_selected(0);
        assert_eq!(selection.n_items(), 353);
        let search = widgets
            .iter()
            .find(|w| w.widget_name() == "settings-search")
            .unwrap()
            .clone()
            .downcast::<gtk::SearchEntry>()
            .unwrap();
        search.set_text("rounding");
        search.emit_by_name::<()>("search-changed", &[]);
        assert!(selection.n_items() > 0 && selection.n_items() < 353);
        search.set_text("no-such-setting-test");
        search.emit_by_name::<()>("search-changed", &[]);
        assert_eq!(selection.n_items(), 0);
        search.set_text("border size");
        search.emit_by_name::<()>("search-changed", &[]);
        assert_eq!(selection.n_items(), 1);
        selection.set_selected(0);
        search.set_text("");
        search.emit_by_name::<()>("search-changed", &[]);
        let category_model = category.model().unwrap();
        let general = (0..category_model.n_items())
            .find(|i| {
                category_model
                    .item(*i)
                    .and_downcast::<gtk::StringObject>()
                    .is_some_and(|s| s.string() == "General")
            })
            .unwrap();
        category.set_selected(general);
        let border = (0..selection.n_items())
            .find(|i| {
                selection
                    .item(*i)
                    .and_downcast::<gtk::StringObject>()
                    .is_some_and(|s| s.string() == "general:border_size")
            })
            .unwrap();
        selection.set_selected(border);
        let split = test_support::descendants(window.upcast_ref())
            .into_iter()
            .find_map(|w| w.downcast::<adw::NavigationSplitView>().ok())
            .unwrap();
        let context = gtk::glib::MainContext::default();
        let settle = || {
            for _ in 0..50 {
                while context.pending() {
                    context.iteration(false);
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        settle();
        let capture = |path: &str| {
            let paintable = gtk::WidgetPaintable::new(Some(&window));
            let snapshot = gtk::Snapshot::new();
            paintable.snapshot(&snapshot, window.width() as f64, window.height() as f64);
            let node = snapshot.to_node().expect("rendered window");
            window
                .renderer()
                .unwrap()
                .render_texture(&node, None)
                .save_to_png(path)
                .unwrap();
        };
        if let Ok(path) = std::env::var("HYPRLAND_EDITOR_TEST_CAPTURE") {
            capture(&path);
        }
        // Exercise adaptive navigation even when a tiling compositor controls the width.
        split.set_collapsed(true);
        settle();
        assert!(split.shows_content());
        window.lookup_action("search").unwrap().activate(None);
        settle();
        assert!(!split.shows_content());
        list.emit_by_name::<()>("activate", &[&selection.selected()]);
        settle();
        assert!(split.shows_content(), "selected row must reopen after Back");
        split.set_collapsed(false);
        // Xvfb permits exact resizing, whereas a tiled surface may ignore the request.
        if std::env::var_os("HYPRLAND_EDITOR_TEST_EXACT_RESIZE").is_some() {
            // Start wide so the narrow breakpoint really engages.
            window.set_default_size(1400, 820);
            settle();
            assert!(
                !split.is_collapsed(),
                "wide windows show the list beside the details"
            );
            window.set_default_size(360, 720);
            settle();
            assert!(
                split.is_collapsed(),
                "narrow windows must use one-page navigation (window is {} px)",
                window.width()
            );
            assert!(
                window.width() <= 360,
                "controls must not force a wider window"
            );
            if let Ok(path) = std::env::var("HYPRLAND_EDITOR_TEST_CAPTURE") {
                capture(&format!("{path}.narrow.png"));
            }
        }
        if std::env::var_os("HYPRLAND_EDITOR_TEST_EXACT_RESIZE").is_some() {
            category.set_selected(0);
            let mut kinds = std::collections::BTreeSet::new();
            for setting in catalogue().into_iter().filter(|s| s.version == BASELINE) {
                if !kinds.insert(setting.kind.clone()) {
                    continue;
                }
                let index = (0..selection.n_items())
                    .find(|i| {
                        selection
                            .item(*i)
                            .and_downcast::<gtk::StringObject>()
                            .is_some_and(|s| s.string() == setting.id)
                    })
                    .unwrap();
                selection.set_selected(index);
                settle();
                let (minimum, _, _, _) = split.measure(gtk::Orientation::Horizontal, -1);
                assert!(
                    minimum <= split.width(),
                    "{} form needs {minimum}px, only {} available",
                    setting.kind,
                    split.width()
                );
            }
        }
        window.lookup_action("review").unwrap().activate(None);
        let review = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Window>().ok())
            .find(|w| w.title().as_deref() == Some("Review draft overrides"))
            .unwrap();
        assert!(descendants(review.upcast_ref())
            .iter()
            .any(|w| w.is::<gtk::TextView>()));
        for label in ["Copy Lua", "Save Lua File…"] {
            assert!(
                descendants(review.upcast_ref()).iter().any(|widget| {
                    widget
                        .downcast_ref::<gtk::Button>()
                        .is_some_and(|button| button.label().as_deref() == Some(label))
                }),
                "Missing export action: {label}"
            );
        }
        let (minimum, _, _, _) = review
            .child()
            .unwrap()
            .measure(gtk::Orientation::Horizontal, -1);
        assert!(minimum <= 350, "Lua export review needs {minimum}px");
        review.destroy();
        workflow::test_source_persistence(&window);
        workflow::test_combined_source_copy(&window);
        workflow::test_legacy_persistence(&window);
        workflow::test_stock_configs(&window);
        test_settings_previews(&window);
        test_live_binds(&window);
        test_pages();
        test_lockscreen(&window);
        test_desktop(&window);
        workflow::test_legacy_session_editing(&window);
        workflow::test_legacy_variable_editing(&window);
        workflow::test_graph_migration(&window);
        compiler_check::test_ui(&window);
        preview_preparation::test_preparation(&window);
        reconciliation::test_review(&window);
        monitors::test_editor(&window);
        monitors::test_detected_outputs(&window);
        devices::test_editor(&window);
        devices::test_detected_devices(&window);
        bindings::test_editor(&window);
        workspaces::test_editor(&window);
        rules::test_editor(&window);
        animations::test_editor(&window);
        gestures::test_editor(&window);
        session_editor::test_editor(&window);
        source_modules::test_view(&window);
        source_access::test_retained_graph(&window);
        source_access::test_declaration_families(&window);
        graph_transaction_tests::test_private_graph_ui(&window);
        source_pending::test_workflow(&window);
        graph_transaction_tests::test_external_merge_ui(&window);
        source_compound_forms::test_workflow(&window);
        source_changes::test_monitor_workflow(&window);
        source_monitors::test_workflow(&window);
        source_declarations::test_workflow(&window);
        rule_forms::test_forms();
        window.close();
        assert!(
            window.is_visible(),
            "unsaved drafts must prevent immediate closure"
        );
        window.destroy();
    }
}
