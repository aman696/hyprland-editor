//! Named choices of settings whose values are a fixed set (data/setting-choices.json,
//! from Hyprland's option table and checked against the catalogue).
use hyprland_editor_core::Value;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum Raw {
    Named(i64, String),
    Text(String),
}

#[derive(Clone, Debug, Deserialize)]
struct Entry {
    options: Vec<Raw>,
    #[serde(default)]
    custom: bool,
}

/// One choice: the value it stores and the label shown for it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Choice {
    pub value: Value,
    pub label: String,
}

fn all() -> &'static BTreeMap<String, BTreeMap<String, Entry>> {
    static ALL: std::sync::OnceLock<BTreeMap<String, BTreeMap<String, Entry>>> =
        std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str(include_str!("../../../data/setting-choices.json"))
            .expect("checked setting choices")
    })
}

fn label(text: &str) -> String {
    let text = text.replace('_', " ");
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| {
        c.to_uppercase().collect::<String>() + chars.as_str()
    })
}

/// The choices for a setting, and whether other text values are allowed too.
pub(super) fn of(id: &str, version: &str) -> Option<(Vec<Choice>, bool)> {
    let entry = all().get(version)?.get(id)?;
    let choices = entry
        .options
        .iter()
        .map(|o| match o {
            Raw::Named(n, name) => Choice {
                value: Value::Int(*n),
                label: format!("{name} ({n})"),
            },
            Raw::Text(t) => Choice {
                value: Value::String(t.clone()),
                label: label(t),
            },
        })
        .collect();
    Some((choices, entry.custom))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyprland_editor_core::{catalogue, BASELINE};
    #[test]
    fn choices_load_for_catalogued_settings_and_match_their_types() {
        let (layouts, custom) = of("general:layout", BASELINE).unwrap();
        assert!(custom);
        assert_eq!(
            layouts[0],
            Choice {
                value: Value::String("dwindle".into()),
                label: "Dwindle".into()
            }
        );
        let (split, custom) = of("dwindle:force_split", BASELINE).unwrap();
        assert!(!custom);
        assert_eq!(split[1].label, "Left (1)");
        assert!(of("general:border_size", BASELINE).is_none());
        let catalogue = catalogue();
        for (version, entries) in all() {
            for id in entries.keys() {
                let setting = catalogue
                    .iter()
                    .find(|s| &s.version == version && &s.id == id)
                    .unwrap_or_else(|| panic!("{version} {id}"));
                for choice in of(id, version).unwrap().0 {
                    setting
                        .validate(&choice.value)
                        .unwrap_or_else(|e| panic!("{id}: {e}"));
                }
            }
        }
    }
}
