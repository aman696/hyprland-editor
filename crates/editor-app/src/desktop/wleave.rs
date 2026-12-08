//! The power menu as wleave files (GTK4 fork of wlogout): `layout.json` with
//! the buttons and their arrangement, `style.css` from the `power` part's
//! tokens. Keys and selectors checked against wleave 0.7.0 (`src/config.rs`,
//! `src/button.rs`, its own `style.css`).
use super::theme::{hex, with_alpha, Tokens};
use serde_json::{json, Value};

pub(crate) struct Design {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
}

pub(crate) const DESIGNS: [Design; 3] = [
    Design {
        id: "grid",
        title: "Grid",
        summary: "Three by two in the middle of the screen",
    },
    Design {
        id: "row",
        title: "Row",
        summary: "One row across the middle",
    },
    Design {
        id: "full",
        title: "Full Screen",
        summary: "Large buttons filling the screen",
    },
];

/// (label, text, keybind): wleave's own button ids, which its icons use too.
pub(crate) const BUTTONS: [(&str, &str, &str); 6] = [
    ("lock", "Lock", "l"),
    ("logout", "Log Out", "e"),
    ("suspend", "Suspend", "u"),
    ("hibernate", "Hibernate", "h"),
    ("reboot", "Restart", "r"),
    ("shutdown", "Shut Down", "s"),
];

/// The command a button runs; logging out ends Hyprland (`hyprctl eval` for Lua configs).
fn action(label: &str, lua: bool) -> String {
    match label {
        // As Super+L does: works whether or not hypridle is running.
        "lock" => "pidof hyprlock || hyprlock".into(),
        "logout" if lua => "hyprctl eval 'hl.dispatch(hl.dsp.exit())'".into(),
        "logout" => "hyprctl dispatch exit".into(),
        "suspend" => "systemctl suspend".into(),
        "hibernate" => "systemctl hibernate".into(),
        "reboot" => "systemctl reboot".into(),
        _ => "systemctl poweroff".into(),
    }
}

/// `layout.json` for design `id` with the chosen buttons; `icons` is wleave's
/// installed icon folder when found.
pub(crate) fn layout(
    id: &str,
    buttons: &[&str],
    lua: bool,
    icons: Option<&std::path::Path>,
) -> String {
    let (per_row, margin) = match id {
        "row" => ("1/1", "10%"),
        "full" => ("3", "4%"),
        _ => ("3", "22%"),
    };
    let list: Vec<Value> = BUTTONS
        .iter()
        .filter(|b| buttons.contains(&b.0))
        .map(|(label, text, key)| {
            let mut b = json!({
                "label": label,
                "action": action(label, lua),
                "text": text,
                "keybind": key,
            });
            if let Some(icon) = icons
                .map(|d| d.join(format!("{label}.svg")))
                .filter(|p| p.exists())
            {
                b["icon"] = json!(icon.display().to_string());
            }
            b
        })
        .collect();
    let mut value = json!({
        "buttons-per-row": per_row,
        "margin": margin,
        "column-spacing": "12px",
        "row-spacing": "12px",
        "close-on-lost-focus": true,
        // wleave 0.7 otherwise shows "Wleave 0.7.0. Missing or broken icons?".
        "no-version-info": true,
        "buttons": list,
    });
    if id == "row" {
        value["margin-top"] = json!("38%");
        value["margin-bottom"] = json!("38%");
    }
    let mut text = serde_json::to_string_pretty(&value).unwrap_or_default();
    text.push('\n');
    text
}

fn solid(c: &str) -> String {
    hex(c).map_or_else(|| c.to_owned(), |(h, _)| h)
}

/// `style.css` for design `id` in tokens `t`.
pub(crate) fn css(id: &str, t: &Tokens) -> String {
    let size = if id == "full" {
        t.font_size * 2
    } else {
        t.font_size + 5
    };
    format!(
        "/* Power menu written by hyprland-editor (design: {id}). */\n\n\
         window {{\n  background-color: {backdrop};\n}}\n\n\
         button {{\n  color: {fg};\n  background-color: {surface};\n  border: {bw}px solid {edge};\n  border-radius: {r}px;\n  padding: {pad}px;\n  font-family: \"{font}\";\n}}\n\n\
         button label.action-name {{\n  font-size: {size}px;\n  font-weight: {weight};\n}}\n\n\
         button label.keybind {{\n  color: {muted};\n  font-family: monospace;\n}}\n\n\
         button:focus,\nbutton:hover {{\n  background-color: {accent};\n  color: {on_accent};\n}}\n\n\
         button#shutdown:hover, button#shutdown:focus {{\n  background-color: {urgent};\n}}\n",
        backdrop = with_alpha(&t.background, t.opacity.min(0.85)),
        fg = solid(&t.text),
        muted = solid(&t.muted),
        surface = solid(&t.surface),
        edge = solid(&t.border),
        accent = solid(&t.accent),
        on_accent = solid(&t.accent_text),
        urgent = solid(&t.urgent),
        bw = t.border_width,
        r = t.radius,
        pad = t.padding,
        font = t.font.replace('"', ""),
        weight = t.font_weight,
    )
}

/// A drawing of design `id` with `count` buttons.
pub(crate) fn draw(cr: &gtk::cairo::Context, w: f64, h: f64, id: &str, count: usize, t: &Tokens) {
    use super::theme_page::rounded;
    let set = |c: &str, a: f64| {
        let c = gtk::gdk::RGBA::parse(c).unwrap_or(gtk::gdk::RGBA::BLACK);
        cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, a);
    };
    set(&t.background, 1.);
    cr.rectangle(0., 0., w, h);
    let _ = cr.fill();
    let count = count.max(1);
    let (cols, mx, my) = match id {
        "row" => (count, 0.10, 0.38),
        "full" => (3, 0.04, 0.04),
        _ => (3, 0.22, 0.22),
    };
    let rows = count.div_ceil(cols);
    let gap = 12. * (w / 1280.);
    let (ax, ay, aw, ah) = (w * mx, h * my, w * (1. - 2. * mx), h * (1. - 2. * my));
    let bw = (aw - gap * (cols as f64 - 1.)) / cols as f64;
    let bh = (ah - gap * (rows as f64 - 1.)) / rows as f64;
    let r = t.radius as f64 * (w / 1280.);
    for i in 0..count {
        let (c, row) = (i % cols, i / cols);
        let (x, y) = (ax + c as f64 * (bw + gap), ay + row as f64 * (bh + gap));
        rounded(cr, x, y, bw, bh, r);
        set(if i == 0 { &t.accent } else { &t.surface }, 1.);
        let _ = cr.fill_preserve();
        set(&t.border, 1.);
        cr.set_line_width((t.border_width as f64 * w / 1280.).max(0.5));
        let _ = cr.stroke();
        let s = bw.min(bh) * 0.25;
        cr.arc(x + bw / 2., y + bh / 2., s / 2., 0., std::f64::consts::TAU);
        set(if i == 0 { &t.accent_text } else { &t.text }, 1.);
        let _ = cr.fill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layouts_parse_and_keep_the_chosen_buttons() {
        for d in &DESIGNS {
            let text = layout(d.id, &["lock", "shutdown"], false, None);
            let v: Value = serde_json::from_str(&text).unwrap();
            let labels: Vec<&str> = v["buttons"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| b["label"].as_str().unwrap())
                .collect();
            assert_eq!(labels, ["lock", "shutdown"]);
            assert_eq!(v["no-version-info"], true, "no version footer");
            assert!(
                v["buttons"][0].get("icon").is_none(),
                "no icon folder, no icon"
            );
        }
        let lua: Value = serde_json::from_str(&layout("grid", &["logout"], true, None)).unwrap();
        assert_eq!(
            lua["buttons"][0]["action"],
            "hyprctl eval 'hl.dispatch(hl.dsp.exit())'"
        );
    }
    #[test]
    fn styles_use_the_tokens() {
        let css = css("grid", &Tokens::default());
        assert_eq!(css.matches('{').count(), css.matches('}').count());
        assert!(css.contains("background-color: #6f9cf0"));
        assert!(css.contains("button label.action-name"));
    }
    #[test]
    fn previews_draw() {
        let surface =
            gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 320, 180).unwrap();
        let cr = gtk::cairo::Context::new(&surface).unwrap();
        for d in &DESIGNS {
            for n in [0, 1, 6] {
                draw(&cr, 320., 180., d.id, n, &Tokens::default());
            }
        }
    }
}
