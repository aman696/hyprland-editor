//! Prepare a complete single-source review from graphical workspace drafts.
//! Source is never invoked and this module has no filesystem or compositor API.
use super::{named, parse, syntax_tree, text, LuaReport};
use crate::{
    workspace::{SourceLanguage, Workspace},
    Setting, MAX_DOCUMENT_BYTES,
};
use std::ops::Range;
use tree_sitter::Node;

struct Family {
    names: &'static [&'static str],
    canonical: String,
}

fn families(report: &LuaReport) -> Result<Vec<Family>, String> {
    let version = &report.draft.version;
    Ok(vec![
        Family {
            names: &["hl.env", "hl.exec_cmd", "hl.on", "hl.permission"],
            canonical: report.session.export_lua(version)?,
        },
        Family {
            names: &["hl.monitor"],
            canonical: crate::monitor::export_lua(&report.monitors, version)?,
        },
        Family {
            names: &["hl.device"],
            canonical: crate::device::export_lua(&report.devices, version)?,
        },
        Family {
            names: &["hl.bind", "hl.define_submap", "hl.unbind"],
            canonical: report.bindings.export_lua(version)?,
        },
        Family {
            names: &["hl.workspace_rule"],
            canonical: crate::workspace_rule::export_lua(&report.workspace_rules, version)?,
        },
        Family {
            names: &["hl.window_rule", "hl.layer_rule"],
            canonical: crate::rule::export_lua(&report.rules, version)?,
        },
        Family {
            names: &["hl.curve", "hl.animation"],
            canonical: report.animations.export_lua(version)?,
        },
        Family {
            names: &["hl.gesture"],
            canonical: report.gestures.export_lua(version)?,
        },
    ])
}

fn selected<'a>(
    node: Node<'a>,
    source: &str,
    names: &[&str],
    output: &mut Vec<Node<'a>>,
) -> Result<(), String> {
    let mut pending = vec![node];
    let mut visited = 0;
    while let Some(node) = pending.pop() {
        visited += 1;
        if visited > 8192 {
            return Err("Source declaration traversal exceeds its limit".into());
        }
        match node.kind() {
            "chunk" | "block" => pending.extend(named(node).into_iter().rev()),
            "do_statement" => {
                if let Some(body) = node.child_by_field_name("body") {
                    pending.push(body);
                }
            }
            "function_call"
                if node
                    .child_by_field_name("name")
                    .is_some_and(|name| names.contains(&text(name, source))) =>
            {
                output.push(node)
            }
            // `local handle = hl.bind(...)`: in a fully static file nothing
            // executable reads the handle, so the declaration is a slot.
            "variable_declaration" if handle_call(node, source, names).is_some() => {
                output.push(node)
            }
            _ => {}
        }
    }
    Ok(())
}

/// The family call a `local name = hl.bind(...)` declaration holds.
fn handle_call<'a>(node: Node<'a>, source: &str, names: &[&str]) -> Option<Node<'a>> {
    let assignment = named(node)
        .into_iter()
        .find(|n| n.kind() == "assignment_statement")?;
    let parts = named(assignment);
    let vars = parts.iter().find(|n| n.kind() == "variable_list")?;
    let values = parts.iter().find(|n| n.kind() == "expression_list")?;
    let ([_], [value]) = (&named(*vars)[..], &named(*values)[..]) else {
        return None;
    };
    (value.kind() == "function_call"
        && value
            .child_by_field_name("name")
            .is_some_and(|name| names.contains(&text(name, source))))
    .then_some(*value)
}

/// Top-level statements that may declare this family indirectly: loops, `if`
/// blocks and calls to local helper functions. Their weights are counted by
/// reparsing without them.
fn indirect_statements<'a>(node: Node<'a>, source: &str) -> Result<Vec<Node<'a>>, String> {
    let mut found = vec![];
    let mut pending = vec![node];
    let mut visited = 0;
    while let Some(node) = pending.pop() {
        visited += 1;
        if visited > 8192 {
            return Err("Source declaration traversal exceeds its limit".into());
        }
        match node.kind() {
            "chunk" | "block" => pending.extend(named(node).into_iter().rev()),
            "do_statement" => pending.extend(node.child_by_field_name("body")),
            "for_statement" | "if_statement" => found.push(node),
            "function_call"
                if node.child_by_field_name("name").is_some_and(|name| {
                    name.kind() == "identifier" && text(name, source) != "require"
                }) =>
            {
                found.push(node)
            }
            _ => {}
        }
    }
    found.sort_by_key(|node| node.start_byte());
    Ok(found)
}

fn rendered_statements(source: &str, names: &[&str]) -> Result<Vec<String>, String> {
    let tree = syntax_tree(source)?;
    let mut calls = vec![];
    selected(tree.root_node(), source, names, &mut calls)?;
    if named(tree.root_node())
        .iter()
        .any(|node| node.kind() != "function_call")
    {
        return Err("A declaration serializer produced an unexpected statement".into());
    }
    if calls.len() != named(tree.root_node()).len() {
        return Err("A declaration serializer produced a different feature family".into());
    }
    Ok(calls
        .into_iter()
        .map(|node| text(node, source).to_owned())
        .collect())
}

fn scalar_copy(
    source: &str,
    before: &LuaReport,
    workspace: &Workspace,
    catalogue: &[Setting],
) -> Result<String, String> {
    use super::replay::scalar_edit::layout::erase_tokens;
    let draft = &workspace.draft;
    let tree = syntax_tree(source)?;
    let mut edits = Vec::<(Range<usize>, String)>::new();
    let mut separators = std::collections::BTreeSet::new();
    let mut inserted = String::new();
    let changed_presence = before
        .draft
        .values
        .keys()
        .any(|key| !draft.values.contains_key(key))
        || draft
            .values
            .keys()
            .any(|key| !before.draft.values.contains_key(key));
    if changed_presence && (before.opaque_effects || !before.diagnostics.is_empty()) {
        return Err("Adding or removing scalar source fields needs a fully recognized static file. Save the project to retain edits to unresolved source.".into());
    }
    for key in before
        .draft
        .values
        .keys()
        .filter(|key| !draft.values.contains_key(*key))
    {
        for declaration in before
            .declarations
            .iter()
            .filter(|declaration| &declaration.id == key)
        {
            if declaration.value.is_none() {
                return Err(
                    "An unresolved declaration cannot be removed from this source copy.".into(),
                );
            }
            let value = tree
                .root_node()
                .descendant_for_byte_range(declaration.span.start, declaration.span.end)
                .filter(|node| node.byte_range() == declaration.span)
                .ok_or("Scalar expression span is not an exact syntax node")?;
            let field = value
                .parent()
                .filter(|node| {
                    node.kind() == "field" && node.child_by_field_name("value") == Some(value)
                })
                .ok_or("Scalar expression has no independent table field")?;
            edits.push((field.byte_range(), erase_tokens(field, source)?));
            let mut following = field.next_sibling();
            while following.is_some_and(|node| node.kind() == "comment") {
                following = following.unwrap().next_sibling();
            }
            let mut previous = field.prev_sibling();
            while previous.is_some_and(|node| node.kind() == "comment") {
                previous = previous.unwrap().prev_sibling();
            }
            if let Some(separator) = following
                .filter(|node| matches!(node.kind(), "," | ";"))
                .or_else(|| previous.filter(|node| matches!(node.kind(), "," | ";")))
            {
                separators.insert((separator.start_byte(), separator.end_byte()));
            }
        }
    }
    for (key, value) in &draft.values {
        if serde_json::to_vec(&before.draft.values.get(key)).map_err(|error| error.to_string())?
            == serde_json::to_vec(&Some(value)).map_err(|error| error.to_string())?
        {
            continue;
        }
        if let Some(declaration) = before
            .declarations
            .iter()
            .rev()
            .find(|declaration| declaration.id == *key)
        {
            if declaration.value.is_none() {
                return Err(
                    "An unresolved scalar expression cannot be replaced in this source copy."
                        .into(),
                );
            }
            let node = tree
                .root_node()
                .descendant_for_byte_range(declaration.span.start, declaration.span.end)
                .filter(|node| node.byte_range() == declaration.span)
                .ok_or("Scalar expression span is not an exact syntax node")?;
            edits.push((
                declaration.span.clone(),
                format!("{}{}", value.lua(), erase_tokens(node, source)?),
            ));
        } else {
            let setting = catalogue
                .iter()
                .find(|setting| setting.version == draft.version && setting.id == *key)
                .ok_or("Unknown scalar setting")?;
            inserted.push_str(&format!(
                "    [{}] = {},\n",
                crate::quote_lua(&setting.lua_key),
                value.lua()
            ));
        }
    }
    edits.extend(
        separators
            .into_iter()
            .map(|(start, end)| (start..end, String::new())),
    );
    edits.sort_by_key(|(range, _)| range.start);
    if edits.windows(2).any(|pair| pair[0].0.end > pair[1].0.start) {
        return Err("Scalar source edits overlap; no copy was produced.".into());
    }
    let mut copy = source.to_owned();
    for (range, replacement) in edits.into_iter().rev() {
        copy.replace_range(range, &replacement);
    }
    if !inserted.is_empty() {
        copy.push_str(&format!("\nhl.config({{\n{inserted}}})\n"));
    }
    Ok(copy)
}

/// A statement a source copy rewrites: the declarations that replace it.
struct Piece {
    range: Range<usize>,
    /// A handle declaration's `local name = `.
    prefix: String,
    indent: String,
    /// The changed families' declarations, in family order.
    statements: Vec<String>,
    /// Unchanged families' declarations the statement produced.
    others: Vec<String>,
    /// `[key] = value` for the scalar values only this statement set.
    scalars: Vec<String>,
    comments: Vec<String>,
    /// Code follows the statement on its last line.
    code_follows: bool,
}

impl Piece {
    fn render(&self) -> String {
        let mut lines: Vec<String> = self.statements.clone();
        lines.extend(self.others.iter().cloned());
        if !self.scalars.is_empty() {
            lines.push(format!("hl.config({{ {} }})", self.scalars.join(", ")));
        }
        let separator = format!("\n{}", self.indent);
        let mut replacement = match lines.is_empty() {
            true => String::new(),
            false => format!("{}{}", self.prefix, lines.join(&separator)),
        };
        // A line comment ends its line when code follows the slot on that line.
        if !self.comments.is_empty() {
            if !replacement.is_empty() {
                replacement.push_str(&separator);
            }
            replacement.push_str(&self.comments.join(&separator));
            if self.code_follows {
                replacement.push_str(&separator);
            }
        }
        replacement
    }
}

/// This prepares an immutable review only; it never publishes a configuration.
pub fn prepare(workspace: &Workspace, catalogue: &[Setting]) -> Result<String, String> {
    workspace.validate(catalogue)?;
    if workspace.source_graph.is_some() || workspace.sources.len() != 1 {
        return Err(
            "Combined source copies currently require a single retained source file.".into(),
        );
    }
    let root = workspace.root().ok_or("Source snapshot required")?;
    if root.language != SourceLanguage::Lua {
        return Err("Use the legacy source-copy workflow for .conf files.".into());
    }
    let version = &workspace.draft.version;
    // Independently reconstruct this report. Saved/UI reports cannot select spans.
    let original = parse(&root.content, version, catalogue)?;
    let before = families(&original)?;
    let mut target = original.clone();
    target.draft = workspace.draft.clone();
    target.monitors = workspace.monitors.clone();
    target.devices = workspace.devices.clone();
    target.bindings = workspace.bindings.clone();
    target.workspace_rules = workspace.workspace_rules.clone();
    target.rules = workspace.rules.clone();
    target.animations = workspace.animations.clone();
    target.gestures = workspace.gestures.clone();
    target.session = workspace.session.clone();
    let after = families(&target)?;
    let structured_changed = before
        .iter()
        .zip(&after)
        .any(|(a, b)| a.canonical != b.canonical);
    if structured_changed && (original.opaque_effects || !original.diagnostics.is_empty()) {
        return Err("Structured source changes need a fully recognized static file. Unresolved source remains saved in the project; no incomplete copy was produced.".into());
    }
    let mut copy = scalar_copy(&root.content, &original, workspace, catalogue)?;
    if structured_changed {
        let tree = syntax_tree(&copy)?;
        let values = |source: &str| {
            parse(source, version, catalogue)
                .ok()
                .map(|r| r.draft.values)
        };
        let current_values = values(&copy).ok_or("The scalar copy does not parse")?;
        // One piece per rewritten statement. A loop, branch or helper call that
        // declares several changed families is one piece holding all of them.
        let mut pieces = Vec::<Piece>::new();
        let mut appended = String::new();
        for (old, new) in before.iter().zip(&after) {
            if old.canonical == new.canonical {
                continue;
            }
            let mut slots = vec![];
            selected(tree.root_node(), &copy, old.names, &mut slots)?;
            let rendered = rendered_statements(&new.canonical, new.names)?;
            // Each slot is rewritten with as many declarations as it produced:
            // one per call, and for a loop that only repeats this family (such
            // as the stock workspace keys) its whole expansion, counted by
            // reparsing without it. The final reparse checks the result.
            let mut weights = vec![1; slots.len()];
            let total = rendered_statements(&old.canonical, old.names)?.len();
            let declared = |source: &str, names: &[&str]| -> Option<usize> {
                let report = parse(source, version, catalogue).ok()?;
                let family = families(&report)
                    .ok()?
                    .into_iter()
                    .find(|family| family.names == names)?;
                rendered_statements(&family.canonical, names)
                    .ok()
                    .map(|r| r.len())
            };
            // Unchanged families a replaced loop, branch or helper call also
            // declares are written out after it, in their own order.
            let mut kept = vec![vec![]; slots.len()];
            if slots.len() < total {
                for node in indirect_statements(tree.root_node(), &copy)? {
                    let mut without = copy.clone();
                    without.replace_range(
                        node.byte_range(),
                        &super::replay::scalar_edit::layout::erase_tokens(node, &copy)?,
                    );
                    let Some(produced) =
                        declared(&without, old.names).and_then(|n| total.checked_sub(n))
                    else {
                        continue;
                    };
                    if produced == 0 {
                        continue;
                    }
                    let mut others = vec![];
                    for (other, current) in before.iter().zip(&after) {
                        if other.names == old.names || other.canonical != current.canonical {
                            continue;
                        }
                        let all = rendered_statements(&other.canonical, other.names)?;
                        let Some(count) = declared(&without, other.names)
                            .and_then(|n| all.len().checked_sub(n))
                            .filter(|count| *count > 0)
                        else {
                            continue;
                        };
                        // The source before the statement, with an `end` for each
                        // enclosing `do`, declares everything that precedes it.
                        let mut before_node = copy[..node.start_byte()].to_owned();
                        let mut parent = node.parent();
                        while let Some(p) = parent {
                            if p.kind() == "do_statement" {
                                before_node.push_str("\nend");
                            }
                            parent = p.parent();
                        }
                        let Some(prior) = declared(&before_node, other.names) else {
                            continue;
                        };
                        others.extend(all.get(prior..prior + count).into_iter().flatten().cloned());
                    }
                    let at = slots.partition_point(|slot| slot.start_byte() < node.start_byte());
                    slots.insert(at, node);
                    weights.insert(at, produced);
                    kept.insert(at, others);
                }
            }
            let mut statements = rendered.iter();
            for (index, ((slot, weight), others)) in
                slots.iter().zip(&weights).zip(&kept).enumerate()
            {
                let mut taken: Vec<String> = statements.by_ref().take(*weight).cloned().collect();
                // Additional declarations follow the final family slot.
                if index + 1 == slots.len() {
                    taken.extend(statements.by_ref().cloned());
                }
                if let Some(piece) = pieces.iter_mut().find(|p| p.range == slot.byte_range()) {
                    // Another changed family already rewrites this statement; its
                    // unchanged families, scalars and comments are in place.
                    piece.statements.extend(taken);
                    continue;
                }
                let trivia = super::replay::scalar_edit::layout::erase_tokens(*slot, &copy)?;
                // A handle declaration keeps its `local name = ` prefix.
                let prefix = handle_call(*slot, &copy, old.names)
                    .map_or("", |value| &copy[slot.start_byte()..value.start_byte()]);
                let line_start = copy[..slot.start_byte()].rfind('\n').map_or(0, |i| i + 1);
                let indent = &copy[line_start..slot.start_byte()];
                let indent = if indent.trim().is_empty() { indent } else { "" };
                // Scalar values a replaced loop or branch sets are written after
                // its declarations, with the values they end up with.
                let mut scalars = Vec::new();
                if matches!(slot.kind(), "for_statement" | "if_statement") {
                    let mut without = copy.clone();
                    without.replace_range(slot.byte_range(), &trivia);
                    let lost = values(&without).ok_or("A rewritten statement does not parse")?;
                    for (key, value) in &current_values {
                        if lost.get(key) == Some(value) {
                            continue;
                        }
                        let setting = catalogue
                            .iter()
                            .find(|s| s.version == *version && s.id == *key)
                            .ok_or("Unknown scalar setting")?;
                        scalars.push(format!(
                            "[{}] = {}",
                            crate::quote_lua(&setting.lua_key),
                            value.lua()
                        ));
                    }
                }
                let rest = &copy[slot.end_byte()..];
                let line_end = rest.find('\n').unwrap_or(rest.len());
                pieces.push(Piece {
                    range: slot.byte_range(),
                    prefix: prefix.to_owned(),
                    indent: indent.to_owned(),
                    statements: taken,
                    others: others.clone(),
                    scalars,
                    // Comments inside a slot are kept on their own lines after it;
                    // leftover whitespace is dropped.
                    comments: trivia
                        .lines()
                        .map(str::trim)
                        .filter(|line| !line.is_empty())
                        .map(str::to_owned)
                        .collect(),
                    code_follows: !rest[..line_end].trim().is_empty(),
                });
            }
            let extra: Vec<&str> = statements.map(String::as_str).collect();
            if !extra.is_empty() {
                appended.push_str(&(extra.join("\n") + "\n"));
            }
        }
        let mut edits: Vec<(Range<usize>, String)> = pieces
            .into_iter()
            .map(|p| (p.range.clone(), p.render()))
            .collect();
        edits.sort_by_key(|(range, _)| range.start);
        if edits.windows(2).any(|pair| pair[0].0.end > pair[1].0.start) {
            return Err("Changed declaration scopes overlap; no copy was produced.".into());
        }
        for (range, replacement) in edits.into_iter().rev() {
            copy.replace_range(range, &replacement);
        }
        if !appended.is_empty() {
            copy.push('\n');
            copy.push_str(&appended);
        }
    }
    if copy.len() > MAX_DOCUMENT_BYTES {
        return Err("The edited source exceeds 1 MiB.".into());
    }
    let checked = parse(&copy, version, catalogue)?;
    // Reparse every family, including those not changed by this operation.
    // This catches nested/shared declarations that cannot be rewritten locally.
    if serde_json::to_vec(&checked.draft.values).map_err(|error| error.to_string())?
        != serde_json::to_vec(&target.draft.values).map_err(|error| error.to_string())?
        || families(&checked)?
            .iter()
            .zip(&after)
            .any(|(a, b)| a.canonical != b.canonical)
        || (structured_changed && (checked.opaque_effects || !checked.diagnostics.is_empty()))
    {
        return Err("The prepared source does not reproduce all requested drafts. Nested or shared declarations need explicit source editing; no incomplete copy was produced.".into());
    }
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{catalogue, storage, AUDITED_MAIN, BASELINE};
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn snapshot(source: &str, target: &str, version: &str) -> Workspace {
        let catalogue = catalogue();
        let parsed = parse(target, version, &catalogue).unwrap();
        assert!(
            !parsed.opaque_effects && parsed.diagnostics.is_empty(),
            "{:?}",
            parsed.diagnostics
        );
        let path = std::env::temp_dir().join(format!(
            "hye-source-copy-{}-{}.lua",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(&path, source).unwrap();
        let captured = storage::read_source(&path).unwrap();
        fs::remove_file(path).unwrap();
        Workspace::new(parsed.draft)
            .with_root(captured.content, captured.identity)
            .with_monitors(parsed.monitors)
            .with_devices(parsed.devices)
            .with_bindings(parsed.bindings)
            .with_workspace_rules(parsed.workspace_rules)
            .with_rules(parsed.rules)
            .with_animations(parsed.animations)
            .with_gestures(parsed.gestures)
            .with_session(parsed.session)
    }

    const SOURCE: &str = "-- café header\nhl.monitor{ -- keep monitor comment\n output='DP-1'}\nhl.config{general={border_size=2}}\nhl.device{name='test mouse',sensitivity=0.1}\nhl.bind('Q',hl.dsp.no_op())\nhl.workspace_rule{workspace='1'}\nhl.window_rule{match={class='term'},float=true}\nhl.layer_rule{match={namespace='panel'},blur=true}\nhl.curve('ease',{type='bezier',points={{0.1,0.2},{0.8,0.9}}})\nhl.animation{leaf='windows',enabled=true,speed=1,bezier='ease'}\nhl.gesture{fingers=3,direction='left',action={start=function()hl.dispatch(hl.dsp.no_op())end,finish=function()end}}\n-- kept footer\n";

    #[test]
    fn all_graphical_families_and_scalar_edits_roundtrip_together_without_original_files() {
        for version in [BASELINE, AUDITED_MAIN] {
            let target = SOURCE
                .replace("DP-1", "DP-2")
                .replace("border_size=2", "border_size=5")
                .replace("sensitivity=0.1", "sensitivity=0.3")
                .replace("'Q'", "'W'")
                .replace("workspace='1'", "workspace='2'")
                .replace("true", "false")
                .replace("fingers=3", "fingers=4");
            let workspace = snapshot(SOURCE, &target, version);
            let copy = prepare(&workspace, &catalogue()).unwrap();
            assert!(copy.contains("-- café header"));
            assert!(copy.contains("-- keep monitor comment"));
            assert!(copy.contains("-- kept footer"));
            assert!(copy.find("hl.monitor").unwrap() < copy.find("hl.config").unwrap());
            assert!(copy.find("hl.config").unwrap() < copy.find("hl.device").unwrap());
            assert_eq!(workspace.root().unwrap().content, SOURCE);
            let target = parse(&target, version, &catalogue()).unwrap();
            let checked = parse(&copy, version, &catalogue()).unwrap();
            for (a, b) in families(&target)
                .unwrap()
                .iter()
                .zip(families(&checked).unwrap())
            {
                assert_eq!(a.canonical, b.canonical);
            }
        }
    }

    #[test]
    fn unchanged_copies_are_byte_exact_and_all_families_can_be_added_or_removed() {
        for version in [BASELINE, AUDITED_MAIN] {
            let source = SOURCE.replace('\n', "\r\n");
            let unchanged = snapshot(&source, &source, version);
            assert_eq!(prepare(&unchanged, &catalogue()).unwrap(), source);
            let scalar_only = "hl.config{general={border_size=2}}\n";
            let added = snapshot(scalar_only, SOURCE, version);
            let copy = prepare(&added, &catalogue()).unwrap();
            assert!(copy.starts_with(scalar_only));
            let removed = snapshot(SOURCE, scalar_only, version);
            let copy = prepare(&removed, &catalogue()).unwrap();
            assert!(copy.contains("-- keep monitor comment"));
            assert!(copy.contains(scalar_only.trim()));
            assert!(!copy.contains("hl.monitor"));
            assert!(!copy.contains("hl.bind"));
        }
    }

    #[test]
    fn declaration_counts_order_submaps_and_do_scopes_are_preserved_in_the_result() {
        let source = "do hl.monitor{output='DP-1'};hl.config{general={border_size=2}};hl.monitor{output='DP-2'} end\nhl.define_submap('resize',function()hl.bind('Q',hl.dsp.no_op())end)\n";
        let target = "hl.monitor{output='DP-3'};hl.monitor{output='DP-4'};hl.monitor{output='DP-5'};hl.config{general={border_size=2}};hl.define_submap('resize',function()hl.bind('W',hl.dsp.no_op());hl.bind('E',hl.dsp.no_op())end)";
        let copy = prepare(&snapshot(source, target, BASELINE), &catalogue()).unwrap();
        assert!(copy.starts_with("do hl.monitor"));
        assert!(copy.find("DP-3").unwrap() < copy.find("hl.config").unwrap());
        assert!(copy.find("hl.config").unwrap() < copy.find("DP-4").unwrap());
        assert!(copy.find("DP-4").unwrap() < copy.find("DP-5").unwrap());
        assert!(copy.contains("hl.define_submap"));
    }

    #[test]
    fn unresolved_source_and_overlapping_nested_families_cannot_silently_lose_drafts() {
        let target = "hl.monitor{output='DP-2'}";
        let workspace = snapshot("hl.monitor{output='DP-1'};untrusted()", target, BASELINE);
        assert!(prepare(&workspace, &catalogue()).is_err());
        let nested = "hl.define_submap('map',function()hl.bind('Q',hl.dsp.no_op());hl.monitor{output='DP-1'}end)";
        let workspace = snapshot(nested,"hl.define_submap('map',function()hl.bind('W',hl.dsp.no_op())end);hl.monitor{output='DP-1'}",BASELINE);
        assert!(prepare(&workspace, &catalogue()).is_err());
        assert_eq!(workspace.root().unwrap().content, nested);
    }

    #[test]
    fn scalar_presence_duplicate_removal_and_computed_values_preserve_comments_and_other_fields() {
        for version in [BASELINE, AUDITED_MAIN] {
            let source = "-- retained\nlocal size=2\nhl.config{general={border_size=1, -- earlier\n gaps_in=3}}\nhl.config{general={border_size= -- expression\n size+1; -- separator\n gaps_out=4}}\n";
            let target = "hl.config{general={gaps_in=3,gaps_out=4},decoration={rounding=7}}";
            let copy = prepare(&snapshot(source, target, version), &catalogue()).unwrap();
            for comment in ["-- retained", "-- earlier", "-- expression", "-- separator"] {
                assert!(copy.contains(comment));
            }
            assert!(!copy.contains("border_size"));
            assert!(copy.contains("local size=2"));
            let source = "local size=2\nhl.config{general={border_size=size+1}}";
            let target = "hl.config{general={border_size=5}}";
            let copy = prepare(&snapshot(source, target, version), &catalogue()).unwrap();
            assert!(copy.contains("local size=2"));
            assert!(!copy.contains("size+1"));
            for source in [
                "hl.config{general={border_size=1,gaps_in=3}}",
                "hl.config{general={border_size=1;gaps_in=3;}}",
            ] {
                let copy = prepare(&snapshot(source, "", version), &catalogue()).unwrap();
                assert!(parse(&copy, version, &catalogue())
                    .unwrap()
                    .draft
                    .values
                    .is_empty());
            }
        }
    }
}
#[cfg(test)]
mod loop_tests {
    use super::*;
    use crate::{catalogue, storage, AUDITED_MAIN, BASELINE};
    fn workspace(source: &str, target: &str, version: &str) -> Workspace {
        let catalogue = catalogue();
        let parsed = parse(target, version, &catalogue).unwrap();
        let dir = std::env::temp_dir().join(format!(
            "hye-loop-copy-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hyprland.lua");
        std::fs::write(&path, source).unwrap();
        let captured = storage::read_source(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let mut draft = parsed.draft;
        draft.version = version.into();
        Workspace::new(draft)
            .with_root(captured.content, captured.identity)
            .with_monitors(parsed.monitors)
            .with_devices(parsed.devices)
            .with_bindings(parsed.bindings)
            .with_workspace_rules(parsed.workspace_rules)
            .with_rules(parsed.rules)
            .with_animations(parsed.animations)
            .with_gestures(parsed.gestures)
            .with_session(parsed.session)
    }
    #[test]
    fn bind_edits_replace_loops_that_only_repeat_binds() {
        let source = "local m = 'SUPER'\nhl.bind(m .. ' + Q', hl.dsp.window.close())\n-- workspace keys\nfor i = 1, 3 do\n  local key = i % 10 -- keep me\n  hl.bind(m .. ' + ' .. key, hl.dsp.focus({ workspace = i }))\nend\nhl.config({general={border_size=2}})\n";
        let target = source.replace("' + Q'", "' + W'");
        let copy = prepare(&workspace(source, &target, BASELINE), &catalogue()).unwrap();
        assert!(!copy.contains("for i"), "{copy}");
        assert!(
            copy.contains("hl.bind(\"SUPER + 3\", hl.dsp.focus({ workspace = 3 }))\n-- keep me\n"),
            "{copy}"
        );
        assert!(
            !copy.lines().any(|l| !l.is_empty() && l.trim().is_empty()),
            "{copy}"
        );
        assert!(
            copy.contains("-- keep me") && copy.contains("-- workspace keys"),
            "{copy}"
        );
        let reparsed = parse(&copy, BASELINE, &catalogue()).unwrap();
        assert_eq!(reparsed.bindings.binds.len(), 4);
        assert!(reparsed.diagnostics.is_empty());
        // Untouched families leave the loop alone.
        let target = source.replace("border_size=2", "border_size=3");
        let copy = prepare(&workspace(source, &target, BASELINE), &catalogue()).unwrap();
        assert!(copy.contains("for i = 1, 3 do"));
        // A loop that also declares another family keeps those declarations,
        // after the ones that precede it.
        let mixed = source
            .replace(
                "  local key",
                "  hl.workspace_rule({ workspace = tostring(i) })\n  local key",
            )
            .replace(
                "-- workspace",
                "hl.workspace_rule({ workspace = '9' })\n-- workspace",
            );
        let target = mixed.replace("' + Q'", "' + W'");
        let copy = prepare(&workspace(&mixed, &target, BASELINE), &catalogue()).unwrap();
        assert!(!copy.contains("for i"), "{copy}");
        let reparsed = parse(&copy, BASELINE, &catalogue()).unwrap();
        assert!(reparsed.diagnostics.is_empty(), "{copy}");
        assert_eq!(reparsed.bindings.binds.len(), 4);
        assert_eq!(
            reparsed.workspace_rules,
            parse(&mixed, BASELINE, &catalogue())
                .unwrap()
                .workspace_rules,
            "{copy}"
        );
        // The same inside a `do` block.
        let nested = format!("do\n{mixed}end\n");
        let target = nested.replace("' + Q'", "' + W'");
        let copy = prepare(&workspace(&nested, &target, BASELINE), &catalogue()).unwrap();
        assert!(!copy.contains("for i"), "{copy}");
        assert_eq!(
            parse(&copy, BASELINE, &catalogue())
                .unwrap()
                .workspace_rules,
            parse(&nested, BASELINE, &catalogue())
                .unwrap()
                .workspace_rules,
            "{copy}"
        );
        // Code after a slot on the same line is never commented out.
        let inline = "for i = 1, 2 do hl.bind('SUPER + ' .. i, hl.dsp.window.close()) --[[a]] -- b\nend hl.bind('SUPER + Q', hl.dsp.window.close())\n";
        let target = inline.replace("+ Q'", "+ W'");
        let copy = prepare(&workspace(inline, &target, BASELINE), &catalogue()).unwrap();
        assert!(
            copy.contains("-- b\nend") || copy.contains("-- b\n"),
            "{copy}"
        );
        assert!(copy.contains("SUPER + W"), "{copy}");
        assert_eq!(
            parse(&copy, BASELINE, &catalogue())
                .unwrap()
                .bindings
                .binds
                .len(),
            3
        );
    }
    #[test]
    fn bind_edits_replace_helper_calls_and_static_branches() {
        let source = "local function bind(key, action)\n  hl.bind('SUPER + ' .. key, action)\nend\nbind('Q', hl.dsp.window.close())\nlocal laptop = true\nif laptop then\n  hl.bind('SUPER + L', hl.dsp.window.close())\nelse\n  hl.bind('SUPER + D', hl.dsp.window.close())\nend\nif laptop then hl.config({general={border_size=2}}) end\nhl.bind('SUPER + E', hl.dsp.window.close())\n";
        let target = source.replace("'SUPER + E'", "'SUPER + W'");
        let copy = prepare(&workspace(source, &target, BASELINE), &catalogue()).unwrap();
        let reparsed = parse(&copy, BASELINE, &catalogue()).unwrap();
        assert!(reparsed.diagnostics.is_empty(), "{copy}");
        let chords: Vec<_> = reparsed
            .bindings
            .binds
            .iter()
            .map(|b| b.chord.text())
            .collect();
        assert_eq!(chords, ["SUPER + Q", "SUPER + L", "SUPER + W"], "{copy}");
        // The branch that also sets a value is not a bind slot.
        assert!(copy.contains("if laptop then hl.config"), "{copy}");
        assert_eq!(
            reparsed.draft.values["general:border_size"],
            crate::Value::Int(2)
        );
    }
    #[test]
    fn loops_that_declare_two_changed_families_or_set_values_are_rewritten() {
        let source = "for i = 1, 3 do\n  hl.bind('SUPER + ' .. i, hl.dsp.focus({ workspace = i }))\n  hl.workspace_rule({ workspace = tostring(i) })\nend\nhl.bind('SUPER + Q', hl.dsp.window.close())\nhl.workspace_rule({ workspace = '9' })\n";
        // Two changed families share the loop.
        let target = source
            .replace("'SUPER + Q'", "'SUPER + W'")
            .replace("'9'", "'8'");
        let copy = prepare(&workspace(source, &target, BASELINE), &catalogue()).unwrap();
        assert!(!copy.contains("for i"), "{copy}");
        let (reparsed, wanted) = (
            parse(&copy, BASELINE, &catalogue()).unwrap(),
            parse(&target, BASELINE, &catalogue()).unwrap(),
        );
        assert!(reparsed.diagnostics.is_empty(), "{copy}");
        assert_eq!(reparsed.bindings, wanted.bindings, "{copy}");
        assert_eq!(reparsed.workspace_rules, wanted.workspace_rules, "{copy}");
        // A branch that also sets values keeps them, with the values they end up with.
        let scalar = "local laptop = true\nif laptop then\n  hl.bind('SUPER + L', hl.dsp.window.close())\n  hl.config({ general = { border_size = 2, gaps_in = 1 } })\nend\nhl.config({ general = { gaps_in = 3 } })\nhl.bind('SUPER + Q', hl.dsp.window.close())\n";
        for target in [
            scalar.replace("'SUPER + Q'", "'SUPER + W'"),
            scalar
                .replace("'SUPER + Q'", "'SUPER + W'")
                .replace("border_size = 2", "border_size = 6"),
        ] {
            let copy = prepare(&workspace(scalar, &target, BASELINE), &catalogue()).unwrap();
            let wanted = parse(&target, BASELINE, &catalogue()).unwrap();
            let reparsed = parse(&copy, BASELINE, &catalogue()).unwrap();
            assert!(!copy.contains("if laptop"), "{copy}");
            assert!(reparsed.diagnostics.is_empty(), "{copy}");
            assert_eq!(reparsed.draft.values, wanted.draft.values, "{copy}");
            assert_eq!(reparsed.bindings, wanted.bindings, "{copy}");
            // gaps_in set in the branch is overridden later, so it isn't repeated.
            assert!(!copy.contains("gaps_in = 1"), "{copy}");
        }
    }
    #[test]
    fn unbinds_export_first_reimport_and_copy_into_an_overrides_file() {
        let source =
            "-- Managed by Hyprland Editor.\nhl.bind(\"SUPER + T\", hl.dsp.exec_cmd(\"foot\"))\n";
        // Unbinding Caelestia's SUPER + Q and binding it anew, in the overrides file.
        let target = format!(
            "hl.unbind(\"Super+q\")\n{}hl.bind(\"SUPER + Q\", hl.dsp.exec_cmd(\"kitty\"))\n",
            &source[source.find('\n').unwrap() + 1..]
        );
        let parsed = parse(&target, BASELINE, &catalogue()).unwrap();
        assert!(
            parsed.diagnostics.is_empty() && !parsed.opaque_effects,
            "{:?}",
            parsed.diagnostics
        );
        assert_eq!(parsed.bindings.unbinds.len(), 1);
        assert!(parsed
            .bindings
            .export_lua(BASELINE)
            .unwrap()
            .starts_with("hl.unbind(\"Super + q\")\nhl.bind("));
        let copy = prepare(&workspace(source, &target, BASELINE), &catalogue()).unwrap();
        assert!(
            copy.starts_with("-- Managed by Hyprland Editor.\n"),
            "{copy}"
        );
        let reparsed = parse(&copy, BASELINE, &catalogue()).unwrap();
        assert_eq!(reparsed.bindings.unbinds, parsed.bindings.unbinds, "{copy}");
        assert_eq!(reparsed.bindings.binds.len(), 2, "{copy}");
        assert!(
            copy.find("hl.unbind").unwrap() < copy.find("SUPER + Q").unwrap(),
            "{copy}"
        );
        // Removing every override leaves an empty overrides file.
        let empty = prepare(&workspace(&copy, "", BASELINE), &catalogue()).unwrap();
        assert!(
            !empty.contains("hl.unbind") && !empty.contains("hl.bind"),
            "{empty}"
        );
        // An unbind that would remove a bind from this same file is not guessed.
        for opaque in [
            "hl.bind(\"SUPER + Q\", hl.dsp.exec_cmd(\"kitty\"))\nhl.unbind(\"super+q\")\n",
            "hl.unbind(\"all\")\n",
            "hl.unbind(keys)\n",
        ] {
            let report = parse(opaque, BASELINE, &catalogue()).unwrap();
            assert!(report.opaque_effects, "{opaque}");
            assert!(report.bindings.unbinds.is_empty(), "{opaque}");
        }
        // Duplicate unbinds collapse; distinct keys stay in order.
        let report = parse(
            "hl.unbind(\"SUPER + Q\")\nhl.unbind(\"super+q\")\nhl.unbind(\"SUPER + E\")\n",
            BASELINE,
            &catalogue(),
        )
        .unwrap();
        let keys: Vec<_> = report.bindings.unbinds.iter().map(|c| c.text()).collect();
        assert_eq!(keys, ["SUPER + Q", "SUPER + E"]);
    }
    #[test]
    fn stock_lua_bind_edits_copy_for_the_development_snapshot() {
        let source = include_str!("../../tests/fixtures/stock/hyprland-0.55.4.lua");
        let target = source.replace("mainMod .. \" + Q\"", "mainMod .. \" + T\"");
        assert_ne!(source, target);
        let copy = prepare(&workspace(source, &target, AUDITED_MAIN), &catalogue()).unwrap();
        let reparsed = parse(&copy, AUDITED_MAIN, &catalogue()).unwrap();
        assert_eq!(reparsed.bindings.binds.len(), 48);
        assert!(reparsed.diagnostics.is_empty());
    }
}
