//! Explicit, reviewed saved-source model transitions. No writer or saved
//! analysis is trusted; current restricted workers rebuild the captured graph.
use hyprland_editor_core::{
    lua, storage,
    workspace::{Workspace, MAX_WORKSPACE_BYTES},
    workspace_graph::{self, Bundle},
    Setting,
};
use serde::Serialize;
use std::{collections::BTreeSet, path::PathBuf, sync::Arc};
const FROM: &str = "f7017978da7127ee461497d1021e418bb2c2e171b4d28a43b6671f8abb2531dd";
const FROM_MIGRATION: &str = "7273a441eca7d6ae6424b92d1188be64e642d007a77ae9e6a909239284f23ffc";
const MIGRATION: &str = include_str!("../../../data/migrations/graph-model-migration.json");
const BEFORE_MONITORS: &str = "c1abcce3f3c001585eb7b39e13b7ab888791a3480877f7817bde26d66bba1427";
const PRE_MONITOR: &str = include_str!("../../../data/migrations/graph-model-before-monitors.json");
const MONITOR_VALUES: &str = "d7dd575308699007b7083b5776cfdfb6268b84b78fd4bd7f7f29c023c24f70cd";
const VALUES_MODEL: &str = include_str!("../../../data/migrations/graph-model-monitor-values.json");
const MONITOR_FIELDS: &str = "05bb2e4e86ef118289b70942ff23ae80ef07ad6ea16c3f44dd676e542c0ece37";
const FIELDS_MODEL: &str = include_str!("../../../data/migrations/graph-model-monitor-fields.json");
const MONITOR_DECLARATIONS: &str =
    "cfa1292e40e8e8111d2f279f98cfeed192f35b05b7a6af49c024c23c47085783";
const DECLARATIONS_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-monitor-declarations.json");
const MONITOR_LAYOUT: &str = "1dacfb662caa635f63047517d223d73ec0c1922b2d9f93b3a7fa35cecb91909e";
const LAYOUT_MODEL: &str = include_str!("../../../data/migrations/graph-model-monitor-layout.json");
const MONITOR_REVIEW: &str = "be2a3bceb486422b079705792d7dae67f4922f96fcfc304004df20fbc22c92f1";
const REVIEW_MODEL: &str = include_str!("../../../data/migrations/graph-model-monitor-review.json");
const MIXED_REVIEW: &str = "dbb7803fa4ea318a5b4511fd1f44eb422be73feebd8342ab449a8a4ffa27351d";
const MIXED_MODEL: &str = include_str!("../../../data/migrations/graph-model-mixed-review.json");
const TEXT_MERGE: &str = "071946f5f808e82ef8f38d67fa919d7a427299f2c41c0f5e73368d7c3ee0aae7";
const TEXT_MODEL: &str = include_str!("../../../data/migrations/graph-model-text-merge.json");
const COMPOSITION: &str = "71556836e091dccaaf231bc4510e448e545e588c175a56e59ad8c7d9cd2a3972";
const COMPOSITION_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-composition.json");
const PRIVATE_INPUTS: &str = "9f77616b432badc333c5a3b70cfbca4d7ed9fe4557ba87b97b7da5348940044f";
const PRIVATE_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-private-inputs.json");
const CORRESPONDENCE: &str = "e25d982f292e56135f0810194ae06ae6a93a45d4b6f6afd75bb0ada5ecf7b0fc";
const CORRESPONDENCE_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-correspondence.json");
const RESOLUTION: &str = "aaa60b286d173a7d4b8818bea1461ce7e87c7a054788fcf90bbd58f8b9925d75";
const RESOLUTION_MODEL: &str = include_str!("../../../data/migrations/graph-model-resolution.json");
const WORKSPACE_STATE: &str = "a556ebf4459ee6ee9196ca2593faaa48c2d8c4d8b383a7b030c54e1cf951778c";
const STATE_MODEL: &str = include_str!("../../../data/migrations/graph-model-workspace-state.json");
const COMPILER_EXTRACTION: &str =
    "88ba4156fabecf287c34d467b80ba9db8e13a8682afca20af55c106cfc850922";
const COMPILER_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-compiler-extraction.json");
const NUMERIC_CODEGEN: &str = "2f9e39f0f1efb1e7be298cfbc50c43ed754f7e3feb68d64d7cb7ed7fbca76128";
const NUMERIC_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-numeric-codegen.json");
const NATIVE_ADMISSION: &str = "09e8ff83ee94a51dcd54a7c7cbabc543d956b4e1c50eb5369b3b56cf34b3b0b9";
const ADMISSION_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-native-admission.json");
const WORKSPACE_COPY_FROM: &str =
    "4ec820faed65d07698417a29f7738f56f8470e0fc7f9898643c646c291aae5af";
const SOURCE_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-workspace-copy.json");
const REGISTRATION_FROM: &str = "25888d9809cc642d8cc9d6980c5cd1f321576863d2f9660e36736b810a402814";
const REGISTRATION_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-registration-calls.json");
const DECLARATION_FROM: &str = "d569b9b70d887873926112bf736e8b481d21e93ff0fe9df8d390865b7ec4ff3f";
const DECLARATION_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-declaration-editor.json");
const STRUCTURE_FROM: &str = "92435dde9f49b35a6a607abd548593e2ac944786411da37754ad8f1467568da2";
const STRUCTURE_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-source-structure.json");
const HEADER_FROM: &str = "a89500f370d5687e920ba3140ab3307352764036084dbc0646a49450d32a4bf7";
const HEADER_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-submap-header.json");
const PROJECT_COPY_FROM: &str = "155fa2b02986568d01d1caa025c6ca9920f241aed2c8c789b0d94b50a5ed2d1c";
const PROJECT_COPY_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-project-copy.json");
const SESSION_FROM: &str = "23fad9114a3b6d77f521fc74a4dde06594f69bc8eb4ca4d580d5b51b16bb05d6";
const SESSION_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-session.json");
const LEGACY_SESSION_FROM: &str =
    "d8912c16162664e99cb6e9fc0c5f4db67870933862f8a027ee24320481593f0b";
const LEGACY_SESSION_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-legacy-session.json");
const LEGACY_MONITOR_FROM: &str =
    "20d18eebb55dd38f923df91cb3a6ece921049b8f47f29df3f05baadf000c1d5b";
const LEGACY_MONITOR_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-legacy-monitors.json");
const MONITOR_BLOCK_FROM: &str = "52dc7bbcc9e42d993c2fc4108a3a5bb422f42e7f3c8fd29862d45c644fc85116";
const MONITOR_BLOCK_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-monitor-blocks.json");
const LEGACY_BINDING_FROM: &str =
    "ad42a1275314d45ee6c23651bc66b585e808cd7a24448192e76d481e51e1cca4";
const LEGACY_BINDING_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-legacy-bindings.json");
const BINDING_VARIABLES_FROM: &str =
    "71a681eb1dd93b52985c77269c324fda13432374c441cec79ca0a9a20710752e";
const BINDING_VARIABLES_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-binding-variables.json");
const LEGACY_WORKSPACE_FROM: &str =
    "53d85f744208257078e5c79853e4f6149b8b29b8da508627ae43059926617e3c";
const LEGACY_WORKSPACE_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-legacy-workspaces.json");
const LEGACY_ANIMATION_FROM: &str =
    "ebc1b2de6a5871ccdca118514d6e6c60f4c42ab7daf9dc7dc2418c6890031102";
const LEGACY_ANIMATION_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-legacy-animations.json");
const LEGACY_GESTURE_FROM: &str =
    "88468b790c82ea011b17cce060259bcb244bcfbe9d44783631a8e05dd484c972";
const LEGACY_GESTURE_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-legacy-gestures.json");
const LEGACY_DEVICE_FROM: &str = "90e008915477e0dda0d09f99ea73459bc42615127e9ea31b0cc81f4248e95b53";
const LEGACY_DEVICE_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-legacy-devices.json");
const LEGACY_RULE_FROM: &str = "3200ca91024c2d8a05afeb7dd30f1a54b4b4a2441a57deadb58b6eed90005d73";
const LEGACY_RULE_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-legacy-rules.json");
const LEGACY_VARIABLE_FROM: &str =
    "b530faf1d5b8b0d528cec402c96ad44224d8f0880a04a4e42a635ccf725806e4";
const LEGACY_VARIABLE_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-legacy-variables.json");
const LEGACY_INCLUDE_FROM: &str =
    "7cdb0c835eb0a129a4465717975a86ffab808b970f68ac3ac0fbe93cbebba364";
const LEGACY_INCLUDE_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-legacy-includes.json");
const LEGACY_CAPTURE_FROM: &str =
    "4dbdd7807eadc06054fc3770db52816ab62c1c268306efc82752944edb58c568";
const LEGACY_CAPTURE_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-legacy-include-capture.json");
const LINKED_EDIT_FROM: &str = "471c4f9768a0236ee65f7e11969204b892dba58f8ae648b1c4f910cb06ad4585";
const LINKED_EDIT_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-linked-file-edits.json");
const LEGACY_TREE_FROM: &str = "c35772a1fc736871e78778ed6d22e2271b93c19c30fde2583d83d8ab37c2641f";
const LEGACY_TREE_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-legacy-tree-export.json");
const NATIVE_TRACE_FROM: &str = "90751352aee549158c892ecc9607bb01d4a7787478a4f27615ea8fbd4fb8461d";
const NATIVE_TRACE_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-native-setting-trace.json");
const ORDERED_VARIABLES_FROM: &str =
    "1049ed50ff5dfb43afa5b911299478e8ab4e2626460c291945074a6a5f3f38f4";
const ORDERED_VARIABLES_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-native-ordered-variables.json");
const REVIEW_FIXES_FROM: &str = "ac840f25325c44d81cd850ae16e97d8d49502277d74cf133bb69335f88cb4e6d";
const REVIEW_FIXES_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-studio-review-fixes.json");
const NUMBER_COLORS_FROM: &str = "52ef737e3412c313825ffa5af2dd320bfc591571708ed7de062739f760e04edc";
const NUMBER_COLORS_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-lua-number-colors.json");
const SHADOWING_FROM: &str = "d0de77eed080a73b0085d85f30e8bbc309a618773af3cae91f4df411f6815f45";
const SHADOWING_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-lua-shadowing.json");
const SESSION_VARIABLES_FROM: &str =
    "9495f8d73aad3638e071b0fbd3b13f89a98f920fb10efb4ab7226b9b6c0886de";
const SESSION_VARIABLES_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-session-variables.json");
const LUA_FORMAT_FROM: &str = "5cf02717d27d7eeb0a9644ca12754dc87b25922b2d96e2ffb857dc327f4c3fcf";
const LUA_FORMAT_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-lua-format.json");
const LUA_UNBIND_FROM: &str = "47fcb0eeac22ea2c892ea8973ba3460d09076ac81cac335cc2675ca84300550c";
const LUA_UNBIND_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-lua-unbind.json");
const LUA_SHARED_SLOTS_FROM: &str =
    "b0158694be61580e546c2fc3381520833e5f71a0cac13310455be543d707a0a4";
const LUA_SHARED_SLOTS_MODEL: &str =
    include_str!("../../../data/migrations/graph-model-before-lua-shared-slots.json");
const TO: &str = "9951522f6f5e501fd25e90f153630bdb83a4d378a0f33591835f7788cc7b2425";
const OLD: &str = include_str!("../../../data/migrations/graph-model-before-projection.json");
const FROM_PROJECTION: &str = "046fb098cb5c1f38d6922f37274cfcba56818ec35c68dbcd5d78fc1e5e4d7371";
const PROJECTION: &str = include_str!("../../../data/migrations/graph-model-projection.json");
const CURRENT: &str = include_str!("../../../data/graph-model.json");

#[derive(Clone, Debug, Serialize)]
pub(super) struct Summary {
    pub previous_model: String,
    pub current_model: String,
    pub input_sha256: String,
    pub rebuilt_workspace_sha256: String,
    pub captured_documents: usize,
    pub private_revisions: usize,
    pub resolution_inputs: usize,
    pub private_documents: usize,
    pub private_resolution_inputs: usize,
    pub archived_documents: usize,
    pub reanalysis_findings: usize,
    pub reanalysis_note: Option<String>,
    pub compiler_observation_renewed: bool,
    pub compiler_numeric_mode_known: bool,
}
pub(super) struct Prepared {
    pub workspace: Workspace,
    pub graph: Arc<super::source_graph::Saved>,
    pub summary: Summary,
}
fn before_field_transition(from: &str) -> Result<(), String> {
    let (previous, allowed): (&str, &[&str]) = match from {
        FROM => (
            OLD,
            &[
                "Cargo.lock",
                "Cargo.toml",
                "crates/editor-app/Cargo.toml",
                "crates/editor-core/src/storage.rs",
            ],
        ),
        FROM_PROJECTION => (
            PROJECTION,
            &[
                "Cargo.lock",
                "crates/editor-app/Cargo.toml",
                "crates/editor-core/src/storage.rs",
            ],
        ),
        FROM_MIGRATION => (MIGRATION, &["Cargo.lock", "crates/editor-app/Cargo.toml"]),
        BEFORE_MONITORS => (PRE_MONITOR, &[]),
        _ => return Err("This saved graph model has no reviewed migration".into()),
    };
    if lua::source_hash(previous) != from
        || lua::source_hash(PRE_MONITOR) != BEFORE_MONITORS
        || workspace_graph::schema_sha256() != TO
    {
        return Err("No reviewed graph migration to this model is available".into());
    }
    let old: serde_json::Value = serde_json::from_str(previous).map_err(|e| e.to_string())?;
    let intermediate: serde_json::Value =
        serde_json::from_str(PRE_MONITOR).map_err(|e| e.to_string())?;
    let old = old["inputs"]
        .as_object()
        .ok_or("Invalid previous model inventory")?;
    let current = intermediate["inputs"]
        .as_object()
        .ok_or("Invalid current model inventory")?;
    let keys: BTreeSet<_> = old.keys().collect();
    if keys != current.keys().collect() || keys.len() != 58 {
        return Err("Reviewed migration input set changed".into());
    }
    let changes: Vec<_> = keys
        .into_iter()
        .filter(|k| old[*k] != current[*k])
        .map(String::as_str)
        .collect();
    if changes != allowed {
        return Err("Graph migration no longer has only the reviewed dependency and storage-helper visibility differences".into());
    }
    // This transition changes the argument observer, not the saved byte/piece
    // format. It adds monitor calls with fixed zero results and primary-value
    // inspection; every reached loader and private revision is freshly rebuilt.
    // The new model can reach code that was previously unresolved. Such inputs
    // must pass restore's full saved-graph checks; no old analysis is reused.
    let next: serde_json::Value = serde_json::from_str(VALUES_MODEL).map_err(|e| e.to_string())?;
    let next = next["inputs"]
        .as_object()
        .ok_or("Invalid current model inventory")?;
    let added = next
        .keys()
        .filter(|k| !current.contains_key(*k))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if next.len() != 62
        || added
            != [
                "crates/editor-core/src/lua/monitor_inspection.rs",
                "crates/editor-core/src/lua/replay/monitor_edit.rs",
                "data/monitor-source-semantics.json",
                "data/monitors.json",
            ]
    {
        return Err("Reviewed monitor migration input set changed".into());
    }
    let changed = current
        .keys()
        .filter(|k| current[*k] != next.get(*k).cloned().unwrap_or_default())
        .map(String::as_str)
        .collect::<Vec<_>>();
    if changed
        != [
            "crates/editor-app/src/source_graph.rs",
            "crates/editor-app/src/worker.rs",
            "crates/editor-core/src/lua.rs",
            "crates/editor-core/src/lua/replay.rs",
            "crates/editor-core/src/lua/replay/scalar_edit.rs",
        ]
    {
        return Err(
            "Monitor migration no longer has only the reviewed observer and worker differences"
                .into(),
        );
    }
    Ok(())
}
fn before_declaration_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(VALUES_MODEL) != MONITOR_VALUES || workspace_graph::schema_sha256() != TO {
        return Err("No reviewed monitor field migration to this exact model is available".into());
    }
    if from != MONITOR_VALUES {
        before_field_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(VALUES_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(FIELDS_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid monitor value model inventory")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid monitor field model inventory")?;
    let added = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 62
        || new.len() != 63
        || added != ["crates/editor-core/src/lua/replay/monitor_edit/fields.rs"]
    {
        return Err("Reviewed monitor field migration input set changed".into());
    }
    let changes = old
        .keys()
        .filter(|k| old[*k] != new.get(*k).cloned().unwrap_or_default())
        .map(String::as_str)
        .collect::<Vec<_>>();
    if changes
        != [
            "crates/editor-app/src/worker.rs",
            "crates/editor-core/src/lua/replay/monitor_edit.rs",
            "crates/editor-core/src/lua/replay/scalar_edit.rs",
            "crates/editor-core/src/lua/replay/scalar_edit/layout.rs",
        ]
    {
        return Err(
            "Monitor field migration no longer has only the reviewed editor and trivia changes"
                .into(),
        );
    }
    Ok(())
}
fn before_monitor_layout_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(FIELDS_MODEL) != MONITOR_FIELDS
        || lua::source_hash(DECLARATIONS_MODEL) != MONITOR_DECLARATIONS
    {
        return Err("No reviewed declaration transition to this exact model is available".into());
    }
    if from != MONITOR_FIELDS {
        before_declaration_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(FIELDS_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(DECLARATIONS_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid previous field model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid declaration model")?;
    let added = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 63
        || new.len() != 65
        || added
            != [
                "crates/editor-core/src/lua/replay/edits/structure.rs",
                "crates/editor-core/src/lua/replay/monitor_edit/declarations.rs",
            ]
    {
        return Err("Reviewed declaration model input set changed".into());
    }
    let changes = old
        .keys()
        .filter(|k| old[*k] != new.get(*k).cloned().unwrap_or_default())
        .map(String::as_str)
        .collect::<Vec<_>>();
    if changes
        != [
            "crates/editor-app/src/worker.rs",
            "crates/editor-core/src/lua/replay/edits.rs",
            "crates/editor-core/src/lua/replay/monitor_edit.rs",
            "crates/editor-core/src/workspace_graph/revisions.rs",
        ]
    {
        return Err("Declaration model no longer has only the reviewed structural editor and resolution preservation changes".into());
    }
    Ok(())
}
fn before_monitor_review_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(DECLARATIONS_MODEL) != MONITOR_DECLARATIONS
        || lua::source_hash(LAYOUT_MODEL) != MONITOR_LAYOUT
    {
        return Err(
            "No reviewed monitor layout transition to this exact model is available".into(),
        );
    }
    if from != MONITOR_DECLARATIONS {
        before_monitor_layout_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(DECLARATIONS_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(LAYOUT_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid previous declaration model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid monitor layout model")?;
    if old.len() != 65 || new.len() != 65 || old.keys().ne(new.keys()) {
        return Err("Reviewed monitor layout model input set changed".into());
    }
    let changes = old
        .keys()
        .filter(|k| old[*k] != new[*k])
        .map(String::as_str)
        .collect::<Vec<_>>();
    if changes
        != [
            "crates/editor-core/src/lua/replay/monitor_edit.rs",
            "crates/editor-core/src/lua/replay/scalar_edit/layout.rs",
        ]
    {
        return Err("Monitor layout model no longer has only the reviewed monitor editor and shared layout visibility changes".into());
    }
    Ok(())
}
fn before_mixed_review_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LAYOUT_MODEL) != MONITOR_LAYOUT
        || lua::source_hash(REVIEW_MODEL) != MONITOR_REVIEW
    {
        return Err(
            "No reviewed monitor reconciliation transition to this exact model is available".into(),
        );
    }
    if from != MONITOR_LAYOUT {
        before_monitor_review_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(LAYOUT_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(REVIEW_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid previous monitor layout model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid monitor reconciliation model")?;
    let added = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 65
        || new.len() != 66
        || added != ["crates/editor-core/src/lua/replay/monitor_review.rs"]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/lua/replay.rs",
                "crates/editor-core/src/lua/replay/monitor_edit.rs",
            ]
    {
        return Err("Monitor reconciliation model no longer has only the reviewed module, worker and helper visibility changes".into());
    }
    Ok(())
}
fn before_text_merge_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(REVIEW_MODEL) != MONITOR_REVIEW
        || lua::source_hash(MIXED_MODEL) != MIXED_REVIEW
    {
        return Err(
            "No reviewed mixed-family reconciliation transition to this exact model is available"
                .into(),
        );
    }
    if from != MONITOR_REVIEW {
        before_mixed_review_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(REVIEW_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(MIXED_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid previous monitor review model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid mixed reconciliation model")?;
    let changed = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 66
        || new.len() != 66
        || old.keys().ne(new.keys())
        || changed != ["crates/editor-core/src/lua/replay/override_review.rs"]
    {
        return Err("Mixed reconciliation model no longer has only the reviewed scalar inspection prefix and structural-intent rejection changes".into());
    }
    Ok(())
}
fn before_composition_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(MIXED_MODEL) != MIXED_REVIEW || lua::source_hash(TEXT_MODEL) != TEXT_MERGE {
        return Err("No reviewed source merge transition to this exact model is available".into());
    }
    if from != MIXED_REVIEW {
        before_text_merge_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(MIXED_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value = serde_json::from_str(TEXT_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid previous mixed-call model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid source merge model")?;
    let added = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 66
        || new.len() != 70
        || added
            != [
                "crates/editor-core/src/source_merge.rs",
                "crates/editor-core/src/source_merge/diff.rs",
                "crates/editor-core/src/source_merge/tests.rs",
                "crates/editor-core/src/workspace_graph/merge.rs",
            ]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/lib.rs",
                "crates/editor-core/src/workspace_graph.rs",
            ]
    {
        return Err("Source merge model no longer has only the reviewed merge modules, registrations and worker changes".into());
    }
    Ok(())
}
fn before_private_inputs_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(TEXT_MODEL) != TEXT_MERGE
        || lua::source_hash(COMPOSITION_MODEL) != COMPOSITION
    {
        return Err(
            "No reviewed graph composition transition to this exact model is available".into(),
        );
    }
    if from != TEXT_MERGE {
        before_composition_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(TEXT_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(COMPOSITION_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid previous text merge model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid graph composition model")?;
    let added = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 70
        || new.len() != 71
        || added != ["crates/editor-core/src/workspace_graph/merge/pieces.rs"]
        || changed != ["crates/editor-core/src/workspace_graph/merge.rs"]
    {
        return Err("Graph composition model no longer has only the reviewed provenance composition and bounded hashing changes".into());
    }
    Ok(())
}
fn before_private_correspondence_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(COMPOSITION_MODEL) != COMPOSITION
        || lua::source_hash(PRIVATE_MODEL) != PRIVATE_INPUTS
    {
        return Err("No reviewed private input transition to this exact model is available".into());
    }
    if from != COMPOSITION {
        before_private_inputs_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(COMPOSITION_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(PRIVATE_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid previous graph composition model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid private input model")?;
    let added = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 71
        || new.len() != 72
        || added != ["crates/editor-core/src/workspace_graph/private.rs"]
        || changed
            != [
                "crates/editor-app/src/source_graph.rs",
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/lua/replay/edits.rs",
                "crates/editor-core/src/workspace_graph.rs",
                "crates/editor-core/src/workspace_graph/merge.rs",
                "crates/editor-core/src/workspace_graph/revisions.rs",
            ]
    {
        return Err("Private input model no longer has only the reviewed explicit source layer, restricted reconstruction, merge refusal and provenance-preserving piece changes".into());
    }
    Ok(())
}
fn before_resolution_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(PRIVATE_MODEL) != PRIVATE_INPUTS
        || lua::source_hash(CORRESPONDENCE_MODEL) != CORRESPONDENCE
    {
        return Err(
            "No reviewed private graph correspondence transition to this exact model is available"
                .into(),
        );
    }
    if from != PRIVATE_INPUTS {
        before_private_correspondence_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(PRIVATE_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(CORRESPONDENCE_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid private input model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid private correspondence model")?;
    let changed = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 72
        || old.keys().collect::<BTreeSet<_>>() != new.keys().collect()
        || changed
            != [
                "crates/editor-core/src/workspace_graph/merge.rs",
                "crates/editor-core/src/workspace_graph/merge/pieces.rs",
            ]
    {
        return Err("Private correspondence model no longer has only the reviewed view mapping, explicit archival and provenance-preserving composition changes".into());
    }
    Ok(())
}
fn before_workspace_state_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(CORRESPONDENCE_MODEL) != CORRESPONDENCE
        || lua::source_hash(RESOLUTION_MODEL) != RESOLUTION
    {
        return Err(
            "No reviewed private resolution transition to this exact model is available".into(),
        );
    }
    if from != CORRESPONDENCE {
        before_resolution_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(CORRESPONDENCE_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(RESOLUTION_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid previous correspondence model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid private resolution model")?;
    let added = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 72
        || new.len() != 73
        || added != ["crates/editor-app/src/source_graph/private_inputs.rs"]
        || changed
            != [
                "crates/editor-app/src/source_graph.rs",
                "crates/editor-app/src/worker.rs",
            ]
    {
        return Err("Private resolution model no longer has only the reviewed cancellable reconstruction, owned parser cleanup and explicit pending-input coordinator changes".into());
    }
    Ok(())
}
fn before_compiler_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(RESOLUTION_MODEL) != RESOLUTION || workspace_graph::schema_sha256() != TO {
        return Err(
            "No reviewed workspace state transition to this exact model is available".into(),
        );
    }
    if from != RESOLUTION {
        before_workspace_state_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(RESOLUTION_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(STATE_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid previous resolution model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid workspace state model")?;
    let added = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 73
        || new.len() != 77
        || added
            != [
                "crates/editor-core/src/workspace_rule/source_state.rs",
                "crates/editor-core/src/workspace_rule/source_state/tests.rs",
                "data/workspace-argument-semantics.json",
                "data/workspace-object-semantics.json",
            ]
        || changed != ["crates/editor-core/src/workspace_rule.rs"]
    {
        return Err("Workspace state model no longer has only the reviewed internal state module, post-parse/native-reference tests and pinned factory/object metadata; Lua routing and saved representations must remain unchanged".into());
    }
    Ok(())
}
fn before_numeric_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(STATE_MODEL) != WORKSPACE_STATE || workspace_graph::schema_sha256() != TO {
        return Err(
            "No reviewed compiler-extraction transition to this exact model is available".into(),
        );
    }
    if from != WORKSPACE_STATE {
        before_compiler_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(STATE_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(COMPILER_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid previous state model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid current compiler model")?;
    let added = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 77
        || new.len() != 78
        || added != ["crates/editor-lua55/native/bridge.inc"]
        || changed
            != [
                "Cargo.lock",
                "Cargo.toml",
                "crates/editor-app/src/process_policy.rs",
                "crates/editor-core/build.rs",
                "crates/editor-core/native/lua_syntax.cpp",
            ]
    {
        return Err("Compiler extraction no longer has only the reviewed workspace dependency, legacy wrapper, shared adapter and separate-role policy additions; Lua 5.4 replay and saved representations must remain unchanged".into());
    }
    Ok(())
}
fn before_admission_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(COMPILER_MODEL) != COMPILER_EXTRACTION
        || workspace_graph::schema_sha256() != TO
    {
        return Err(
            "No reviewed numeric compiler transition to this exact model is available".into(),
        );
    }
    if from != COMPILER_EXTRACTION {
        before_numeric_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(COMPILER_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(NUMERIC_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid previous compiler model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid numeric compiler model")?;
    let added = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 78
        || new.len() != 80
        || added
            != [
                "crates/editor-core/src/lua/replay/numeric_codegen.rs",
                "data/lua-numeric-codegen.json",
            ]
        || changed
            != [
                "crates/editor-core/src/lua/replay.rs",
                "crates/editor-core/src/lua/replay/eval.rs",
                "crates/editor-lua55/native/bridge.inc",
            ]
    {
        return Err("Numeric transition no longer has only the reviewed fixed compile/dump observation, bounded descriptor model, affected subtraction handling and optional compiler metadata".into());
    }
    Ok(())
}
fn before_source55_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(NUMERIC_MODEL) != NUMERIC_CODEGEN
        || lua::source_hash(ADMISSION_MODEL) != NATIVE_ADMISSION
        || workspace_graph::schema_sha256() != TO
    {
        return Err(
            "No reviewed native release-admission transition to this model is available".into(),
        );
    }
    if from != NUMERIC_CODEGEN {
        before_admission_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(NUMERIC_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(ADMISSION_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid previous numeric model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid native admission model")?;
    let changed = old
        .keys()
        .filter(|key| new.get(*key) != Some(&old[*key]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 80
        || old.keys().ne(new.keys())
        || changed
            != [
                "crates/editor-core/build.rs",
                "crates/editor-core/native/lua_syntax.cpp",
                "crates/editor-lua55/native/bridge.inc",
            ]
    {
        return Err("Native admission transition no longer contains only the reviewed legacy adapter/link ordering and shared preconstructor release guard".into());
    }
    Ok(())
}
fn before_workspace_copy_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(ADMISSION_MODEL) != NATIVE_ADMISSION
        || workspace_graph::schema_sha256() != TO
    {
        return Err(
            "No reviewed separate native55 source transition to this model is available".into(),
        );
    }
    if from != NATIVE_ADMISSION {
        before_source55_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(ADMISSION_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(SOURCE_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid native admission model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid separate source image model")?;
    let added = new
        .keys()
        .filter(|key| !old.contains_key(*key))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|key| new.get(*key) != Some(&old[*key]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 80
        || new.len() != 83
        || added
            != [
                "crates/editor-core/src/bin/source55.rs",
                "crates/editor-lua55/native/lua55.cpp",
                "data/lua55-profiles.json",
            ]
        || changed
            != [
                "crates/editor-core/Cargo.toml",
                "crates/editor-core/build.rs",
                "crates/editor-core/src/lib.rs",
                "crates/editor-core/src/lua.rs",
                "crates/editor-core/src/lua/replay.rs",
                "crates/editor-core/src/lua/replay/eval.rs",
                "crates/editor-core/src/lua/replay/numeric_codegen.rs",
                "crates/editor-core/src/lua/replay/provenance.rs",
                "crates/editor-core/src/lua/scalar_codec.rs",
            ]
    {
        return Err("Source image transition differs from the reviewed explicit family selection, adapter aliases, native55 semantics and separately restricted image; legacy profile/data/bytes remain unchanged".into());
    }
    Ok(())
}
fn before_registration_calls_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(SOURCE_MODEL) != WORKSPACE_COPY_FROM
        || workspace_graph::schema_sha256() != TO
    {
        return Err(
            "No reviewed workspace-copy transition to this exact model is available".into(),
        );
    }
    if from != WORKSPACE_COPY_FROM {
        before_workspace_copy_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(SOURCE_MODEL).map_err(|error| error.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(REGISTRATION_MODEL).map_err(|error| error.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid preceding source model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid workspace-copy model")?;
    let added = new
        .keys()
        .filter(|key| !old.contains_key(*key))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|key| new.get(*key) != Some(&old[*key]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 83
        || new.len() != 84
        || added != ["crates/editor-core/src/lua/workspace_copy.rs"]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/lua.rs",
                "crates/editor-core/src/lua/replay/scalar_edit.rs",
                "crates/editor-core/src/lua/replay/scalar_edit/layout.rs",
            ]
    {
        return Err("Workspace-copy transition differs from the reviewed single-source draft reconstruction, worker request and internal trivia-helper visibility; saved bytes, compiler profiles and replay semantics must remain unchanged".into());
    }
    Ok(())
}
fn before_declaration_editor_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(REGISTRATION_MODEL) != REGISTRATION_FROM
        || workspace_graph::schema_sha256() != TO
    {
        return Err(
            "No reviewed declaration-routing transition to this exact model is available".into(),
        );
    }
    if from != REGISTRATION_FROM {
        before_registration_calls_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(REGISTRATION_MODEL).map_err(|error| error.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(DECLARATION_MODEL).map_err(|error| error.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid preceding declaration model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid declaration-routing model")?;
    let added = new
        .keys()
        .filter(|key| !old.contains_key(*key))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|key| new.get(*key) != Some(&old[*key]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 84
        || new.len() != 87
        || added
            != [
                "crates/editor-core/src/lua/replay/registration_calls.rs",
                "data/actions.json",
                "data/bindings.json",
            ]
        || changed
            != [
                "crates/editor-core/src/lua/replay.rs",
                "crates/editor-core/src/lua/replay/edits.rs",
                "crates/editor-core/src/lua/replay/edits/structure.rs",
                "crates/editor-core/src/lua/replay/eval.rs",
                "crates/editor-core/src/workspace_rule/source_state/tests.rs",
            ]
    {
        return Err("Declaration routing differs from the reviewed family observations, inert constructor payloads and submap scope comparison; compiler profiles and saved input formats must remain unchanged".into());
    }
    Ok(())
}
fn before_source_structure_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(DECLARATION_MODEL) != DECLARATION_FROM
        || lua::source_hash(STRUCTURE_MODEL) != STRUCTURE_FROM
    {
        return Err(
            "No reviewed graphical declaration-editor transition to this exact model is available"
                .into(),
        );
    }
    if from != DECLARATION_FROM {
        before_declaration_editor_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(DECLARATION_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(STRUCTURE_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid preceding declaration-editor model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid graphical declaration-editor model")?;
    let added = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 87
        || new.len() != 88
        || added != ["crates/editor-core/src/lua/replay/declaration_edit.rs"]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/lua/replay.rs",
            ]
    {
        return Err("Graphical editor transition differs from the reviewed typed declaration comparison and worker routing; saved inputs and compiler profiles must remain unchanged".into());
    }
    Ok(())
}
fn before_submap_header_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(STRUCTURE_MODEL) != STRUCTURE_FROM
        || lua::source_hash(HEADER_MODEL) != HEADER_FROM
    {
        return Err(
            "No reviewed source-structure transition to this exact model is available".into(),
        );
    }
    if from != STRUCTURE_FROM {
        before_source_structure_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(STRUCTURE_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(HEADER_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid preceding source-structure model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid source-structure model")?;
    let added = new
        .keys()
        .filter(|key| !old.contains_key(*key))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|key| new.get(*key) != Some(&old[*key]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 88
        || new.len() != 89
        || added != ["crates/editor-core/src/lua/replay/declaration_edit/structure.rs"]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/lua/replay/declaration_edit.rs",
                "crates/editor-core/src/lua/replay/edits/structure.rs",
            ]
    {
        return Err("Source structure differs from the reviewed same-family insertion/removal, paired replacement intentions and submap editing; saved inputs and compiler profiles must remain unchanged".into());
    }
    Ok(())
}
fn before_project_copy_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(HEADER_MODEL) != HEADER_FROM
        || lua::source_hash(PROJECT_COPY_MODEL) != PROJECT_COPY_FROM
    {
        return Err("No reviewed submap-header transition to this exact model is available".into());
    }
    if from != HEADER_FROM {
        before_submap_header_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(HEADER_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(PROJECT_COPY_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid preceding header model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid submap header model")?;
    let added = new
        .keys()
        .filter(|key| !old.contains_key(*key))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|key| new.get(*key) != Some(&old[*key]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 89
        || new.len() != 90
        || added != ["crates/editor-core/src/lua/replay/declaration_edit/submap.rs"]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/lua/replay/declaration_edit.rs",
                "crates/editor-core/src/lua/replay/edits.rs",
            ]
    {
        return Err("Submap header differs from the reviewed callback-preserving prefix editor and precise scope findings; saved inputs/compiler profiles must remain unchanged".into());
    }
    Ok(())
}
fn before_session_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(PROJECT_COPY_MODEL) != PROJECT_COPY_FROM
        || lua::source_hash(SESSION_MODEL) != SESSION_FROM
    {
        return Err("No reviewed combined-copy transition to this exact model is available".into());
    }
    if from != PROJECT_COPY_FROM {
        before_project_copy_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(PROJECT_COPY_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(SESSION_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid preceding combined-copy model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid combined-copy model")?;
    let added = new
        .keys()
        .filter(|key| !old.contains_key(*key))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|key| new.get(*key) != Some(&old[*key]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 90
        || new.len() != 91
        || added != ["crates/editor-core/src/lua/replay/project_copy.rs"]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/lua/replay.rs",
            ]
    {
        return Err("Combined copy differs from the reviewed explicit family choices and immutable multi-file review; saved inputs and compiler profiles must remain unchanged".into());
    }
    Ok(())
}
fn before_legacy_session_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(SESSION_MODEL) != SESSION_FROM
        || lua::source_hash(LEGACY_SESSION_MODEL) != LEGACY_SESSION_FROM
    {
        return Err(
            "No reviewed session-editor transition to this exact model is available".into(),
        );
    }
    if from != SESSION_FROM {
        before_session_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(SESSION_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(LEGACY_SESSION_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid preceding session model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid session model")?;
    let added = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 91
        || new.len() != 94
        || added
            != [
                "crates/editor-core/src/lua/session.rs",
                "crates/editor-core/src/session.rs",
                "data/session.json",
            ]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/lib.rs",
                "crates/editor-core/src/lua.rs",
                "crates/editor-core/src/lua/replay.rs",
                "crates/editor-core/src/lua/replay/declaration_edit.rs",
                "crates/editor-core/src/lua/replay/project_copy.rs",
                "crates/editor-core/src/lua/workspace_copy.rs",
                "crates/editor-core/src/workspace.rs",
            ]
    {
        return Err("Session editor differs from the reviewed typed drafts, inert observation routing and explicit source export; captured inputs and compiler profiles must remain unchanged".into());
    }
    Ok(())
}
fn before_legacy_monitor_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LEGACY_SESSION_MODEL) != LEGACY_SESSION_FROM
        || lua::source_hash(LEGACY_MONITOR_MODEL) != LEGACY_MONITOR_FROM
    {
        return Err(
            "No reviewed legacy-session transition to this exact model is available".into(),
        );
    }
    if from != LEGACY_SESSION_FROM {
        before_legacy_session_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(LEGACY_SESSION_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(LEGACY_MONITOR_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid preceding legacy-session model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid legacy-session model")?;
    let added = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 94
        || new.len() != 98
        || added
            != [
                "crates/editor-core/src/legacy.rs",
                "crates/editor-core/src/legacy_session.rs",
                "data/legacy-session.json",
                "data/session-v1.json",
            ]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/import.rs",
                "crates/editor-core/src/lib.rs",
                "crates/editor-core/src/session.rs",
                "crates/editor-core/src/workspace.rs",
                "data/session.json",
            ]
    {
        return Err("Legacy session editor differs from the reviewed source codec, additive session schema and restricted worker; captured inputs and compiler profiles must remain unchanged".into());
    }
    Ok(())
}
fn before_monitor_block_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LEGACY_MONITOR_MODEL) != LEGACY_MONITOR_FROM
        || lua::source_hash(MONITOR_BLOCK_MODEL) != MONITOR_BLOCK_FROM
    {
        return Err(
            "No reviewed legacy-monitor transition to this exact model is available".into(),
        );
    }
    if from != LEGACY_MONITOR_FROM {
        before_legacy_monitor_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(LEGACY_MONITOR_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(MONITOR_BLOCK_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid preceding monitor model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid legacy monitor model")?;
    let added = new
        .keys()
        .filter(|key| !old.contains_key(*key))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|key| new.get(*key) != Some(&old[*key]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 98
        || new.len() != 101
        || added
            != [
                "crates/editor-core/src/legacy_monitor.rs",
                "crates/editor-core/src/legacy_syntax.rs",
                "data/legacy-monitors.json",
            ]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/legacy.rs",
                "crates/editor-core/src/legacy_session.rs",
                "crates/editor-core/src/lib.rs",
                "crates/editor-core/src/monitor.rs",
                "crates/editor-core/src/workspace.rs",
            ]
    {
        return Err("Legacy monitor editing differs from its reviewed codec, shared lexer, operation schema and restricted worker; captured inputs and compiler observations must remain unchanged".into());
    }
    Ok(())
}
fn before_legacy_binding_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(MONITOR_BLOCK_MODEL) != MONITOR_BLOCK_FROM
        || lua::source_hash(LEGACY_BINDING_MODEL) != LEGACY_BINDING_FROM
    {
        return Err("No reviewed monitor-block transition to this exact model is available".into());
    }
    if from != MONITOR_BLOCK_FROM {
        before_monitor_block_transition(from)?;
    }
    let previous: serde_json::Value =
        serde_json::from_str(MONITOR_BLOCK_MODEL).map_err(|e| e.to_string())?;
    let current: serde_json::Value =
        serde_json::from_str(LEGACY_BINDING_MODEL).map_err(|e| e.to_string())?;
    let old = previous["inputs"]
        .as_object()
        .ok_or("Invalid preceding monitor model")?;
    let new = current["inputs"]
        .as_object()
        .ok_or("Invalid block monitor model")?;
    let added = new
        .keys()
        .filter(|key| !old.contains_key(*key))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let changed = old
        .keys()
        .filter(|key| new.get(*key) != Some(&old[*key]))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if old.len() != 101
        || new.len() != 103
        || added
            != [
                "crates/editor-core/src/legacy_monitor/blocks.rs",
                "data/legacy-monitors-v1.json",
            ]
        || changed
            != [
                "crates/editor-core/src/legacy_monitor.rs",
                "crates/editor-core/src/monitor.rs",
                "crates/editor-core/src/workspace.rs",
                "data/legacy-monitors.json",
            ]
    {
        return Err("Monitor block editing differs from its reviewed source codec, additive operation and schema compatibility; captured inputs and compiler observations must remain unchanged".into());
    }
    Ok(())
}
fn before_binding_variables_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LEGACY_BINDING_MODEL) != LEGACY_BINDING_FROM
        || lua::source_hash(BINDING_VARIABLES_MODEL) != BINDING_VARIABLES_FROM
    {
        return Err("No reviewed legacy binding transition to this model is available".into());
    }
    if from != LEGACY_BINDING_FROM {
        before_legacy_binding_transition(from)?;
    }
    let old: serde_json::Value =
        serde_json::from_str(LEGACY_BINDING_MODEL).map_err(|e| e.to_string())?;
    let new: serde_json::Value =
        serde_json::from_str(BINDING_VARIABLES_MODEL).map_err(|e| e.to_string())?;
    let old = old["inputs"]
        .as_object()
        .ok_or("Invalid preceding binding model")?;
    let new = new["inputs"]
        .as_object()
        .ok_or("Invalid legacy binding model")?;
    let added: Vec<_> = new
        .keys()
        .filter(|key| !old.contains_key(*key))
        .map(String::as_str)
        .collect();
    let changed: Vec<_> = old
        .keys()
        .filter(|key| new.get(*key) != Some(&old[*key]))
        .map(String::as_str)
        .collect();
    if old.len() != 103
        || new.len() != 105
        || added
            != [
                "crates/editor-core/src/legacy_binding.rs",
                "data/legacy-bindings.json",
            ]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/binding.rs",
                "crates/editor-core/src/legacy.rs",
                "crates/editor-core/src/lib.rs",
                "crates/editor-core/src/lua/replay/declaration_edit/submap.rs",
                "crates/editor-core/src/workspace.rs",
            ]
    {
        return Err("Legacy binding editing differs from its reviewed native codec, additive draft/history/source identities and restricted worker; captured inputs and compiler observations must remain unchanged".into());
    }
    Ok(())
}
fn before_legacy_workspace_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(BINDING_VARIABLES_MODEL) != BINDING_VARIABLES_FROM
        || lua::source_hash(LEGACY_WORKSPACE_MODEL) != LEGACY_WORKSPACE_FROM
    {
        return Err(
            "No reviewed local-variable binding transition to this model is available".into(),
        );
    }
    if from != BINDING_VARIABLES_FROM {
        before_binding_variables_transition(from)?;
    }
    let old: serde_json::Value =
        serde_json::from_str(BINDING_VARIABLES_MODEL).map_err(|e| e.to_string())?;
    let new: serde_json::Value =
        serde_json::from_str(LEGACY_WORKSPACE_MODEL).map_err(|e| e.to_string())?;
    let old = old["inputs"]
        .as_object()
        .ok_or("Invalid preceding binding model")?;
    let new = new["inputs"]
        .as_object()
        .ok_or("Invalid variable binding model")?;
    let added: Vec<_> = new
        .keys()
        .filter(|key| !old.contains_key(*key))
        .map(String::as_str)
        .collect();
    let changed: Vec<_> = old
        .keys()
        .filter(|key| new.get(*key) != Some(&old[*key]))
        .map(String::as_str)
        .collect();
    if old.len() != 105
        || new.len() != 108
        || added
            != [
                "crates/editor-core/src/legacy_binding/fields.rs",
                "crates/editor-core/src/legacy_binding/variables.rs",
                "data/legacy-bindings-v1.json",
            ]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/legacy.rs",
                "crates/editor-core/src/legacy_binding.rs",
                "crates/editor-core/src/workspace.rs",
                "data/legacy-bindings.json",
            ]
    {
        return Err("Local-variable binding editing differs from its reviewed bounded source resolver, field/reference preservation, explicit view mode and restricted worker; captured inputs and existing compiler observations must remain unchanged".into());
    }
    Ok(())
}
fn before_legacy_animation_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LEGACY_WORKSPACE_MODEL) != LEGACY_WORKSPACE_FROM
        || lua::source_hash(LEGACY_ANIMATION_MODEL) != LEGACY_ANIMATION_FROM
    {
        return Err("No reviewed legacy workspace transition to this model is available".into());
    }
    if from != LEGACY_WORKSPACE_FROM {
        before_legacy_workspace_transition(from)?;
    }
    let old: serde_json::Value =
        serde_json::from_str(LEGACY_WORKSPACE_MODEL).map_err(|e| e.to_string())?;
    let new: serde_json::Value =
        serde_json::from_str(LEGACY_ANIMATION_MODEL).map_err(|e| e.to_string())?;
    let old = old["inputs"]
        .as_object()
        .ok_or("Invalid preceding workspace model")?;
    let new = new["inputs"].as_object().ok_or("Invalid workspace model")?;
    let added: Vec<_> = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect();
    let changed: Vec<_> = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect();
    if old.len() != 108
        || new.len() != 110
        || added
            != [
                "crates/editor-core/src/legacy_workspace.rs",
                "data/legacy-workspaces.json",
            ]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/legacy.rs",
                "crates/editor-core/src/lib.rs",
                "crates/editor-core/src/workspace.rs",
                "crates/editor-core/src/workspace_rule.rs",
            ]
    {
        return Err("Legacy workspace editing differs from its reviewed inert native codec, additive source identities and restricted worker; captured inputs and compiler observations must remain unchanged".into());
    }
    Ok(())
}
fn before_legacy_gesture_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LEGACY_ANIMATION_MODEL) != LEGACY_ANIMATION_FROM
        || lua::source_hash(LEGACY_GESTURE_MODEL) != LEGACY_GESTURE_FROM
    {
        return Err("No reviewed native animation transition to this model is available".into());
    }
    if from != LEGACY_ANIMATION_FROM {
        before_legacy_animation_transition(from)?;
    }
    let old: serde_json::Value =
        serde_json::from_str(LEGACY_ANIMATION_MODEL).map_err(|e| e.to_string())?;
    let new: serde_json::Value =
        serde_json::from_str(LEGACY_GESTURE_MODEL).map_err(|e| e.to_string())?;
    let old = old["inputs"]
        .as_object()
        .ok_or("Invalid preceding animation model")?;
    let new = new["inputs"].as_object().ok_or("Invalid animation model")?;
    let added: Vec<_> = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect();
    let changed: Vec<_> = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect();
    if old.len() != 110
        || new.len() != 112
        || added
            != [
                "crates/editor-core/src/legacy_animation.rs",
                "data/legacy-animations.json",
            ]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/animation.rs",
                "crates/editor-core/src/legacy.rs",
                "crates/editor-core/src/legacy_syntax.rs",
                "crates/editor-core/src/lib.rs",
                "crates/editor-core/src/lua.rs",
                "crates/editor-core/src/workspace.rs",
            ]
    {
        return Err("Native animation editing differs from its reviewed inert category codec, separate registry/provenance, additive markers and restricted worker; captured inputs and existing compiler observations must remain exact".into());
    }
    Ok(())
}
fn before_legacy_device_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LEGACY_GESTURE_MODEL) != LEGACY_GESTURE_FROM
        || lua::source_hash(LEGACY_DEVICE_MODEL) != LEGACY_DEVICE_FROM
    {
        return Err("No reviewed native gesture transition to this model is available".into());
    }
    if from != LEGACY_GESTURE_FROM {
        before_legacy_gesture_transition(from)?;
    }
    let old: serde_json::Value =
        serde_json::from_str(LEGACY_GESTURE_MODEL).map_err(|e| e.to_string())?;
    let new: serde_json::Value =
        serde_json::from_str(LEGACY_DEVICE_MODEL).map_err(|e| e.to_string())?;
    let old = old["inputs"]
        .as_object()
        .ok_or("Invalid preceding gesture model")?;
    let new = new["inputs"].as_object().ok_or("Invalid gesture model")?;
    let added: Vec<_> = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect();
    let changed: Vec<_> = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect();
    if old.len() != 112
        || new.len() != 114
        || added
            != [
                "crates/editor-core/src/legacy_gesture.rs",
                "data/legacy-gestures.json",
            ]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/gesture.rs",
                "crates/editor-core/src/legacy.rs",
                "crates/editor-core/src/lib.rs",
                "crates/editor-core/src/lua.rs",
                "crates/editor-core/src/workspace.rs",
            ]
    {
        return Err("Native gestures differ from their reviewed inert codec, explicit native dispatcher/provenance, additive markers and restricted worker; captured inputs and compiler observations must remain exact".into());
    }
    Ok(())
}
fn before_legacy_rule_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LEGACY_DEVICE_MODEL) != LEGACY_DEVICE_FROM
        || lua::source_hash(LEGACY_RULE_MODEL) != LEGACY_RULE_FROM
    {
        return Err("No reviewed native device transition to this model is available".into());
    }
    if from != LEGACY_DEVICE_FROM {
        before_legacy_device_transition(from)?;
    }
    let old: serde_json::Value =
        serde_json::from_str(LEGACY_DEVICE_MODEL).map_err(|e| e.to_string())?;
    let new: serde_json::Value =
        serde_json::from_str(LEGACY_RULE_MODEL).map_err(|e| e.to_string())?;
    let old = old["inputs"]
        .as_object()
        .ok_or("Invalid preceding device model")?;
    let new = new["inputs"].as_object().ok_or("Invalid device model")?;
    let added: Vec<_> = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect();
    let changed: Vec<_> = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect();
    if old.len() != 114
        || new.len() != 117
        || added
            != [
                "crates/editor-core/src/legacy_blocks.rs",
                "crates/editor-core/src/legacy_device.rs",
                "data/legacy-devices.json",
            ]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/device.rs",
                "crates/editor-core/src/legacy.rs",
                "crates/editor-core/src/legacy_monitor/blocks.rs",
                "crates/editor-core/src/lib.rs",
                "crates/editor-core/src/workspace.rs",
            ]
    {
        return Err("Native devices differ from their reviewed shared block scanner, native value/provenance codec, additive markers and restricted worker; captured inputs and compiler observations must remain exact".into());
    }
    Ok(())
}
fn before_legacy_variable_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LEGACY_RULE_MODEL) != LEGACY_RULE_FROM
        || lua::source_hash(LEGACY_VARIABLE_MODEL) != LEGACY_VARIABLE_FROM
    {
        return Err("No reviewed native rule transition to this model is available".into());
    }
    if from != LEGACY_RULE_FROM {
        before_legacy_rule_transition(from)?;
    }
    let old: serde_json::Value =
        serde_json::from_str(LEGACY_RULE_MODEL).map_err(|e| e.to_string())?;
    let new: serde_json::Value =
        serde_json::from_str(LEGACY_VARIABLE_MODEL).map_err(|e| e.to_string())?;
    let old = old["inputs"]
        .as_object()
        .ok_or("Invalid preceding rule model")?;
    let new = new["inputs"].as_object().ok_or("Invalid rule model")?;
    let added: Vec<_> = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect();
    let changed: Vec<_> = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect();
    if old.len() != 117
        || new.len() != 119
        || added
            != [
                "crates/editor-core/src/legacy_rule.rs",
                "data/legacy-rules.json",
            ]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/legacy.rs",
                "crates/editor-core/src/lib.rs",
                "crates/editor-core/src/rule.rs",
                "crates/editor-core/src/workspace.rs",
            ]
    {
        return Err("Native rules differ from reviewed native string/order provenance, combined source codec, additive markers and restricted worker; captured inputs and compiler observations must remain exact".into());
    }
    Ok(())
}
fn before_legacy_include_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LEGACY_VARIABLE_MODEL) != LEGACY_VARIABLE_FROM
        || lua::source_hash(LEGACY_INCLUDE_MODEL) != LEGACY_INCLUDE_FROM
    {
        return Err("No reviewed native variable transition to this model is available".into());
    }
    if from != LEGACY_VARIABLE_FROM {
        before_legacy_variable_transition(from)?;
    }
    let old: serde_json::Value =
        serde_json::from_str(LEGACY_VARIABLE_MODEL).map_err(|e| e.to_string())?;
    let new: serde_json::Value =
        serde_json::from_str(LEGACY_INCLUDE_MODEL).map_err(|e| e.to_string())?;
    let old = old["inputs"]
        .as_object()
        .ok_or("Invalid preceding variable model")?;
    let new = new["inputs"].as_object().ok_or("Invalid variable model")?;
    let added: Vec<_> = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect();
    let changed: Vec<_> = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect();
    if old.len() != 119
        || new.len() != 121
        || added
            != [
                "crates/editor-core/src/legacy_variables.rs",
                "data/legacy-variables.json",
            ]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/legacy.rs",
                "crates/editor-core/src/legacy_session.rs",
                "crates/editor-core/src/lib.rs",
                "crates/editor-core/src/workspace.rs",
            ]
    {
        return Err("Native variables differ from reviewed definition editing, additive private native source revisions, combined source materialization and restricted worker; captured inputs and compiler observations must remain exact".into());
    }
    Ok(())
}
fn before_legacy_capture_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LEGACY_INCLUDE_MODEL) != LEGACY_INCLUDE_FROM
        || lua::source_hash(LEGACY_CAPTURE_MODEL) != LEGACY_CAPTURE_FROM
    {
        return Err("No reviewed native include transition to this model is available".into());
    }
    if from != LEGACY_INCLUDE_FROM {
        before_legacy_include_transition(from)?;
    }
    let old: serde_json::Value =
        serde_json::from_str(LEGACY_INCLUDE_MODEL).map_err(|e| e.to_string())?;
    let new: serde_json::Value =
        serde_json::from_str(LEGACY_CAPTURE_MODEL).map_err(|e| e.to_string())?;
    let old = old["inputs"]
        .as_object()
        .ok_or("Invalid preceding include model")?;
    let new = new["inputs"].as_object().ok_or("Invalid include model")?;
    let added: Vec<_> = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect();
    let changed: Vec<_> = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect();
    if old.len() != 121
        || new.len() != 122
        || added != ["crates/editor-core/src/legacy_includes.rs"]
        || changed
            != [
                "crates/editor-app/src/worker.rs",
                "crates/editor-core/src/legacy_variables.rs",
                "crates/editor-core/src/lib.rs",
            ]
    {
        return Err(
            "The native include writer differs from the reviewed source-edit transition.".into(),
        );
    }
    Ok(())
}
fn before_linked_edit_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LEGACY_CAPTURE_MODEL) != LEGACY_CAPTURE_FROM
        || lua::source_hash(LINKED_EDIT_MODEL) != LINKED_EDIT_FROM
    {
        return Err("No reviewed native linked file transition to this model is available".into());
    }
    if from != LEGACY_CAPTURE_FROM {
        before_legacy_capture_transition(from)?;
    }
    let old: serde_json::Value =
        serde_json::from_str(LEGACY_CAPTURE_MODEL).map_err(|e| e.to_string())?;
    let new: serde_json::Value =
        serde_json::from_str(LINKED_EDIT_MODEL).map_err(|e| e.to_string())?;
    let old = old["inputs"]
        .as_object()
        .ok_or("Invalid preceding capture model")?;
    let new = new["inputs"].as_object().ok_or("Invalid capture model")?;
    let added: Vec<_> = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect();
    let changed: Vec<_> = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect();
    if old.len() != 122
        || new.len() != 123
        || added != ["crates/editor-core/src/legacy_includes/captures.rs"]
        || changed
            != [
                "crates/editor-core/src/legacy_includes.rs",
                "crates/editor-core/src/workspace.rs",
            ]
    {
        return Err(
            "The native linked-file snapshot model differs from its reviewed transition.".into(),
        );
    }
    Ok(())
}
fn before_legacy_tree_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LINKED_EDIT_MODEL) != LINKED_EDIT_FROM
        || lua::source_hash(LEGACY_TREE_MODEL) != LEGACY_TREE_FROM
    {
        return Err("No reviewed native linked file transition to this model is available".into());
    }
    if from != LINKED_EDIT_FROM {
        before_linked_edit_transition(from)?;
    }
    let old: serde_json::Value =
        serde_json::from_str(LINKED_EDIT_MODEL).map_err(|e| e.to_string())?;
    let new: serde_json::Value =
        serde_json::from_str(LEGACY_TREE_MODEL).map_err(|e| e.to_string())?;
    let old = old["inputs"]
        .as_object()
        .ok_or("Invalid preceding capture model")?;
    let new = new["inputs"].as_object().ok_or("Invalid capture model")?;
    let added: Vec<_> = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect();
    let changed: Vec<_> = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect();
    if old.len() != 123
        || new.len() != 123
        || !added.is_empty()
        || changed
            != [
                "crates/editor-core/src/legacy_includes/captures.rs",
                "crates/editor-core/src/workspace.rs",
            ]
    {
        return Err("The linked-file revision model differs from its reviewed transition.".into());
    }
    Ok(())
}
fn before_native_trace_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LEGACY_TREE_MODEL) != LEGACY_TREE_FROM
        || lua::source_hash(NATIVE_TRACE_MODEL) != NATIVE_TRACE_FROM
    {
        return Err("No reviewed native folder export transition is available".into());
    }
    if from != LEGACY_TREE_FROM {
        before_legacy_tree_transition(from)?;
    }
    let old: serde_json::Value =
        serde_json::from_str(LEGACY_TREE_MODEL).map_err(|e| e.to_string())?;
    let new: serde_json::Value =
        serde_json::from_str(NATIVE_TRACE_MODEL).map_err(|e| e.to_string())?;
    let old = old["inputs"].as_object().ok_or("Invalid prior model")?;
    let new = new["inputs"].as_object().ok_or("Invalid current model")?;
    let added: Vec<_> = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect();
    let changed: Vec<_> = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect();
    if old.len() != 123
        || new.len() != 124
        || added != ["crates/editor-core/src/legacy_includes/project_copy.rs"]
        || changed != ["crates/editor-core/src/legacy_includes.rs"]
    {
        return Err("The native folder export model differs from its reviewed transition.".into());
    }
    Ok(())
}
fn before_ordered_variables_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(NATIVE_TRACE_MODEL) != NATIVE_TRACE_FROM
        || lua::source_hash(ORDERED_VARIABLES_MODEL) != ORDERED_VARIABLES_FROM
    {
        return Err("No reviewed native assignment trace transition is available".into());
    }
    if from != NATIVE_TRACE_FROM {
        before_native_trace_transition(from)?;
    }
    let old: serde_json::Value =
        serde_json::from_str(NATIVE_TRACE_MODEL).map_err(|e| e.to_string())?;
    let new: serde_json::Value =
        serde_json::from_str(ORDERED_VARIABLES_MODEL).map_err(|e| e.to_string())?;
    let old = old["inputs"].as_object().ok_or("Invalid prior model")?;
    let new = new["inputs"].as_object().ok_or("Invalid current model")?;
    let added: Vec<_> = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect();
    let changed: Vec<_> = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect();
    if old.len() != 124
        || new.len() != 125
        || added != ["crates/editor-core/src/legacy_includes/effective.rs"]
        || changed
            != [
                "crates/editor-core/src/import.rs",
                "crates/editor-core/src/legacy_includes.rs",
                "crates/editor-core/src/legacy_includes/captures.rs",
            ]
    {
        return Err(
            "The native assignment trace model differs from its reviewed transition.".into(),
        );
    }
    Ok(())
}
fn before_review_fixes_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(ORDERED_VARIABLES_MODEL) != ORDERED_VARIABLES_FROM
        || lua::source_hash(REVIEW_FIXES_MODEL) != REVIEW_FIXES_FROM
    {
        return Err("No reviewed ordered native variable transition is available".into());
    }
    if from != ORDERED_VARIABLES_FROM {
        before_ordered_variables_transition(from)?;
    }
    let old: serde_json::Value =
        serde_json::from_str(ORDERED_VARIABLES_MODEL).map_err(|e| e.to_string())?;
    let new: serde_json::Value =
        serde_json::from_str(REVIEW_FIXES_MODEL).map_err(|e| e.to_string())?;
    let old = old["inputs"].as_object().ok_or("Invalid prior model")?;
    let new = new["inputs"].as_object().ok_or("Invalid current model")?;
    let added: Vec<_> = new
        .keys()
        .filter(|k| !old.contains_key(*k))
        .map(String::as_str)
        .collect();
    let changed: Vec<_> = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect();
    if old.len() != 125
        || new.len() != 126
        || added != ["crates/editor-core/src/legacy_includes/variables.rs"]
        || changed
            != [
                "crates/editor-core/src/legacy_includes.rs",
                "crates/editor-core/src/legacy_includes/captures.rs",
                "crates/editor-core/src/legacy_includes/effective.rs",
                "crates/editor-core/src/legacy_includes/project_copy.rs",
                "crates/editor-core/src/legacy_variables.rs",
            ]
    {
        return Err(
            "The ordered native variable model differs from its reviewed transition.".into(),
        );
    }
    Ok(())
}
/// Whether two pinned models list the same 126 inputs and differ in exactly
/// `changed`, in order.
fn only_changed(old: &str, new: &str, changed: &[&str]) -> Result<bool, String> {
    let old: serde_json::Value = serde_json::from_str(old).map_err(|e| e.to_string())?;
    let new: serde_json::Value = serde_json::from_str(new).map_err(|e| e.to_string())?;
    let old = old["inputs"].as_object().ok_or("Invalid prior model")?;
    let new = new["inputs"].as_object().ok_or("Invalid current model")?;
    let differing: Vec<_> = old
        .keys()
        .filter(|k| new.get(*k) != Some(&old[*k]))
        .map(String::as_str)
        .collect();
    Ok(old.len() == 126
        && new.len() == 126
        && !new.keys().any(|k| !old.contains_key(k))
        && differing == changed)
}
/// Studio-branch review fixes: hyprlang comment/gap import rules and a decoder guard.
fn before_number_colors_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(REVIEW_FIXES_MODEL) != REVIEW_FIXES_FROM
        || lua::source_hash(NUMBER_COLORS_MODEL) != NUMBER_COLORS_FROM
    {
        return Err("No reviewed studio review-fix transition is available".into());
    }
    if from != REVIEW_FIXES_FROM {
        before_review_fixes_transition(from)?;
    }
    if !only_changed(
        REVIEW_FIXES_MODEL,
        NUMBER_COLORS_MODEL,
        &[
            "crates/editor-core/src/import.rs",
            "crates/editor-core/src/lua.rs",
        ],
    )? {
        return Err("The studio review-fix model differs from its reviewed transition.".into());
    }
    Ok(())
}
/// Stock-example Lua support: number colors, declaration handles in locals,
/// small bind loops, `%` and integer concatenation; hyprlang boolean prefixes
/// and whole-line `#` comments; static `if`, `ipairs` and nested loops, bind tables
/// and helpers; source copies that expand loops repeating a changed family;
/// exported Lua with bare table keys and no empty bind options.
fn before_shadowing_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(NUMBER_COLORS_MODEL) != NUMBER_COLORS_FROM
        || lua::source_hash(SHADOWING_MODEL) != SHADOWING_FROM
    {
        return Err("No reviewed stock-example import transition is available".into());
    }
    if from != NUMBER_COLORS_FROM {
        before_number_colors_transition(from)?;
    }
    if !only_changed(
        NUMBER_COLORS_MODEL,
        SHADOWING_MODEL,
        &[
            "crates/editor-core/src/action.rs",
            "crates/editor-core/src/binding.rs",
            "crates/editor-core/src/import.rs",
            "crates/editor-core/src/lib.rs",
            "crates/editor-core/src/lua.rs",
            "crates/editor-core/src/lua/workspace_copy.rs",
            "crates/editor-core/src/rule.rs",
            "crates/editor-core/src/workspace_rule.rs",
        ],
    )? {
        return Err("The stock-example import model differs from its reviewed transition.".into());
    }
    Ok(())
}
/// Lua loop variables and helper parameters named like API globals (`hl`,
/// `ipairs`, `tostring`) leave the loop or helper opaque; rewritten native
/// session entries no longer end in a space unless a comment follows.
fn before_session_variables_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(SHADOWING_MODEL) != SHADOWING_FROM
        || lua::source_hash(SESSION_VARIABLES_MODEL) != SESSION_VARIABLES_FROM
    {
        return Err("No reviewed Lua shadowing transition is available".into());
    }
    if from != SHADOWING_FROM {
        before_shadowing_transition(from)?;
    }
    if !only_changed(
        SHADOWING_MODEL,
        SESSION_VARIABLES_MODEL,
        &[
            "crates/editor-core/src/legacy_session.rs",
            "crates/editor-core/src/lua.rs",
        ],
    )? {
        return Err("The Lua shadowing model differs from its reviewed transition.".into());
    }
    Ok(())
}
/// Native session entries take values from preceding `$name = value` lines,
/// as native binds do.
fn before_lua_format_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(SESSION_VARIABLES_MODEL) != SESSION_VARIABLES_FROM
        || lua::source_hash(LUA_FORMAT_MODEL) != LUA_FORMAT_FROM
    {
        return Err("No reviewed session-variable transition is available".into());
    }
    if from != SESSION_VARIABLES_FROM {
        before_session_variables_transition(from)?;
    }
    if !only_changed(
        SESSION_VARIABLES_MODEL,
        LUA_FORMAT_MODEL,
        &[
            "crates/editor-core/src/legacy_binding.rs",
            "crates/editor-core/src/legacy_binding/variables.rs",
            "crates/editor-core/src/legacy_session.rs",
        ],
    )? {
        return Err("The session-variable model differs from its reviewed transition.".into());
    }
    Ok(())
}
/// Lua `string.format` with `%s`/`%d`/`%x` conversions; Lua source copies keep
/// unchanged binds and rules that a replaced loop, branch or helper call also
/// declares.
fn before_lua_unbind_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LUA_FORMAT_MODEL) != LUA_FORMAT_FROM
        || lua::source_hash(LUA_UNBIND_MODEL) != LUA_UNBIND_FROM
    {
        return Err("No reviewed Lua format transition is available".into());
    }
    if from != LUA_FORMAT_FROM {
        before_lua_format_transition(from)?;
    }
    if !only_changed(
        LUA_FORMAT_MODEL,
        LUA_UNBIND_MODEL,
        &[
            "crates/editor-core/src/lua.rs",
            "crates/editor-core/src/lua/workspace_copy.rs",
        ],
    )? {
        return Err("The Lua format model differs from its reviewed transition.".into());
    }
    Ok(())
}
/// Binding drafts gain `hl.unbind` declarations (an overrides file removing
/// binds from earlier files), projected from Lua and kept by source copies.
fn before_lua_shared_slots_transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LUA_UNBIND_MODEL) != LUA_UNBIND_FROM
        || lua::source_hash(LUA_SHARED_SLOTS_MODEL) != LUA_SHARED_SLOTS_FROM
    {
        return Err("No reviewed Lua unbind transition is available".into());
    }
    if from != LUA_UNBIND_FROM {
        before_lua_unbind_transition(from)?;
    }
    if !only_changed(
        LUA_UNBIND_MODEL,
        LUA_SHARED_SLOTS_MODEL,
        &[
            "crates/editor-core/src/binding.rs",
            "crates/editor-core/src/lua.rs",
            "crates/editor-core/src/lua/replay/declaration_edit/submap.rs",
            "crates/editor-core/src/lua/workspace_copy.rs",
        ],
    )? {
        return Err("The Lua unbind model differs from its reviewed transition.".into());
    }
    Ok(())
}
/// Lua source copies rewrite a loop, branch or helper call that declares
/// two changed families once, and keep the scalar values a rewritten branch set.
fn transition(from: &str) -> Result<(), String> {
    if lua::source_hash(LUA_SHARED_SLOTS_MODEL) != LUA_SHARED_SLOTS_FROM
        || lua::source_hash(CURRENT) != TO
    {
        return Err("No reviewed Lua shared-slot transition is available".into());
    }
    if from != LUA_SHARED_SLOTS_FROM {
        before_lua_shared_slots_transition(from)?;
    }
    if !only_changed(
        LUA_SHARED_SLOTS_MODEL,
        CURRENT,
        &["crates/editor-core/src/lua/workspace_copy.rs"],
    )? {
        return Err("The Lua shared-slot model differs from its reviewed transition.".into());
    }
    Ok(())
}
pub(super) fn prepare(text: &str, catalogue: &[Setting]) -> Result<Prepared, String> {
    if text.len() > MAX_WORKSPACE_BYTES {
        return Err("Saved workspace exceeds 8 MiB".into());
    }
    let mut workspace: Workspace = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let previous = workspace
        .source_graph
        .as_ref()
        .ok_or("Workspace has no saved graph to migrate")?
        .schema_sha256
        .clone();
    transition(&previous)?;
    // Known old writer shape only. Whitespace/key order are immaterial, but
    // unknown/discarded payloads or changed numeric representations are refused.
    let raw: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if previous != PRIVATE_INPUTS
        && previous != CORRESPONDENCE
        && previous != RESOLUTION
        && previous != WORKSPACE_STATE
        && previous != COMPILER_EXTRACTION
        && previous != NUMERIC_CODEGEN
        && previous != NATIVE_ADMISSION
        && previous != WORKSPACE_COPY_FROM
        && previous != REGISTRATION_FROM
        && previous != DECLARATION_FROM
        && previous != STRUCTURE_FROM
        && previous != HEADER_FROM
        && previous != PROJECT_COPY_FROM
        && previous != SESSION_FROM
        && previous != LEGACY_SESSION_FROM
        && previous != LEGACY_MONITOR_FROM
        && previous != MONITOR_BLOCK_FROM
        && previous != LEGACY_BINDING_FROM
        && previous != LEGACY_DEVICE_FROM
        && previous != LEGACY_RULE_FROM
        && previous != LEGACY_VARIABLE_FROM
        && previous != LEGACY_INCLUDE_FROM
        && previous != LEGACY_CAPTURE_FROM
        && previous != LINKED_EDIT_FROM
        && previous != LEGACY_TREE_FROM
        && previous != NATIVE_TRACE_FROM
        && previous != ORDERED_VARIABLES_FROM
        && previous != REVIEW_FIXES_FROM
        && previous != LEGACY_GESTURE_FROM
        && previous != LEGACY_ANIMATION_FROM
        && previous != LEGACY_WORKSPACE_FROM
        && previous != BINDING_VARIABLES_FROM
        && raw["source_graph"].get("private").is_some()
    {
        return Err("Previous graph writers had no private input layer; new payloads cannot be introduced during migration".into());
    }
    if previous != NUMERIC_CODEGEN
        && previous != NATIVE_ADMISSION
        && previous != WORKSPACE_COPY_FROM
        && previous != REGISTRATION_FROM
        && previous != DECLARATION_FROM
        && previous != STRUCTURE_FROM
        && previous != HEADER_FROM
        && previous != PROJECT_COPY_FROM
        && previous != SESSION_FROM
        && previous != LEGACY_SESSION_FROM
        && previous != LEGACY_MONITOR_FROM
        && previous != MONITOR_BLOCK_FROM
        && previous != LEGACY_BINDING_FROM
        && previous != LEGACY_DEVICE_FROM
        && previous != LEGACY_RULE_FROM
        && previous != LEGACY_VARIABLE_FROM
        && previous != LEGACY_INCLUDE_FROM
        && previous != LEGACY_CAPTURE_FROM
        && previous != LINKED_EDIT_FROM
        && previous != LEGACY_TREE_FROM
        && previous != NATIVE_TRACE_FROM
        && previous != ORDERED_VARIABLES_FROM
        && previous != REVIEW_FIXES_FROM
        && previous != LEGACY_GESTURE_FROM
        && previous != LEGACY_ANIMATION_FROM
        && previous != LEGACY_WORKSPACE_FROM
        && previous != BINDING_VARIABLES_FROM
        && raw["source_graph"]["compiler"]
            .get("numeric_codegen")
            .is_some()
    {
        return Err("Previous compiler writers had no numeric observation; saved claims cannot supply a new compiler observation".into());
    }
    if serde_json::to_value(&workspace).map_err(|e| e.to_string())? != raw {
        return Err(
            "Saved workspace cannot be rebuilt without discarding an unrecognized representation"
                .into(),
        );
    }
    drop(raw);
    let graph = workspace
        .source_graph
        .as_mut()
        .ok_or("Workspace has no saved graph to migrate")?;
    let previous_compiler = graph.compiler.clone();
    let current_compiler = lua::replay::compiler_profile();
    let compiler_observation_renewed = previous != NUMERIC_CODEGEN
        && previous != NATIVE_ADMISSION
        && previous != WORKSPACE_COPY_FROM
        && previous != REGISTRATION_FROM
        && previous != DECLARATION_FROM
        && previous != STRUCTURE_FROM
        && previous != HEADER_FROM
        && previous != PROJECT_COPY_FROM
        && previous != SESSION_FROM
        && previous != LEGACY_SESSION_FROM
        && previous != LEGACY_MONITOR_FROM
        && previous != MONITOR_BLOCK_FROM
        && previous != LEGACY_BINDING_FROM
        && previous != LEGACY_DEVICE_FROM
        && previous != LEGACY_RULE_FROM
        && previous != LEGACY_VARIABLE_FROM
        && previous != LEGACY_INCLUDE_FROM
        && previous != LEGACY_CAPTURE_FROM
        && previous != LINKED_EDIT_FROM
        && previous != LEGACY_TREE_FROM
        && previous != NATIVE_TRACE_FROM
        && previous != ORDERED_VARIABLES_FROM
        && previous != REVIEW_FIXES_FROM
        && previous != LEGACY_GESTURE_FROM
        && previous != LEGACY_ANIMATION_FROM
        && previous != LEGACY_WORKSPACE_FROM
        && previous != BINDING_VARIABLES_FROM;
    let mut expected_compiler = current_compiler.clone();
    if compiler_observation_renewed {
        expected_compiler.numeric_codegen = None;
    }
    if previous_compiler != expected_compiler {
        return Err("Saved compiler differs from the reviewed current identity; this review cannot change compiler family, release or an existing numeric observation".into());
    }
    let mut summary = Summary {
        previous_model: previous.clone(),
        current_model: TO.into(),
        input_sha256: lua::source_hash(text),
        rebuilt_workspace_sha256: String::new(),
        captured_documents: workspace.sources.len(),
        private_revisions: graph.revisions.len(),
        resolution_inputs: graph.bindings.len(),
        private_documents: graph.private.sources.len(),
        private_resolution_inputs: graph.private.bindings.len(),
        archived_documents: graph.private.archived.len(),
        reanalysis_findings: 0,
        reanalysis_note: None,
        compiler_observation_renewed,
        compiler_numeric_mode_known: current_compiler
            .numeric_codegen
            .as_ref()
            .is_some_and(|p| p.zero_subtraction.is_some()),
    };
    graph.schema_sha256 = TO.into();
    graph.compiler = current_compiler;
    workspace.validate(catalogue)?;
    let graph = workspace.source_graph.as_ref().unwrap();
    let bundle = Bundle {
        graph: graph.clone(),
        sources: Arc::new(workspace.sources.clone()),
    };
    // Fresh restricted-worker replay verifies compiler identity, every reached
    // loader, captured view and private piece revision. No parser report was saved.
    let analysis = super::source_graph::restore(&bundle, &workspace.draft.version)?;
    summary.reanalysis_findings = analysis.report.logged_module_errors
        + usize::from(analysis.report.halt.is_some())
        + usize::from(analysis.blocked.is_some());
    summary.reanalysis_note = analysis.blocked.clone().or_else(|| analysis.report.halt.as_ref().map(|halt| match halt {
        lua::replay::Halt::NeedsResolution {..} => "Rebuilt analysis needs a dependency absent from the saved capture. Folder access has not been restored.".into(),
        lua::replay::Halt::Unresolved {..} => "Rebuilt analysis stopped at an unmodeled source operation.".into(),
        lua::replay::Halt::LuaError {..} => "Rebuilt analysis encountered a modeled Lua error.".into(),
        lua::replay::Halt::Budget {..} => "Rebuilt analysis reached a resource limit.".into(),
    }));
    let declaration_note = "Reanalysis now observes additional declaration families and immediate submap registration callbacks. Input callbacks and dispatchers are not executed. Newly reached dependencies may need explicit capture; saved folder access is not restored.";
    summary.reanalysis_note = Some(match summary.reanalysis_note.take() {
        Some(note) => format!("{note} {declaration_note}"),
        None => declaration_note.into(),
    });
    let saved = Arc::new(super::source_graph::Saved::new(
        bundle,
        &workspace.draft.version,
    )?);
    let rebuilt = workspace.to_json(catalogue)?;
    // Reversing the metadata change must recover the same decoded workspace.
    // This comparison also covers original bytes, private buffers/pieces, all
    // typed declarations, resolution inputs and source identity evidence.
    let mut reversed: Workspace = serde_json::from_slice(&rebuilt).map_err(|e| e.to_string())?;
    reversed.source_graph.as_mut().unwrap().schema_sha256 = previous;
    reversed.source_graph.as_mut().unwrap().compiler = previous_compiler;
    let before: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if serde_json::to_value(&reversed).map_err(|e| e.to_string())? != before {
        return Err("Migration changed saved data beyond the reviewed model metadata".into());
    }
    summary.rebuilt_workspace_sha256 =
        lua::source_hash(std::str::from_utf8(&rebuilt).map_err(|e| e.to_string())?);
    Ok(Prepared {
        workspace,
        graph: saved,
        summary,
    })
}
pub(super) fn check(path: PathBuf) -> Result<serde_json::Value, String> {
    if path.extension().is_none_or(|p| p != "hye") {
        return Err("Select one saved .hye workspace".into());
    }
    let (text, _) = storage::read_bounded(&path, MAX_WORKSPACE_BYTES)?;
    let prepared = prepare(&text, &hyprland_editor_core::catalogue())?;
    Ok(
        serde_json::json!({"scope":"reviewed-model-transition-and-current-static-reanalysis", "migration":prepared.summary, "original_paths_opened":false,"folder_access_restored":false,"runtime_verified":false,"saved_file_written":false,"needs_review_and_new_private_save":true}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reviewed_transition_pins_exact_monitor_differences_and_refuses_unreviewed_builds() {
        transition(FROM).unwrap();
        transition(FROM_PROJECTION).unwrap();
        transition(FROM_MIGRATION).unwrap();
        transition(BEFORE_MONITORS).unwrap();
        transition(MONITOR_VALUES).unwrap();
        transition(MONITOR_FIELDS).unwrap();
        transition(MONITOR_DECLARATIONS).unwrap();
        transition(MONITOR_LAYOUT).unwrap();
        transition(MONITOR_REVIEW).unwrap();
        transition(MIXED_REVIEW).unwrap();
        transition(TEXT_MERGE).unwrap();
        transition(COMPOSITION).unwrap();
        transition(PRIVATE_INPUTS).unwrap();
        transition(CORRESPONDENCE).unwrap();
        transition(RESOLUTION).unwrap();
        transition(WORKSPACE_STATE).unwrap();
        transition(COMPILER_EXTRACTION).unwrap();
        transition(NUMERIC_CODEGEN).unwrap();
        transition(NATIVE_ADMISSION).unwrap();
        transition(WORKSPACE_COPY_FROM).unwrap();
        transition(REGISTRATION_FROM).unwrap();
        transition(DECLARATION_FROM).unwrap();
        transition(STRUCTURE_FROM).unwrap();
        transition(HEADER_FROM).unwrap();
        transition(PROJECT_COPY_FROM).unwrap();
        transition(SESSION_FROM).unwrap();
        transition(LEGACY_SESSION_FROM).unwrap();
        transition(LEGACY_MONITOR_FROM).unwrap();
        transition(MONITOR_BLOCK_FROM).unwrap();
        transition(LEGACY_BINDING_FROM).unwrap();
        transition(BINDING_VARIABLES_FROM).unwrap();
        transition(LEGACY_WORKSPACE_FROM).unwrap();
        transition(LEGACY_ANIMATION_FROM).unwrap();
        transition(LEGACY_GESTURE_FROM).unwrap();
        transition(LEGACY_DEVICE_FROM).unwrap();
        transition(LEGACY_RULE_FROM).unwrap();
        transition(LEGACY_VARIABLE_FROM).unwrap();
        transition(LEGACY_INCLUDE_FROM).unwrap();
        transition(LEGACY_CAPTURE_FROM).unwrap();
        transition(LINKED_EDIT_FROM).unwrap();
        transition(LEGACY_TREE_FROM).unwrap();
        transition(NATIVE_TRACE_FROM).unwrap();
        transition(ORDERED_VARIABLES_FROM).unwrap();
        transition(REVIEW_FIXES_FROM).unwrap();
        transition(NUMBER_COLORS_FROM).unwrap();
        transition(SHADOWING_FROM).unwrap();
        transition(SESSION_VARIABLES_FROM).unwrap();
        transition(LUA_FORMAT_FROM).unwrap();
        transition(LUA_UNBIND_FROM).unwrap();
        transition(LUA_SHARED_SLOTS_FROM).unwrap();
        assert!(transition(&"0".repeat(64)).is_err());
        assert_ne!(FROM, TO);
        assert_eq!(lua::source_hash(CURRENT), TO);
    }
}
