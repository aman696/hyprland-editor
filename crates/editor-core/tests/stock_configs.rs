//! Import regression tests against Hyprland's own stock configs.
//! The fixtures under `tests/fixtures/stock/` are copied unchanged from Hyprland's
//! `example/` directory (0.55.4 `hyprland.lua`, 0.52.2 `hyprland.conf`); see the
//! LICENSE file beside them.
use hyprland_editor_core::{catalogue, legacy, lua, BASELINE};

const STOCK_LUA: &str = include_str!("fixtures/stock/hyprland-0.55.4.lua");
const STOCK_CONF: &str = include_str!("fixtures/stock/hyprland-0.52.2.conf");

#[test]
fn stock_lua_example_imports_values_animations_and_binds() {
    let report = lua::parse(STOCK_LUA, BASELINE, &catalogue()).unwrap();
    assert_eq!(report.draft.values.len(), 34);
    assert_eq!(report.animations.declarations.len(), 23);
    assert_eq!(report.bindings.binds.len(), 46);
    assert_eq!(report.rules.len() + report.workspace_rules.len(), 3);
    assert_eq!(report.monitors.len(), 1);
    assert_eq!(report.gestures.declarations.len(), 1);
    assert_eq!(report.session.entries.len(), 2);
    // The two `{ mouse = true }` binds are not part of the 0.56.2 bind API.
    let diagnostics: Vec<_> = report
        .diagnostics
        .iter()
        .map(|d| (d.line, d.message.as_str()))
        .collect();
    assert_eq!(
        diagnostics,
        [
            (290, "Unsupported bind flag mouse"),
            (291, "Unsupported bind flag mouse")
        ]
    );
}

#[test]
fn stock_native_example_imports_and_round_trips() {
    let doc = legacy::Document::new(STOCK_CONF.into(), &catalogue()).unwrap();
    assert_eq!(doc.report.draft.values.len(), 33);
    assert_eq!(doc.bindings.draft.entries.len(), 47);
    // `togglesplit` is a dwindle layout message in 0.56.2, not a dispatcher.
    assert_eq!(doc.bindings.unresolved, [232]);
    assert_eq!(doc.animations.draft.declarations.len(), 22);
    assert_eq!(doc.animations.unresolved_count, 0);
    // The stock file's two window rules use the pre-0.53 syntax.
    assert_eq!(doc.rules.unresolved, [301, 304]);
    assert_eq!(doc.monitors.rules.len(), 1);
    assert_eq!(doc.gestures.draft.declarations.len(), 1);
    assert_eq!(doc.session.draft.entries.len(), 2);
    let copy = doc.edited_copy(&doc.report.draft, &catalogue()).unwrap();
    assert_eq!(copy, STOCK_CONF);
}
