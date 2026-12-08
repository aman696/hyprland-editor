//! Waybar designer model: the bar's JSON config (kept whole, so keys this app
//! doesn't edit survive), a style turned into `style.css`, a drawn preview, and
//! the files Try and Apply write.
use super::theme::{hex, with_alpha, Tokens};
use serde_json::{json, Map, Value};

/// Built-in modules offered in the layout editor: (name, label, sample text).
pub(crate) const MODULES: &[(&str, &str, &str)] = &[
    ("hyprland/workspaces", "Workspaces", ""),
    ("hyprland/window", "Window Title", "Terminal — ~/projects"),
    ("hyprland/submap", "Submap", "resize"),
    ("clock", "Clock", ""),
    ("battery", "Battery", "87%"),
    ("network", "Network", "Wi-Fi 72%"),
    ("pulseaudio", "Audio", "Vol 45%"),
    ("backlight", "Brightness", "Light 60%"),
    ("cpu", "CPU", "CPU 12%"),
    ("memory", "Memory", "RAM 38%"),
    ("temperature", "Temperature", "52°C"),
    ("idle_inhibitor", "Idle Inhibitor", "Awake"),
    ("tray", "Tray", ""),
];

pub(crate) fn label(module: &str) -> String {
    MODULES
        .iter()
        .find(|m| m.0 == module)
        .map_or_else(|| module.to_owned(), |m| m.1.to_owned())
}

pub(crate) const ZONES: [(&str, &str); 3] = [
    ("modules-left", "Left"),
    ("modules-center", "Centre"),
    ("modules-right", "Right"),
];

/// The look, written to `style.css`. Stored in the CSS's first line so a file
/// this app wrote opens with the same values.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Style {
    pub font: String,
    pub font_size: u32,
    pub background: String,
    pub foreground: String,
    pub accent: String,
    /// Text on the active workspace; empty uses the background colour.
    pub accent_text: String,
    pub rounding: u32,
    pub padding: u32,
    /// The bar design (`pills`, `island`, ...); empty draws one solid bar.
    pub design: String,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            font: "sans-serif".into(),
            font_size: 13,
            background: "rgba(30, 30, 46, 0.85)".into(),
            foreground: "#cdd6f4".into(),
            accent: "#89b4fa".into(),
            accent_text: String::new(),
            rounding: 10,
            padding: 10,
            design: String::new(),
        }
    }
}

const STYLE_MARKER: &str = "/* hyprland-editor style: ";

/// The tokens the bar's style is made from, in the order its Look rows show them.
pub(crate) const STYLE_TOKENS: [&str; 9] = [
    "font",
    "font_size",
    "background",
    "opacity",
    "text",
    "accent",
    "accent_text",
    "radius",
    "padding",
];

impl Style {
    /// The bar's style from the tokens it resolves to.
    pub fn from_tokens(t: &Tokens) -> Style {
        Style {
            font: t.font.clone(),
            font_size: t.font_size,
            background: with_alpha(&t.background, t.opacity),
            foreground: t.text.clone(),
            accent: t.accent.clone(),
            accent_text: t.accent_text.clone(),
            rounding: t.radius,
            padding: t.padding,
            design: String::new(),
        }
    }
    /// This style as token overrides (a bar styled before the shared theme).
    pub fn tokens(&self) -> Vec<(&'static str, Value)> {
        let mut out = vec![
            ("font", json!(self.font)),
            ("font_size", json!(self.font_size)),
            ("radius", json!(self.rounding)),
            ("padding", json!(self.padding)),
        ];
        if let Some((bg, alpha)) = hex(&self.background) {
            out.push(("background", json!(bg)));
            out.push(("opacity", json!((alpha * 100.).round() / 100.)));
        }
        for (key, colour) in [
            ("text", &self.foreground),
            ("accent", &self.accent),
            ("accent_text", &self.accent_text),
        ] {
            if let Some((c, _)) = hex(colour) {
                out.push((key, json!(c)));
            }
        }
        out
    }
    pub fn css(&self) -> String {
        let marker = serde_json::to_string(self).unwrap_or_default();
        format!(
            "{STYLE_MARKER}{marker} */\n\
             * {{\n  font-family: \"{font}\";\n  font-size: {size}px;\n  min-height: 0;\n}}\n\n\
             window#waybar {{\n  background: {bg};\n  color: {fg};\n  border-radius: {r}px;\n}}\n\n\
             #workspaces button {{\n  padding: 0 6px;\n  color: {fg};\n  background: transparent;\n  border-radius: {r}px;\n}}\n\n\
             #workspaces button.active {{\n  background: {accent};\n  color: {bgsolid};\n}}\n\n\
             .modules-left > widget > *, .modules-center > widget > *, .modules-right > widget > * {{\n  padding: 0 {pad}px;\n}}\n{extra}",
            font = self.font.replace('"', ""),
            size = self.font_size,
            bg = self.background,
            fg = self.foreground,
            accent = self.accent,
            bgsolid = if self.accent_text.is_empty() {
                solid(&self.background)
            } else {
                self.accent_text.clone()
            },
            r = self.rounding,
            pad = self.padding,
            extra = match self.design.as_str() {
                // No bar behind: each module is its own chip.
                "pills" => format!(
                    "\nwindow#waybar {{\n  background: transparent;\n}}\n\n\
                     .modules-left > widget > *, .modules-center > widget > *, .modules-right > widget > * {{\n  background: {bg};\n  border-radius: {r}px;\n  margin: 0 2px;\n}}\n",
                    bg = self.background,
                    r = self.rounding
                ),
                // Only the centre group has a background.
                "island" => format!(
                    "\nwindow#waybar {{\n  background: transparent;\n}}\n\n\
                     .modules-center {{\n  background: {bg};\n  border-radius: {r}px;\n  padding: 0 {pad}px;\n}}\n",
                    bg = self.background,
                    r = self.rounding,
                    pad = self.padding
                ),
                _ => String::new(),
            },
        )
    }
    /// The style a CSS file was written from, when this app wrote it.
    pub fn from_css(css: &str) -> Option<Style> {
        let line = css.lines().next()?.strip_prefix(STYLE_MARKER)?;
        serde_json::from_str(line.strip_suffix(" */")?).ok()
    }
}

/// `rgba(r, g, b, a)` → `rgb(r, g, b)`; other colours unchanged.
fn solid(color: &str) -> String {
    match parse_color(color) {
        Some(c) => format!(
            "rgb({}, {}, {})",
            (c.red() * 255.).round(),
            (c.green() * 255.).round(),
            (c.blue() * 255.).round()
        ),
        None => color.to_owned(),
    }
}

pub(crate) fn parse_color(color: &str) -> Option<gtk::gdk::RGBA> {
    gtk::gdk::RGBA::parse(color).ok()
}

/// Remove `//` and `/* */` comments and trailing commas, so a JSONC file parses as JSON.
pub(crate) fn strip_jsonc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let (mut in_string, mut escaped) = (false, false);
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            _ => out.push(c),
        }
    }
    // Trailing commas: a comma followed only by whitespace and a closer.
    let mut cleaned = String::with_capacity(out.len());
    let bytes: Vec<char> = out.chars().collect();
    let mut in_string = false;
    let mut escaped = false;
    for (i, &c) in bytes.iter().enumerate() {
        if in_string {
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_string = false,
                _ => {}
            }
        } else if c == '"' {
            in_string = true;
        } else if c == ',' {
            let next = bytes[i + 1..].iter().find(|c| !c.is_whitespace());
            if matches!(next, Some('}') | Some(']') | None) {
                continue;
            }
        }
        cleaned.push(c);
    }
    cleaned
}

/// A bar config: the first bar of a Waybar config file, as a JSON object.
#[derive(Clone, Debug, PartialEq)]
/// Further bars of an array config are kept as they are.
pub(crate) struct Bar(pub Map<String, Value>, pub Vec<Value>);

impl Default for Bar {
    fn default() -> Self {
        let Value::Object(map) = json!({
            "layer": "top",
            "position": "top",
            "height": 32,
            "spacing": 4,
            "margin-top": 6,
            "margin-left": 8,
            "margin-right": 8,
            "modules-left": ["hyprland/workspaces", "hyprland/window"],
            "modules-center": ["clock"],
            "modules-right": ["pulseaudio", "network", "battery", "tray"],
            "clock": { "format": "{:%H:%M}", "format-alt": "{:%A, %d %B %Y}" },
            "battery": { "format": "{capacity}% {icon}", "format-icons": ["", "", "", "", ""] },
            "network": { "format-wifi": "{essid} {signalStrength}%", "format-ethernet": "Wired", "format-disconnected": "Offline" },
            "pulseaudio": { "format": "{volume}% {icon}", "format-muted": "Muted", "on-click": "pavucontrol" },
            "tray": { "spacing": 8 }
        }) else {
            unreachable!()
        };
        Bar(map, Vec::new())
    }
}

impl Bar {
    /// Parse a config file's text: one bar object, or the first of an array.
    pub fn parse(text: &str) -> Result<Bar, String> {
        let value: Value = serde_json::from_str(&strip_jsonc(text))
            .map_err(|e| format!("Not a JSON(C) Waybar config: {e}"))?;
        match value {
            Value::Object(map) => Ok(Bar(map, Vec::new())),
            Value::Array(items) => {
                let mut items = items.into_iter();
                match items.next() {
                    Some(Value::Object(map)) => Ok(Bar(map, items.collect())),
                    _ => Err("The config's first bar is not an object".into()),
                }
            }
            _ => Err("A Waybar config is an object or an array of bars".into()),
        }
    }
    pub fn text(&self) -> String {
        let first = Value::Object(self.0.clone());
        let value = if self.1.is_empty() {
            first
        } else {
            Value::Array(
                std::iter::once(first)
                    .chain(self.1.iter().cloned())
                    .collect(),
            )
        };
        let body = serde_json::to_string_pretty(&value).unwrap_or_default();
        format!("// Waybar config written by hyprland-editor.\n{body}\n")
    }
    pub fn str(&self, key: &str, default: &str) -> String {
        self.0
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or(default)
            .to_owned()
    }
    pub fn int(&self, key: &str, default: i64) -> i64 {
        self.0.get(key).and_then(Value::as_i64).unwrap_or(default)
    }
    pub fn set(&mut self, key: &str, value: Value) {
        self.0.insert(key.to_owned(), value);
    }
    pub fn zone(&self, zone: &str) -> Vec<String> {
        self.0
            .get(zone)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn set_zone(&mut self, zone: &str, modules: Vec<String>) {
        self.set(
            zone,
            Value::Array(modules.into_iter().map(Value::String).collect()),
        );
    }
    /// A module's option, e.g. `("clock", "format")`.
    pub fn option(&self, module: &str, key: &str) -> Option<String> {
        self.0.get(module)?.get(key)?.as_str().map(str::to_owned)
    }
    pub fn set_option(&mut self, module: &str, key: &str, value: &str) {
        let entry = self
            .0
            .entry(module.to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        if let Some(map) = entry.as_object_mut() {
            map.insert(key.to_owned(), Value::String(value.to_owned()));
        }
    }
    /// Move `module` from wherever it is to `zone` at `index` (clamped).
    pub fn place(&mut self, module: &str, zone: &str, index: usize) {
        for (z, _) in ZONES {
            let mut list = self.zone(z);
            if let Some(at) = list.iter().position(|m| m == module) {
                list.remove(at);
                self.set_zone(z, list);
            }
        }
        let mut list = self.zone(zone);
        list.insert(index.min(list.len()), module.to_owned());
        self.set_zone(zone, list);
    }
    pub fn remove(&mut self, module: &str) {
        for (z, _) in ZONES {
            let list: Vec<String> = self.zone(z).into_iter().filter(|m| m != module).collect();
            self.set_zone(z, list);
        }
    }
    pub fn vertical(&self) -> bool {
        matches!(self.str("position", "top").as_str(), "left" | "right")
    }
}

/// What the preview shows for a module: a sample, or the formatted time.
pub(crate) fn sample(bar: &Bar, module: &str) -> String {
    if module == "clock" {
        let format = bar
            .option("clock", "format")
            .unwrap_or_else(|| "{:%H:%M}".into());
        return clock_text(&format);
    }
    if let Some(custom) = module.strip_prefix("custom/") {
        return bar
            .option(module, "format")
            .filter(|f| !f.contains('{'))
            .unwrap_or_else(|| custom.to_owned());
    }
    MODULES
        .iter()
        .find(|m| m.0 == module)
        .map_or_else(|| label(module), |m| m.2.to_owned())
}

/// Waybar's `{:%H:%M}` clock formats, rendered with the same strftime codes.
pub(crate) fn clock_text(format: &str) -> String {
    let now = gtk::glib::DateTime::from_local(2026, 11, 29, 9, 41, 0.)
        .or_else(|_| gtk::glib::DateTime::now_local());
    let Ok(now) = now else {
        return "09:41".into();
    };
    let mut out = String::new();
    let mut rest = format;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        let inner = &rest[start + 1..start + end];
        let spec = inner.strip_prefix(':').unwrap_or("%H:%M");
        out.push_str(&now.format(spec).map(|s| s.to_string()).unwrap_or_default());
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

/// Draw the desktop with the bar: wallpaper, two windows, and the bar's
/// modules in their zones. Labelled "Preview".
pub(crate) fn draw(cr: &gtk::cairo::Context, width: f64, height: f64, bar: &Bar, style: &Style) {
    let rgba = |c: &str, fallback: (f64, f64, f64, f64)| {
        parse_color(c).map_or(fallback, |c| {
            (
                c.red() as f64,
                c.green() as f64,
                c.blue() as f64,
                c.alpha() as f64,
            )
        })
    };
    let set =
        |cr: &gtk::cairo::Context, c: (f64, f64, f64, f64)| cr.set_source_rgba(c.0, c.1, c.2, c.3);
    let background = rgba(&style.background, (0.1, 0.1, 0.15, 0.85));
    let accent = rgba(&style.accent, (0.54, 0.7, 0.98, 1.));
    // The scene takes the look's colours: a dark wash of the bar background
    // that leans toward the accent, so every look's preview matches it.
    let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let wall = gtk::cairo::LinearGradient::new(0., 0., width, height);
    wall.add_color_stop_rgb(
        0.,
        mix(background.0, accent.0, 0.15) * 0.8,
        mix(background.1, accent.1, 0.15) * 0.8,
        mix(background.2, accent.2, 0.15) * 0.8,
    );
    wall.add_color_stop_rgb(
        1.,
        mix(background.0, accent.0, 0.4),
        mix(background.1, accent.1, 0.4),
        mix(background.2, accent.2, 0.4),
    );
    let _ = cr.set_source(&wall);
    cr.rectangle(0., 0., width, height);
    let _ = cr.fill();
    let scale = (width / 1280.).clamp(0.35, 1.5);
    let thick = bar.int("height", 32).clamp(16, 120) as f64 * scale;
    let (mt, mb, ml, mr) = (
        bar.int("margin-top", 0) as f64 * scale,
        bar.int("margin-bottom", 0) as f64 * scale,
        bar.int("margin-left", 0) as f64 * scale,
        bar.int("margin-right", 0) as f64 * scale,
    );
    let position = bar.str("position", "top");
    let (bx, by, bw, bh) = match position.as_str() {
        "bottom" => (ml, height - mb - thick, width - ml - mr, thick),
        "left" => (ml, mt, thick, height - mt - mb),
        "right" => (width - mr - thick, mt, thick, height - mt - mb),
        _ => (ml, mt, width - ml - mr, thick),
    };
    // Windows tile in the space the bar leaves.
    let gap = 10. * scale;
    let (ax, ay, aw, ah) = match position.as_str() {
        "bottom" => (0., 0., width, by),
        "left" => (bx + bw, 0., width - bx - bw, height),
        "right" => (0., 0., bx, height),
        _ => (0., by + bh, width, height - by - bh),
    };
    for (i, (fx, fw)) in [(0., 0.55), (0.55, 0.45)].iter().enumerate() {
        let x = ax + aw * fx + gap;
        let w = aw * fw - gap * if i == 0 { 1.5 } else { 2. };
        rounded(cr, x, ay + gap, w, ah - 2. * gap, 8. * scale);
        cr.set_source_rgba(
            background.0 * 0.8,
            background.1 * 0.8,
            background.2 * 0.8,
            0.92,
        );
        let _ = cr.fill_preserve();
        cr.set_source_rgba(accent.0, accent.1, accent.2, if i == 0 { 1. } else { 0.35 });
        cr.set_line_width(2.);
        let _ = cr.stroke();
    }
    let chips = style.design == "pills";
    let island = style.design == "island";
    if !chips && !island {
        rounded(cr, bx, by, bw, bh, style.rounding as f64 * scale);
        set(cr, background);
        let _ = cr.fill();
    }
    let fg = rgba(&style.foreground, (0.9, 0.9, 0.95, 1.));
    let font = (style.font_size.clamp(6, 40) as f64) * scale;
    cr.select_font_face(
        &style.font,
        gtk::cairo::FontSlant::Normal,
        gtk::cairo::FontWeight::Normal,
    );
    cr.set_font_size(font);
    let pad = style.padding as f64 * scale;
    let spacing = bar.int("spacing", 4) as f64 * scale;
    let vertical = bar.vertical();
    // Each module is a run of pieces (workspaces: five buttons).
    let pieces = |module: &str| -> Vec<(String, bool)> {
        match module {
            "hyprland/workspaces" => (1..=5).map(|n| (n.to_string(), n == 1)).collect(),
            "tray" => vec![("● ●".into(), false)],
            m => vec![(sample(bar, m), false)],
        }
    };
    let extent = |text: &str| {
        cr.text_extents(text)
            .map(|e| if vertical { font * 1.2 } else { e.x_advance() })
            .unwrap_or(font)
    };
    let length = |modules: &[String]| -> f64 {
        modules
            .iter()
            .map(|m| {
                pieces(m)
                    .iter()
                    .map(|(t, _)| extent(t) + 2. * pad)
                    .sum::<f64>()
                    + spacing
            })
            .sum::<f64>()
            - if modules.is_empty() { 0. } else { spacing }
    };
    let main = if vertical { bh } else { bw };
    for (zone, _) in ZONES {
        let modules = bar.zone(zone);
        let total = length(&modules);
        let mut at = match zone {
            "modules-left" => pad,
            "modules-center" => (main - total) / 2.,
            _ => main - total - pad,
        };
        if island && zone == "modules-center" && !modules.is_empty() {
            let (x, y, w, h) = if vertical {
                (bx, by + at - pad, bw, total + 2. * pad)
            } else {
                (bx + at - pad, by, total + 2. * pad, bh)
            };
            rounded(cr, x, y, w, h, style.rounding as f64 * scale);
            set(cr, background);
            let _ = cr.fill();
        }
        for module in &modules {
            if chips {
                let size: f64 = pieces(module)
                    .iter()
                    .map(|(t, _)| extent(t) + 2. * pad)
                    .sum();
                let (x, y, w, h) = if vertical {
                    (bx, by + at, bw, size)
                } else {
                    (bx + at, by, size, bh)
                };
                rounded(cr, x, y, w, h, style.rounding as f64 * scale);
                set(cr, background);
                let _ = cr.fill();
            }
            for (text, active) in pieces(module) {
                let size = extent(&text) + 2. * pad;
                let (cx, cy, cw, ch) = if vertical {
                    (bx + 3., by + at, bw - 6., size)
                } else {
                    (bx + at, by + 3., size, bh - 6.)
                };
                if active {
                    rounded(cr, cx, cy, cw, ch, style.rounding as f64 * scale * 0.7);
                    set(cr, accent);
                    let _ = cr.fill();
                }
                let shown = if vertical {
                    text.chars().take(3).collect::<String>()
                } else {
                    text.clone()
                };
                let w = cr.text_extents(&shown).map(|e| e.x_advance()).unwrap_or(0.);
                cr.move_to(cx + (cw - w) / 2., cy + ch / 2. + font * 0.35);
                set(cr, if active { (0.1, 0.1, 0.15, 1.) } else { fg });
                let _ = cr.show_text(&shown);
                at += size;
            }
            at += spacing;
        }
    }
    cr.select_font_face(
        "sans-serif",
        gtk::cairo::FontSlant::Normal,
        gtk::cairo::FontWeight::Normal,
    );
    cr.set_font_size(11.);
    cr.set_source_rgba(1., 1., 1., 0.7);
    let (tx, ty) = if position == "bottom" {
        (8., 16.)
    } else {
        (8., height - 8.)
    };
    cr.move_to(tx, ty);
    let _ = cr.show_text("Preview");
}

fn rounded(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.).min(h / 2.).max(0.);
    use std::f64::consts::PI;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2., 0.);
    cr.arc(x + w - r, y + h - r, r, 0., PI / 2.);
    cr.arc(x + r, y + h - r, r, PI / 2., PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jsonc_comments_and_trailing_commas_are_removed() {
        let text = r#"// top comment
{
  "layer": "top", // trailing
  /* block */ "format": "a // not a comment, \"quoted\"",
  "modules-left": ["clock",],
}"#;
        let bar = Bar::parse(text).unwrap();
        assert_eq!(bar.str("layer", ""), "top");
        assert_eq!(bar.str("format", ""), "a // not a comment, \"quoted\"");
        assert_eq!(bar.zone("modules-left"), vec!["clock"]);
    }
    #[test]
    fn the_first_bar_of_an_array_is_edited_and_unknown_keys_survive() {
        let mut bar =
            Bar::parse(r#"[{"position": "bottom", "custom/x": {"exec": "date"}}, {}]"#).unwrap();
        bar.set("height", json!(40));
        let again = Bar::parse(&bar.text()).unwrap();
        assert_eq!(again.str("position", ""), "bottom");
        assert_eq!(again.int("height", 0), 40);
        assert_eq!(again.0["custom/x"]["exec"], "date");
        assert_eq!(again.1, vec![json!({})], "the second bar is kept");
    }
    #[test]
    fn modules_move_between_zones() {
        let mut bar = Bar::default();
        bar.place("clock", "modules-right", 0);
        assert!(bar.zone("modules-center").is_empty());
        assert_eq!(bar.zone("modules-right")[0], "clock");
        bar.place("clock", "modules-right", 99);
        assert_eq!(bar.zone("modules-right").last().unwrap(), "clock");
        bar.remove("clock");
        assert!(!bar.zone("modules-right").contains(&"clock".to_owned()));
        bar.set_option("clock", "format", "{:%H}");
        assert_eq!(bar.option("clock", "format").unwrap(), "{:%H}");
    }
    #[test]
    fn style_round_trips_through_its_own_css() {
        let style = Style {
            accent: "#ff0000".into(),
            rounding: 3,
            ..Style::default()
        };
        let css = style.css();
        assert!(css.contains("border-radius: 3px"));
        assert!(css.contains("color: rgb(30, 30, 46)"), "{css}");
        assert_eq!(Style::from_css(&css), Some(style));
        assert_eq!(Style::from_css("window#waybar {}"), None);
    }
    #[test]
    fn styles_come_from_tokens_and_old_styles_become_overrides() {
        let t = Tokens {
            opacity: 0.5,
            accent_text: "#000000".into(),
            ..Tokens::default()
        };
        let style = Style::from_tokens(&t);
        assert!(style.background.ends_with("0.50)"), "{}", style.background);
        assert!(style.css().contains("color: #000000"));
        let mut design = super::super::theme::Design::default();
        for (key, value) in Style::default().tokens() {
            design.set_override("bar", key, value);
        }
        let back = Style::from_tokens(&design.resolve("bar"));
        assert_eq!(back.background, Style::default().background);
        assert_eq!(back.foreground, Style::default().foreground);
        assert_eq!(back.rounding, Style::default().rounding);
    }
    #[test]
    fn clock_formats_use_strftime_codes() {
        assert_eq!(clock_text("{:%H:%M}"), "09:41");
        assert_eq!(clock_text("at {:%H}h"), "at 09h");
    }
    #[test]
    fn the_preview_draws_every_position() {
        let surface =
            gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 640, 360).unwrap();
        let cr = gtk::cairo::Context::new(&surface).unwrap();
        for position in ["top", "bottom", "left", "right"] {
            for design in ["", "pills", "island"] {
                let mut bar = Bar::default();
                bar.set("position", json!(position));
                let style = Style {
                    design: design.into(),
                    ..Style::default()
                };
                draw(&cr, 640., 360., &bar, &style);
            }
        }
        let pills = Style {
            design: "pills".into(),
            ..Style::default()
        };
        assert!(pills.css().contains("background: transparent"));
    }
}
