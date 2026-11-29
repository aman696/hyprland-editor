//! hyprlock.conf, Hyprland's lock screen config: a line-preserving reader and
//! editor for its hyprlang blocks. Values are edited in place; comments,
//! variables and options the editor does not show are kept byte for byte.
//! Option names and defaults follow hyprlock 0.9.7 (`ConfigManager.cpp`).

/// A block such as `label { ... }`: its path (`auth:fingerprint`), the line
/// that opens it and the line that closes it.
#[derive(Clone, Debug, PartialEq)]
struct Block {
    path: String,
    open: usize,
    close: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Doc {
    lines: Vec<String>,
    blocks: Vec<Block>,
}

/// `key = value # comment` → (indent, key, value, rest) when the line assigns.
fn assignment(line: &str) -> Option<(usize, &str, &str, &str)> {
    let indent = line.len() - line.trim_start().len();
    let body = &line[indent..];
    if body.starts_with('#') || body.starts_with('$') {
        return None;
    }
    let eq = body.find('=')?;
    let key = body[..eq].trim();
    if key.is_empty() || key.contains(char::is_whitespace) || key.contains('{') {
        return None;
    }
    let after = &body[eq + 1..];
    // A comment starts at " #" outside a value's own `##` escape.
    let cut = after
        .match_indices(" #")
        .find(|(i, _)| !after[i + 1..].starts_with("##"))
        .map_or(after.len(), |(i, _)| i);
    Some((indent, key, after[..cut].trim(), &after[cut..]))
}

impl Doc {
    pub fn parse(text: &str) -> Result<Doc, String> {
        let lines: Vec<String> = text.lines().map(str::to_owned).collect();
        let mut blocks = vec![];
        let mut stack: Vec<(String, usize)> = vec![];
        for (i, line) in lines.iter().enumerate() {
            let code = line.split(" #").next().unwrap_or("").trim();
            if code.starts_with('#') {
                continue;
            }
            if let Some(name) = code.strip_suffix('{') {
                let name = name.trim();
                if name.is_empty() || name.contains(char::is_whitespace) || name.contains('=') {
                    return Err(format!("Line {}: unsupported block header", i + 1));
                }
                let path = stack
                    .last()
                    .map_or(name.to_owned(), |(p, _)| format!("{p}:{name}"));
                stack.push((path, i));
            } else if code == "}" {
                let (path, open) = stack
                    .pop()
                    .ok_or_else(|| format!("Line {}: closing brace without a block", i + 1))?;
                blocks.push(Block {
                    path,
                    open,
                    close: i,
                });
            }
        }
        if let Some((path, open)) = stack.pop() {
            return Err(format!("Line {}: {path} block is never closed", open + 1));
        }
        blocks.sort_by_key(|b| b.open);
        Ok(Doc { lines, blocks })
    }

    pub fn text(&self) -> String {
        let mut text = self.lines.join("\n");
        text.push('\n');
        text
    }

    /// The innermost block containing `line`.
    fn block_of(&self, line: usize) -> Option<&Block> {
        self.blocks
            .iter()
            .filter(|b| b.open < line && line < b.close)
            .max_by_key(|b| b.open)
    }

    /// Top-level widget blocks of `kind`, in file order.
    pub fn widgets(&self, kind: &str) -> usize {
        self.blocks.iter().filter(|b| b.path == kind).count()
    }

    fn widget(&self, kind: &str, index: usize) -> Option<&Block> {
        self.blocks.iter().filter(|b| b.path == kind).nth(index)
    }

    /// Lines assigning `key` directly inside `block` (not in nested blocks).
    fn find_in(&self, block: &Block, key: &str) -> Option<usize> {
        (block.open + 1..block.close)
            .filter(|i| {
                self.block_of(*i) == Some(block)
                    && assignment(&self.lines[*i]).is_some_and(|(_, k, _, _)| k == key)
            })
            .next_back()
    }

    /// A widget's value of `key`, as written.
    pub fn widget_value(&self, kind: &str, index: usize, key: &str) -> Option<String> {
        let block = self.widget(kind, index)?;
        let line = self.find_in(block, key)?;
        assignment(&self.lines[line]).map(|(_, _, v, _)| v.to_owned())
    }

    pub fn set_widget_value(&mut self, kind: &str, index: usize, key: &str, value: &str) {
        let Some(block) = self.widget(kind, index).cloned() else {
            return;
        };
        match self.find_in(&block, key) {
            Some(line) => self.replace_value(line, value),
            None => {
                let indent = self.child_indent(&block);
                self.insert(block.close, format!("{indent}{key} = {value}"));
            }
        }
    }

    /// A global option by its full path (`general:hide_cursor`,
    /// `auth:fingerprint:enabled`), from blocks or top-level `a:b = c` lines.
    pub fn value(&self, path: &str) -> Option<String> {
        self.find_path(path)
            .and_then(|line| assignment(&self.lines[line]).map(|(_, _, v, _)| v.to_owned()))
    }

    fn find_path(&self, path: &str) -> Option<usize> {
        (0..self.lines.len())
            .filter(|i| {
                assignment(&self.lines[*i]).is_some_and(|(_, key, _, _)| {
                    let full = match self.block_of(*i) {
                        Some(b) => format!("{}:{key}", b.path),
                        None => key.to_owned(),
                    };
                    full == path
                })
            })
            .next_back()
    }

    pub fn set_value(&mut self, path: &str, value: &str) {
        if let Some(line) = self.find_path(path) {
            self.replace_value(line, value);
            return;
        }
        let (parent, key) = path.rsplit_once(':').unwrap_or(("", path));
        if let Some(block) = self.blocks.iter().find(|b| b.path == parent).cloned() {
            let indent = self.child_indent(&block);
            self.insert(block.close, format!("{indent}{key} = {value}"));
        } else {
            self.append(&[String::new(), format!("{path} = {value}")]);
        }
    }

    /// Append a widget block with `entries` and return its index.
    pub fn add_widget(&mut self, kind: &str, entries: &[(&str, &str)]) -> usize {
        let mut lines = vec![String::new(), format!("{kind} {{")];
        lines.extend(entries.iter().map(|(k, v)| format!("    {k} = {v}")));
        lines.push("}".into());
        self.append(&lines);
        self.widgets(kind) - 1
    }

    pub fn remove_widget(&mut self, kind: &str, index: usize) {
        let Some(block) = self.widget(kind, index).cloned() else {
            return;
        };
        let mut start = block.open;
        // Take one blank line before the block with it.
        if start > 0 && self.lines[start - 1].trim().is_empty() {
            start -= 1;
        }
        self.lines.drain(start..=block.close);
        *self = Doc::parse(&self.text()).expect("a removed block keeps the file well formed");
    }

    fn replace_value(&mut self, line: usize, value: &str) {
        if let Some((indent, key, _, rest)) = assignment(&self.lines[line]) {
            let rest = rest.to_owned();
            self.lines[line] = format!("{}{key} = {value}{rest}", " ".repeat(indent));
        }
    }

    fn child_indent(&self, block: &Block) -> String {
        (block.open + 1..block.close)
            .find_map(|i| assignment(&self.lines[i]).map(|(n, _, _, _)| " ".repeat(n)))
            .unwrap_or_else(|| {
                let open = &self.lines[block.open];
                format!("{}    ", &open[..open.len() - open.trim_start().len()])
            })
    }

    fn insert(&mut self, at: usize, line: String) {
        self.lines.insert(at, line);
        *self =
            Doc::parse(&self.text()).expect("an inserted assignment keeps the file well formed");
    }

    fn append(&mut self, lines: &[String]) {
        while self.lines.last().is_some_and(|l| l.trim().is_empty()) {
            self.lines.pop();
        }
        self.lines.extend(lines.iter().cloned());
        *self = Doc::parse(&self.text()).expect("an appended block keeps the file well formed");
    }
}

/// hyprlang booleans.
pub(super) fn bool_value(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "1" => Some(true),
        "false" | "no" | "off" | "0" => Some(false),
        _ => None,
    }
}

/// A single hyprlang colour as 0xAARRGGBB: `rgba(rrggbbaa)`, `rgb(rrggbb)`,
/// `rgba(r, g, b, a)`, `rgb(r, g, b)` or `0xAARRGGBB`.
pub(super) fn color(text: &str) -> Option<u32> {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix("0x") {
        return u32::from_str_radix(hex, 16).ok();
    }
    let (args, alpha) = if let Some(a) = t.strip_prefix("rgba(").and_then(|r| r.strip_suffix(')')) {
        (a, true)
    } else {
        (t.strip_prefix("rgb(")?.strip_suffix(')')?, false)
    };
    let args = args.trim();
    if !args.contains(',') {
        let v = u32::from_str_radix(args, 16).ok()?;
        return Some(match (alpha, args.len()) {
            (true, 8) => (v >> 8) | ((v & 0xff) << 24),
            (false, 6) => v | 0xff00_0000,
            _ => return None,
        });
    }
    let parts: Vec<f64> = args
        .split(',')
        .map(|p| p.trim().parse().ok())
        .collect::<Option<_>>()?;
    let byte = |v: f64| v.clamp(0., 255.).round() as u32;
    match (alpha, &parts[..]) {
        (true, [r, g, b, a]) => {
            Some((byte(a * 255.) << 24) | (byte(*r) << 16) | (byte(*g) << 8) | byte(*b))
        }
        (false, [r, g, b]) => Some(0xff00_0000 | (byte(*r) << 16) | (byte(*g) << 8) | byte(*b)),
        _ => None,
    }
}

/// 0xAARRGGBB as hyprlang `rgba(rrggbbaa)`.
pub(super) fn color_text(argb: u32) -> String {
    format!("rgba({:06x}{:02x})", argb & 0xff_ffff, argb >> 24)
}

/// The lock screen config path: `$XDG_CONFIG_HOME/hypr/hyprlock.conf`.
pub(super) fn default_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"))
        })?;
    Some(base.join("hypr").join("hyprlock.conf"))
}

/// hyprlock's own example, offered when there is no config yet.
pub(super) const EXAMPLE: &str = include_str!("../data/hyprlock-example.conf");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_edits_the_example_in_place() {
        let mut doc = Doc::parse(EXAMPLE).unwrap();
        assert_eq!(
            doc.text(),
            if EXAMPLE.ends_with('\n') {
                EXAMPLE.to_owned()
            } else {
                format!("{EXAMPLE}\n")
            }
        );
        assert_eq!(doc.value("general:hide_cursor").as_deref(), Some("false"));
        assert_eq!(doc.widgets("label"), 3);
        assert_eq!(
            doc.widget_value("background", 0, "path").as_deref(),
            Some("screenshot")
        );
        assert_eq!(
            doc.widget_value("input-field", 0, "inner_color").as_deref(),
            Some("rgba(0, 0, 0, 0.0)")
        );
        // Editing keeps the inline comment and every other line.
        doc.set_widget_value("input-field", 0, "inner_color", "rgba(11223344)");
        assert!(doc
            .text()
            .contains("inner_color = rgba(11223344) # no fill"));
        doc.set_widget_value("background", 0, "blur_passes", "1");
        doc.set_widget_value("background", 0, "brightness", "0.5");
        let edited = doc.text();
        assert!(
            edited.contains("    blur_passes = 1\n    brightness = 0.5\n}"),
            "{edited}"
        );
        assert_eq!(edited.lines().count(), EXAMPLE.lines().count() + 1);
        // Globals: in their block, or a new top-level path.
        doc.set_value("general:hide_cursor", "true");
        assert!(doc.text().contains("general {\n    hide_cursor = true\n}"));
        doc.set_value("auth:fingerprint:enabled", "true");
        assert_eq!(
            doc.value("auth:fingerprint:enabled").as_deref(),
            Some("true")
        );
        // Widgets come and go whole.
        let i = doc.add_widget("label", &[("text", "Hello"), ("font_size", "20")]);
        assert_eq!((i, doc.widgets("label")), (3, 4));
        assert_eq!(
            doc.widget_value("label", 3, "text").as_deref(),
            Some("Hello")
        );
        doc.remove_widget("label", 3);
        doc.remove_widget("label", 0);
        assert_eq!(doc.widgets("label"), 2);
        assert!(Doc::parse(&doc.text()).is_ok());
    }

    #[test]
    fn nested_blocks_comments_and_errors() {
        let doc = Doc::parse(
            "auth {\n    fingerprint {\n        enabled = true # on\n    }\n}\n$x = 1\n",
        )
        .unwrap();
        assert_eq!(
            doc.value("auth:fingerprint:enabled").as_deref(),
            Some("true")
        );
        assert!(Doc::parse("label {\n  text = x\n").is_err());
        assert!(Doc::parse("}\n").is_err());
    }

    #[test]
    fn colors_and_booleans() {
        assert_eq!(color("rgba(33ccffee)"), Some(0xee33ccff));
        assert_eq!(color("rgb(143, 143, 143)"), Some(0xff8f8f8f));
        assert_eq!(color("rgba(0, 0, 0, 0.0)"), Some(0x0000_0000));
        assert_eq!(color("0xFF111111"), Some(0xff111111));
        assert_eq!(color("rgba(33ccffee) rgba(00ff99ee) 45deg"), None);
        assert_eq!(color_text(0xee33ccff), "rgba(33ccffee)");
        assert_eq!(color(&color_text(0x80123456)), Some(0x80123456));
        assert_eq!(bool_value("yes"), Some(true));
        assert_eq!(bool_value("0"), Some(false));
        assert_eq!(bool_value("$var"), None);
    }
}
