//! Native (`hyprland.conf`) drafts tried live as one keyword batch.
//!
//! Only families whose keywords replace a value in place are sent: scalar
//! settings, animations with their curves, and single-line monitor rules.
//! Binds, window and workspace rules, gestures, devices and session entries
//! would be appended as duplicates, so they wait until the draft is saved.
use super::{family_changed, legacy_source, workflow, State};
use hyprland_editor_core::{workspace::Workspace, Setting};

pub(super) struct Plan {
    pub workspace: Workspace,
    /// Families with unsaved edits that this trial leaves out.
    pub held: Vec<&'static str>,
}

pub(super) fn plan(state: &State) -> Plan {
    let version = state.draft.version.as_str();
    let full = workflow::draft_workspace(state);
    let empty_bindings = hyprland_editor_core::binding::Draft::default();
    let held = [
        (
            "binds",
            family_changed(
                &state.bindings,
                &state.saved_bindings,
                version,
                &empty_bindings,
                |b| b,
            ),
        ),
        (
            "window rules",
            family_changed(
                &state.rules,
                &state.saved_rules,
                version,
                &[][..],
                Vec::as_slice,
            ),
        ),
        (
            "workspace rules",
            family_changed(
                &state.workspace_rules,
                &state.saved_workspace_rules,
                version,
                &[][..],
                Vec::as_slice,
            ),
        ),
        (
            "gestures",
            family_changed(
                &state.gestures,
                &state.saved_gestures,
                version,
                &[][..],
                |g| g.declarations.as_slice(),
            ),
        ),
        (
            "devices",
            family_changed(
                &state.devices,
                &state.saved_devices,
                version,
                &[][..],
                Vec::as_slice,
            ),
        ),
        (
            "startup entries",
            family_changed(
                &state.session,
                &state.saved_session,
                version,
                &[][..],
                |d| d.entries.as_slice(),
            ),
        ),
    ]
    .into_iter()
    .filter_map(|(name, changed)| changed.then_some(name))
    .collect();
    Plan {
        workspace: Workspace::new(full.draft)
            .with_monitors(full.monitors)
            .with_animations(full.animations),
        held,
    }
}

/// Render through the reviewed native encoder on an empty document, then
/// flatten its `section { key = value }` blocks into `section:key = value`.
pub(super) fn keywords(workspace: &Workspace, catalogue: &[Setting]) -> Result<String, String> {
    let empty = legacy_source::Document::new(String::new(), catalogue)?;
    flatten(&empty.edited_copy(workspace)?)
}

fn flatten(text: &str) -> Result<String, String> {
    let mut path: Vec<&str> = vec![];
    let mut out = String::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(section) = line.strip_suffix('{') {
            let section = section.trim();
            if path.is_empty() && section == "monitorv2" {
                return Err("Monitor blocks can't be tried live yet. Save to apply them.".into());
            }
            path.push(section);
            continue;
        }
        if line == "}" {
            path.pop().ok_or("Unbalanced native block")?;
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or("Generated native line has no '='")?;
        path.push(key.trim());
        out.push_str(&format!("{} = {}\n", path.join(":"), value.trim()));
        path.pop();
    }
    if !path.is_empty() {
        return Err("Unbalanced native block".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyprland_editor_core::{Draft, Value, BASELINE};

    #[test]
    fn flattens_nested_sections_into_keyword_paths() {
        let text = "# draft\ngeneral {\n    gaps_in = 5\n}\ndecoration {\n  blur {\n    enabled = true\n  }\n}\nbezier = ease, 0.2, 0, 0, 1\n";
        assert_eq!(
            flatten(text).unwrap(),
            "general:gaps_in = 5\ndecoration:blur:enabled = true\nbezier = ease, 0.2, 0, 0, 1\n"
        );
        assert!(flatten("general {\n").is_err());
        assert!(flatten("monitorv2 {\n output = DP-1\n}\n").is_err());
    }

    #[test]
    fn renders_settings_from_an_empty_native_document() {
        let catalogue = hyprland_editor_core::catalogue();
        let mut draft = Draft::new(BASELINE);
        draft
            .values
            .insert("general:border_size".into(), Value::Int(3));
        let lines = keywords(&Workspace::new(draft), &catalogue).unwrap();
        assert_eq!(lines, "general:border_size = 3\n");
    }
}
