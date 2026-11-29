//! The shared desktop theme: tokens every part reads, built-in palettes,
//! per-part designs and overrides, and the `.hyedesign` file that holds them.
//!
//! A part's value resolves as: part override → design default → theme token.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::{Path, PathBuf},
};

/// The theme's tokens. Colours are `#rrggbb`; `opacity` applies to panel
/// backgrounds (bar, notifications, launcher).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Tokens {
    pub background: String,
    pub surface: String,
    pub text: String,
    pub muted: String,
    pub accent: String,
    pub accent_text: String,
    pub urgent: String,
    pub success: String,
    pub border: String,
    pub radius: u32,
    pub border_width: u32,
    pub gap: u32,
    pub padding: u32,
    pub opacity: f64,
    pub blur: bool,
    pub font: String,
    pub font_size: u32,
    pub font_weight: u32,
}

impl Default for Tokens {
    fn default() -> Self {
        let mut tokens = Tokens {
            background: String::new(),
            surface: String::new(),
            text: String::new(),
            muted: String::new(),
            accent: String::new(),
            accent_text: String::new(),
            urgent: String::new(),
            success: String::new(),
            border: String::new(),
            radius: 10,
            border_width: 2,
            gap: 8,
            padding: 10,
            opacity: 0.9,
            blur: false,
            font: "sans-serif".into(),
            font_size: 13,
            font_weight: 400,
        };
        PALETTES[0].paint(&mut tokens);
        tokens
    }
}

/// What kind of control a token takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    Color,
    /// A whole number from 0 to the maximum.
    Int(u32),
    /// 0.0 to 1.0.
    Fraction,
    Switch,
    Text,
    Weight,
}

pub(crate) struct Token {
    pub key: &'static str,
    pub title: &'static str,
    pub kind: Kind,
}

const fn token(key: &'static str, title: &'static str, kind: Kind) -> Token {
    Token { key, title, kind }
}

/// Every token in display order, grouped: (group title, tokens).
pub(crate) const GROUPS: [(&str, &[Token]); 3] = [
    (
        "Colours",
        &[
            token("background", "Background", Kind::Color),
            token("surface", "Surface", Kind::Color),
            token("text", "Text", Kind::Color),
            token("muted", "Muted Text", Kind::Color),
            token("accent", "Accent", Kind::Color),
            token("accent_text", "Text on Accent", Kind::Color),
            token("urgent", "Urgent", Kind::Color),
            token("success", "Success", Kind::Color),
            token("border", "Border", Kind::Color),
        ],
    ),
    (
        "Shape",
        &[
            token("radius", "Corner Radius", Kind::Int(60)),
            token("border_width", "Border Width", Kind::Int(12)),
            token("gap", "Gaps", Kind::Int(60)),
            token("padding", "Padding", Kind::Int(60)),
            token("opacity", "Panel Opacity", Kind::Fraction),
            token("blur", "Blur Behind Panels", Kind::Switch),
        ],
    ),
    (
        "Text",
        &[
            token("font", "Font", Kind::Text),
            token("font_size", "Font Size", Kind::Int(48)),
            token("font_weight", "Font Weight", Kind::Weight),
        ],
    ),
];

pub(crate) const WEIGHTS: [(u32, &str); 5] = [
    (300, "Light"),
    (400, "Regular"),
    (500, "Medium"),
    (600, "Semibold"),
    (700, "Bold"),
];

pub(crate) fn token_info(key: &str) -> Option<&'static Token> {
    GROUPS
        .iter()
        .flat_map(|g| g.1.iter())
        .find(|t| t.key == key)
}

impl Tokens {
    pub fn get(&self, key: &str) -> Option<Value> {
        serde_json::to_value(self).ok()?.get(key).cloned()
    }
    /// These tokens with `layer`'s keys replacing theirs. Keys that are not
    /// tokens, or values of the wrong type, are ignored.
    pub fn with(&self, layer: &Map<String, Value>) -> Tokens {
        let Ok(Value::Object(mut map)) = serde_json::to_value(self) else {
            return self.clone();
        };
        for (key, value) in layer {
            let Some(current) = map.get(key) else {
                continue;
            };
            let mut trial = map.clone();
            trial.insert(key.clone(), value.clone());
            let fits = serde_json::from_value::<Tokens>(Value::Object(trial)).is_ok()
                && same_type(current, value);
            if fits {
                map.insert(key.clone(), value.clone());
            }
        }
        serde_json::from_value(Value::Object(map)).unwrap_or_else(|_| self.clone())
    }
}

fn same_type(a: &Value, b: &Value) -> bool {
    matches!(
        (a, b),
        (Value::String(_), Value::String(_))
            | (Value::Number(_), Value::Number(_))
            | (Value::Bool(_), Value::Bool(_))
    )
}

/// A built-in colour palette. Painting it sets the colour tokens only.
pub(crate) struct Palette {
    pub id: &'static str,
    pub title: &'static str,
    pub dark: bool,
    /// background, surface, text, muted, accent, accent text, urgent, success, border.
    pub colours: [&'static str; 9],
}

impl Palette {
    pub fn paint(&self, t: &mut Tokens) {
        let [bg, surface, text, muted, accent, on_accent, urgent, success, border] = self.colours;
        t.background = bg.into();
        t.surface = surface.into();
        t.text = text.into();
        t.muted = muted.into();
        t.accent = accent.into();
        t.accent_text = on_accent.into();
        t.urgent = urgent.into();
        t.success = success.into();
        t.border = border.into();
    }
    /// Whether `t`'s colours are exactly this palette's.
    pub fn matches(&self, t: &Tokens) -> bool {
        let mut painted = t.clone();
        self.paint(&mut painted);
        painted == *t
    }
}

pub(crate) const PALETTES: [Palette; 6] = [
    Palette {
        id: "night",
        title: "Night",
        dark: true,
        colours: [
            "#15171f", "#1f222d", "#d9dce6", "#878ca0", "#6f9cf0", "#10131a", "#e8606a", "#7fc48a",
            "#2c3040",
        ],
    },
    Palette {
        id: "ember",
        title: "Ember",
        dark: true,
        colours: [
            "#1b1613", "#29211c", "#ede3d9", "#a28f80", "#ee8a4c", "#1b1613", "#e5534b", "#8cc265",
            "#3b3029",
        ],
    },
    Palette {
        id: "forest",
        title: "Forest",
        dark: true,
        colours: [
            "#111915", "#1a251f", "#dce7df", "#859f90", "#5cc38c", "#0e1511", "#e0675c", "#a6d06a",
            "#26352d",
        ],
    },
    Palette {
        id: "slate",
        title: "Slate",
        dark: true,
        colours: [
            "#18181b", "#232327", "#e3e3e8", "#8d8d98", "#a68cf0", "#141417", "#ef6b73", "#76c79a",
            "#323238",
        ],
    },
    Palette {
        id: "paper",
        title: "Paper",
        dark: false,
        colours: [
            "#f4f2ee", "#ffffff", "#26262b", "#6a6a73", "#3a6fd8", "#ffffff", "#c53b3b", "#2e8c4d",
            "#d8d4cc",
        ],
    },
    Palette {
        id: "sand",
        title: "Sand",
        dark: false,
        colours: [
            "#f3ece0", "#fbf7f0", "#2f2a24", "#7a6f62", "#b5621d", "#ffffff", "#bf3d33", "#5c8a2f",
            "#dccfbb",
        ],
    },
];

pub(crate) fn palette(id: &str) -> Option<&'static Palette> {
    PALETTES.iter().find(|p| p.id == id)
}

/// A named design for one part: its token defaults (on top of the theme) and
/// the layout options it sets when picked (the part's designer owns them after).
pub(crate) struct Preset {
    pub part: &'static str,
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    /// A JSON object of token defaults.
    pub defaults: &'static str,
    /// A JSON object of layout options, in the part designer's own keys.
    pub layout: &'static str,
}

pub(crate) const PRESETS: &[Preset] = &[
    Preset {
        part: "bar",
        id: "full",
        title: "Full Width",
        summary: "Edge to edge along the top, square corners",
        defaults: r#"{"radius": 0}"#,
        layout: r#"{"position": "top", "margin-top": 0, "margin-bottom": 0, "margin-left": 0, "margin-right": 0}"#,
    },
    Preset {
        part: "bar",
        id: "floating",
        title: "Floating",
        summary: "Inset from the screen edges, rounded",
        defaults: "{}",
        layout: r#"{"position": "top", "margin-top": 8, "margin-bottom": 0, "margin-left": 8, "margin-right": 8}"#,
    },
    Preset {
        part: "bar",
        id: "pills",
        title: "Pills",
        summary: "Each module its own rounded chip, nothing behind",
        defaults: r#"{"radius": 60}"#,
        layout: r#"{"position": "top", "margin-top": 6, "margin-bottom": 0, "margin-left": 8, "margin-right": 8}"#,
    },
    Preset {
        part: "bar",
        id: "island",
        title: "Island",
        summary: "One compact block in the top centre",
        defaults: r#"{"radius": 60}"#,
        layout: r#"{"position": "top", "margin-top": 8, "margin-bottom": 0, "margin-left": 0, "margin-right": 0}"#,
    },
    Preset {
        part: "bar",
        id: "vertical",
        title: "Vertical",
        summary: "Along the left edge",
        defaults: "{}",
        layout: r#"{"position": "left", "margin-top": 8, "margin-bottom": 8, "margin-left": 8, "margin-right": 0}"#,
    },
];

pub(crate) fn presets(part: &str) -> impl Iterator<Item = &'static Preset> + '_ {
    PRESETS.iter().filter(move |p| p.part == part)
}

pub(crate) fn preset(part: &str, id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.part == part && p.id == id)
}

/// One part of the desktop (bar, launcher, ...): which program draws it, its
/// design, and the tokens it overrides.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Part {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub design: Option<String>,
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub overrides: Map<String, Value>,
    /// The design's own options (layout, modules); kept as the designer wrote them.
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub options: Map<String, Value>,
}

pub(crate) const FORMAT: u32 = 1;

/// A whole desktop design: the `.hyedesign` file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Design {
    pub format: u32,
    pub name: String,
    pub theme: Tokens,
    pub parts: BTreeMap<String, Part>,
}

impl Default for Design {
    fn default() -> Self {
        Design {
            format: FORMAT,
            name: "My Desktop".into(),
            theme: Tokens::default(),
            parts: BTreeMap::new(),
        }
    }
}

impl Design {
    pub fn parse(text: &str) -> Result<Design, String> {
        let value: Value =
            serde_json::from_str(text).map_err(|e| format!("Not a desktop design file: {e}"))?;
        let format = value.get("format").and_then(Value::as_u64).unwrap_or(0);
        if format == 0 || value.get("theme").is_none() {
            return Err("Not a desktop design file (no format or theme)".into());
        }
        if format > FORMAT as u64 {
            return Err(format!(
                "This design was saved by a newer version (format {format}); update the editor to open it"
            ));
        }
        serde_json::from_value(value).map_err(|e| format!("The design file is damaged: {e}"))
    }
    pub fn text(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).unwrap_or_default();
        text.push('\n');
        text
    }
    /// The design's defaults for `part`, without its overrides.
    pub fn inherited(&self, part: &str) -> Tokens {
        let defaults = self
            .parts
            .get(part)
            .and_then(|p| p.design.as_deref())
            .and_then(|id| preset(part, id))
            .and_then(|p| serde_json::from_str::<Map<String, Value>>(p.defaults).ok())
            .unwrap_or_default();
        self.theme.with(&defaults)
    }
    /// The tokens `part` uses: override → design default → theme.
    pub fn resolve(&self, part: &str) -> Tokens {
        let inherited = self.inherited(part);
        match self.parts.get(part) {
            Some(p) => inherited.with(&p.overrides),
            None => inherited,
        }
    }
    pub fn overridden(&self, part: &str, key: &str) -> bool {
        self.parts
            .get(part)
            .is_some_and(|p| p.overrides.contains_key(key))
    }
    /// Set `part`'s `key`. A value equal to what it inherits clears the override.
    pub fn set_override(&mut self, part: &str, key: &str, value: Value) {
        let inherited = self.inherited(part).get(key);
        let entry = self.parts.entry(part.to_owned()).or_default();
        if inherited.as_ref() == Some(&value) || token_info(key).is_none() {
            entry.overrides.remove(key);
        } else {
            entry.overrides.insert(key.to_owned(), value);
        }
    }
    pub fn clear_override(&mut self, part: &str, key: &str) {
        if let Some(p) = self.parts.get_mut(part) {
            p.overrides.remove(key);
        }
    }
    pub fn set_theme(&mut self, key: &str, value: Value) {
        let mut layer = Map::new();
        layer.insert(key.to_owned(), value);
        self.theme = self.theme.with(&layer);
    }
    pub fn part(&mut self, part: &str) -> &mut Part {
        self.parts.entry(part.to_owned()).or_default()
    }
}

/// `#rrggbb` (or any CSS colour) as `rgba(r, g, b, alpha)`.
pub(crate) fn with_alpha(color: &str, alpha: f64) -> String {
    match gtk::gdk::RGBA::parse(color) {
        Ok(c) => format!(
            "rgba({}, {}, {}, {:.2})",
            (c.red() * 255.).round(),
            (c.green() * 255.).round(),
            (c.blue() * 255.).round(),
            alpha.clamp(0., 1.)
        ),
        Err(_) => color.to_owned(),
    }
}

/// A colour as `#rrggbb` plus its alpha.
pub(crate) fn hex(color: &str) -> Option<(String, f64)> {
    let c = gtk::gdk::RGBA::parse(color).ok()?;
    let byte = |v: f32| (v * 255.).round().clamp(0., 255.) as u8;
    Some((
        format!(
            "#{:02x}{:02x}{:02x}",
            byte(c.red()),
            byte(c.green()),
            byte(c.blue())
        ),
        c.alpha() as f64,
    ))
}

/// Where the current design lives: `$XDG_CONFIG_HOME/hyprland-editor/desktop.hyedesign`.
pub(crate) fn default_path() -> Option<PathBuf> {
    super::run::config_path("hyprland-editor/desktop.hyedesign")
}

pub(crate) fn load(path: &Path) -> Result<Design, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    Design::parse(&text)
}

/// Write a design file atomically (it is this app's own file: no backup).
pub(crate) fn save(design: &Design, path: &Path) -> Result<(), String> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let temp = dir.join(format!(
        ".{}.{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("design"),
        std::process::id()
    ));
    let written = std::fs::File::create(&temp).and_then(|mut f| {
        f.write_all(design.text().as_bytes())?;
        f.sync_all()
    });
    if let Err(e) = written.and_then(|()| std::fs::rename(&temp, path)) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("Cannot save {}: {e}", path.display()));
    }
    Ok(())
}

/// The design being edited, shared by the Theme page and every part's page.
pub(crate) struct Current {
    pub design: Design,
    /// Where it is saved; `None` keeps it in memory only.
    pub path: Option<PathBuf>,
    /// A note for the Theme page (e.g. why the saved file could not be read).
    pub note: Option<String>,
}

thread_local! {
    static CURRENT: RefCell<Option<Current>> = const { RefCell::new(None) };
}

fn open_default() -> Current {
    let path = default_path();
    match path.as_deref().map(load) {
        Some(Ok(design)) => Current {
            design,
            path,
            note: None,
        },
        Some(Err(e)) if path.as_deref().is_some_and(Path::exists) => Current {
            design: Design::default(),
            // Never overwrite a file that could not be read.
            path: None,
            note: Some(format!(
                "{e}. Changes are kept in memory until you save as a new file."
            )),
        },
        _ => Current {
            design: Design::default(),
            path,
            note: None,
        },
    }
}

/// Run `f` on the current design, reading the saved one on first use.
pub(crate) fn with<R>(f: impl FnOnce(&mut Current) -> R) -> R {
    CURRENT.with(|c| {
        let mut c = c.borrow_mut();
        f(c.get_or_insert_with(open_default))
    })
}

/// The tokens `part` uses in the current design.
pub(crate) fn resolved(part: &str) -> Tokens {
    with(|c| c.design.resolve(part))
}

/// Save the current design where it lives (nothing when it has no path).
pub(crate) fn save_current() -> Result<(), String> {
    with(|c| match &c.path {
        Some(path) => save(&c.design, path),
        None => Ok(()),
    })
}

thread_local! {
    static SAVE_PENDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Save the current design shortly, once edits pause.
pub(crate) fn save_later() {
    if SAVE_PENDING.with(|p| p.replace(true)) {
        return;
    }
    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(600), save_now);
}

/// Save now if an edit is waiting to be saved. A failure is shown on the Theme page.
pub(crate) fn save_now() {
    if !SAVE_PENDING.with(|p| p.replace(false)) {
        return;
    }
    if let Err(e) = save_current() {
        with(|c| c.note = Some(e));
    }
}

/// Replace the current design (Open, tests).
pub(crate) fn replace(design: Design, path: Option<PathBuf>) {
    CURRENT.with(|c| {
        *c.borrow_mut() = Some(Current {
            design,
            path,
            note: None,
        })
    });
}

#[cfg(test)]
pub(crate) fn forget() {
    CURRENT.with(|c| c.borrow_mut().take());
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn palettes_are_complete_colours_and_distinct() {
        let mut ids = std::collections::BTreeSet::new();
        for p in &PALETTES {
            assert!(ids.insert(p.id));
            for c in p.colours {
                assert!(hex(c).is_some_and(|(h, a)| h == c && a == 1.), "{c}");
            }
            let mut t = Tokens::default();
            p.paint(&mut t);
            assert!(p.matches(&t));
        }
        assert!(PALETTES[0].matches(&Tokens::default()));
        assert!(!PALETTES[1].matches(&Tokens::default()));
    }
    #[test]
    fn every_token_has_a_control_and_the_right_type() {
        let t = Tokens::default();
        let Value::Object(map) = serde_json::to_value(&t).unwrap() else {
            panic!()
        };
        let listed: Vec<&str> = GROUPS
            .iter()
            .flat_map(|g| g.1.iter().map(|t| t.key))
            .collect();
        assert_eq!(listed.len(), map.len());
        for key in listed {
            let value = t.get(key).unwrap();
            match token_info(key).unwrap().kind {
                Kind::Color | Kind::Text => assert!(value.is_string(), "{key}"),
                Kind::Int(_) | Kind::Weight => assert!(value.is_u64(), "{key}"),
                Kind::Fraction => assert!(value.is_f64(), "{key}"),
                Kind::Switch => assert!(value.is_boolean(), "{key}"),
            }
        }
    }
    #[test]
    fn values_resolve_override_then_design_then_theme() {
        let mut d = Design::default();
        assert_eq!(d.resolve("bar"), d.theme);
        d.part("bar").design = Some("full".into());
        assert_eq!(d.resolve("bar").radius, 0, "design default");
        assert_eq!(d.resolve("launcher").radius, d.theme.radius);
        d.set_override("bar", "radius", json!(4));
        assert_eq!(d.resolve("bar").radius, 4, "override wins");
        assert!(d.overridden("bar", "radius"));
        // Setting what the part inherits clears the override.
        d.set_override("bar", "radius", json!(0));
        assert!(!d.overridden("bar", "radius"));
        d.set_override("bar", "accent", json!("#ff0000"));
        d.set_theme("accent", json!("#00ff00"));
        assert_eq!(d.resolve("bar").accent, "#ff0000");
        assert_eq!(d.resolve("launcher").accent, "#00ff00");
        d.clear_override("bar", "accent");
        assert_eq!(d.resolve("bar").accent, "#00ff00");
        // Wrong types and unknown keys are ignored.
        d.set_theme("radius", json!("big"));
        d.set_override("bar", "nonsense", json!(1));
        assert_eq!(d.theme.radius, Tokens::default().radius);
        assert!(!d.overridden("bar", "nonsense"));
    }
    #[test]
    fn design_files_round_trip_and_refuse_others() {
        let mut d = Design {
            name: "Test".into(),
            ..Design::default()
        };
        d.set_theme("font", json!("Inter"));
        d.part("bar").program = Some("quickshell".into());
        d.set_override("bar", "opacity", json!(0.5));
        d.part("bar")
            .options
            .insert("position".into(), json!("top"));
        let again = Design::parse(&d.text()).unwrap();
        assert_eq!(again, d);
        assert!(Design::parse("{}").is_err());
        assert!(Design::parse("[1]").is_err());
        assert!(Design::parse(r#"{"format": 9, "theme": {}}"#)
            .unwrap_err()
            .contains("newer"));
        // Missing tokens take their defaults.
        let partial = Design::parse(r#"{"format": 1, "theme": {"radius": 3}}"#).unwrap();
        assert_eq!(partial.theme.radius, 3);
        assert_eq!(partial.theme.accent, Tokens::default().accent);
    }
    #[test]
    fn presets_parse_and_stay_within_token_ranges() {
        for p in PRESETS {
            let defaults: Map<String, Value> = serde_json::from_str(p.defaults).unwrap();
            let layout: Map<String, Value> = serde_json::from_str(p.layout).unwrap();
            assert!(layout.contains_key("position"), "{}", p.id);
            for (key, value) in &defaults {
                let token = token_info(key).unwrap();
                if let Kind::Int(max) = token.kind {
                    assert!(value.as_u64().unwrap() <= max as u64, "{}: {key}", p.id);
                }
            }
        }
        assert_eq!(presets("bar").count(), 5);
    }
    #[test]
    fn saving_is_atomic_and_loads_back() {
        let dir = std::env::temp_dir().join(format!("hye-design-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("a").join("desktop.hyedesign");
        let mut d = Design::default();
        d.set_theme("gap", json!(20));
        save(&d, &path).unwrap();
        save(&d, &path).unwrap();
        assert_eq!(load(&path).unwrap(), d);
        let leftovers = std::fs::read_dir(path.parent().unwrap()).unwrap().count();
        assert_eq!(leftovers, 1, "no temp files left");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn colours_convert_between_hex_and_rgba() {
        assert_eq!(with_alpha("#1e1e2e", 0.85), "rgba(30, 30, 46, 0.85)");
        let (h, a) = hex("rgba(30, 30, 46, 0.85)").unwrap();
        assert_eq!(h, "#1e1e2e");
        assert!((a - 0.85).abs() < 1e-6);
        assert_eq!(hex("nope"), None);
    }
}
