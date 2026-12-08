//! Lock screen designs: a whole hyprlock.conf made from the theme tokens in
//! one of a few layouts, and "match theme" for an existing config (colours and
//! font only, layout untouched). Option names checked against hyprlock 0.9.7.
use super::theme::{hex, Tokens};
use crate::hyprlock::{color_text, Doc};

pub(crate) struct Design {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
}

pub(crate) const DESIGNS: [Design; 3] = [
    Design {
        id: "clock",
        title: "Clock Centre",
        summary: "A large clock and the date above the password field",
    },
    Design {
        id: "split",
        title: "Split",
        summary: "Clock and date on the left, password field on the right",
    },
    Design {
        id: "minimal",
        title: "Minimal",
        summary: "Only the password field, with a small clock at the top",
    },
];

/// A token colour as hyprlang `rgba(rrggbbaa)`.
fn colour(c: &str, alpha: f64) -> String {
    let (h, a) = hex(c).unwrap_or_else(|| ("#808080".into(), 1.));
    let rgb = u32::from_str_radix(&h[1..], 16).unwrap_or(0x808080);
    let a = ((a * alpha).clamp(0., 1.) * 255.).round() as u32;
    color_text((a << 24) | rgb)
}

/// hyprlock's `rounding`: -1 (fully round) for large radii.
fn rounding(t: &Tokens) -> i64 {
    if t.radius >= 28 {
        -1
    } else {
        t.radius as i64
    }
}

/// (clock size, clock position, date position, input position, h-align of text, h-align of input, clock valign)
struct Layout {
    clock_size: u32,
    clock: (i64, i64),
    date: Option<(i64, i64)>,
    input: (i64, i64),
    text_align: &'static str,
    input_align: &'static str,
    clock_valign: &'static str,
}

fn layout(id: &str) -> Layout {
    match id {
        "split" => Layout {
            clock_size: 110,
            clock: (120, 60),
            date: Some((124, -30)),
            input: (-120, 0),
            text_align: "left",
            input_align: "right",
            clock_valign: "center",
        },
        "minimal" => Layout {
            clock_size: 28,
            clock: (0, -40),
            date: None,
            input: (0, 0),
            text_align: "center",
            input_align: "center",
            clock_valign: "top",
        },
        _ => Layout {
            clock_size: 96,
            clock: (0, 180),
            date: Some((0, 90)),
            input: (0, -80),
            text_align: "center",
            input_align: "center",
            clock_valign: "center",
        },
    }
}

/// A complete hyprlock.conf for design `id` in tokens `t`.
pub(crate) fn conf(id: &str, t: &Tokens) -> String {
    let l = layout(id);
    let font = t.font.replace(['\n', '#'], "");
    let mut out = format!(
        "# Lock screen written by hyprland-editor (design: {id}).\n\
         # Edit freely; using a design again in the editor replaces this file's content.\n\n\
         general {{\n    hide_cursor = true\n}}\n\n\
         background {{\n    monitor =\n"
    );
    if t.blur {
        // A blurred picture of the screen; without blur that would show it plainly.
        out.push_str("    path = screenshot\n    blur_passes = 3\n    blur_size = 8\n");
    }
    out.push_str(&format!(
        "    color = {}\n}}\n\n",
        colour(&t.background, 1.)
    ));
    out.push_str(&format!(
        "input-field {{\n    monitor =\n    size = 320, 56\n    outline_thickness = {bw}\n    rounding = {r}\n\
         \x20   outer_color = {outer}\n    inner_color = {inner}\n    font_color = {fg}\n\
         \x20   check_color = {accent}\n    fail_color = {urgent}\n    font_family = {font}\n\
         \x20   placeholder_text = Password\n    fade_on_empty = false\n\
         \x20   position = {x}, {y}\n    halign = {align}\n    valign = center\n}}\n\n",
        bw = t.border_width,
        r = rounding(t),
        outer = colour(&t.border, 1.),
        inner = colour(&t.surface, 1.),
        fg = colour(&t.text, 1.),
        accent = colour(&t.accent, 1.),
        urgent = colour(&t.urgent, 1.),
        x = l.input.0,
        y = l.input.1,
        align = l.input_align,
    ));
    out.push_str(&format!(
        "label {{\n    monitor =\n    text = $TIME\n    font_size = {size}\n    font_family = {font}\n\
         \x20   color = {fg}\n    position = {x}, {y}\n    halign = {align}\n    valign = {valign}\n}}\n",
        size = l.clock_size,
        fg = colour(&t.text, 1.),
        x = l.clock.0,
        y = l.clock.1,
        align = l.text_align,
        valign = l.clock_valign,
    ));
    if let Some((x, y)) = l.date {
        // The date changes once a day; asking every minute is plenty.
        out.push_str(&format!(
            "\nlabel {{\n    monitor =\n    text = cmd[update:60000] date +\"%A, %d %B\"\n    font_size = 22\n\
             \x20   font_family = {font}\n    color = {muted}\n    position = {x}, {y}\n    halign = {align}\n    valign = center\n}}\n",
            muted = colour(&t.muted, 1.),
            align = l.text_align,
        ));
    }
    out
}

/// Recolour an existing config with `t`: background colour, every password
/// field and label. Positions, sizes and texts stay as they are.
pub(crate) fn match_theme(doc: &mut Doc, t: &Tokens) {
    if doc.widgets("background") > 0 {
        for i in 0..doc.widgets("background") {
            doc.set_widget_value("background", i, "color", &colour(&t.background, 1.));
        }
    }
    for i in 0..doc.widgets("input-field") {
        for (key, value) in [
            ("outer_color", colour(&t.border, 1.)),
            ("inner_color", colour(&t.surface, 1.)),
            ("font_color", colour(&t.text, 1.)),
            ("check_color", colour(&t.accent, 1.)),
            ("fail_color", colour(&t.urgent, 1.)),
            ("font_family", t.font.clone()),
            ("rounding", rounding(t).to_string()),
            ("outline_thickness", t.border_width.to_string()),
        ] {
            doc.set_widget_value("input-field", i, key, &value);
        }
    }
    for i in 0..doc.widgets("label") {
        doc.set_widget_value("label", i, "color", &colour(&t.text, 1.));
        doc.set_widget_value("label", i, "font_family", &t.font);
    }
}

/// A small drawing of design `id` in tokens `t` (design cards).
pub(crate) fn draw(cr: &gtk::cairo::Context, w: f64, h: f64, id: &str, t: &Tokens) {
    let set = |c: &str| {
        let c = gtk::gdk::RGBA::parse(c).unwrap_or(gtk::gdk::RGBA::BLACK);
        cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, 1.);
    };
    set(&t.background);
    cr.rectangle(0., 0., w, h);
    let _ = cr.fill();
    let l = layout(id);
    // Positions and sizes are hyprlock's screen pixels: draw a 1280 × 720
    // screen scaled into the box, centred, so the card matches the real thing.
    let s = (w / 1280.).min(h / 720.);
    let _ = cr.save();
    cr.translate((w - 1280. * s) / 2., (h - 720. * s) / 2.);
    let (w, h) = (1280. * s, 720. * s);
    let place = |align: &str, valign: &str, (x, y): (i64, i64), bw: f64, bh: f64| {
        let px = match align {
            "left" => x as f64 * s,
            "right" => w - bw + x as f64 * s,
            _ => (w - bw) / 2. + x as f64 * s,
        };
        let py = match valign {
            "top" => -y as f64 * s,
            _ => (h - bh) / 2. - y as f64 * s,
        };
        (px, py)
    };
    // "12:34" at a font size of n points is about 1.3n tall and 2.4n wide.
    let clock = l.clock_size as f64 * s;
    let (cw, ch) = (clock * 2.4, clock * 1.3);
    let (x, y) = place(l.text_align, l.clock_valign, l.clock, cw, ch);
    set(&t.text);
    super::theme_page::rounded(cr, x, y + ch * 0.15, cw, ch * 0.7, ch * 0.2);
    let _ = cr.fill();
    if let Some(date) = l.date {
        let (dw, dh) = (22. * s * 9., 22. * s * 1.3);
        let (x, y) = place(l.text_align, "center", date, dw, dh);
        set(&t.muted);
        super::theme_page::rounded(cr, x, y, dw, dh, dh / 2.);
        let _ = cr.fill();
    }
    let (iw, ih) = (320. * s, 56. * s);
    let (x, y) = place(l.input_align, "center", l.input, iw, ih);
    let r = if rounding(t) < 0 {
        ih / 2.
    } else {
        t.radius as f64 * s
    };
    super::theme_page::rounded(cr, x, y, iw, ih, r);
    set(&t.surface);
    let _ = cr.fill_preserve();
    set(&t.border);
    cr.set_line_width((t.border_width as f64 * s).max(1.));
    let _ = cr.stroke();
    let _ = cr.restore();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_design_writes_a_config_the_editor_reads() {
        for d in &DESIGNS {
            for blur in [false, true] {
                let t = Tokens {
                    blur,
                    ..Tokens::default()
                };
                let text = conf(d.id, &t);
                let doc = Doc::parse(&text).unwrap();
                assert_eq!(doc.widgets("input-field"), 1, "{}", d.id);
                assert!(doc.widgets("label") >= 1);
                assert_eq!(
                    doc.widget_value("background", 0, "path").is_some(),
                    blur,
                    "a screenshot only when blurred"
                );
                assert_eq!(
                    doc.widget_value("input-field", 0, "check_color").as_deref(),
                    Some("rgba(6f9cf0ff)")
                );
            }
        }
    }
    #[test]
    fn matching_the_theme_recolours_without_moving_anything() {
        let mut doc = Doc::parse(crate::hyprlock::EXAMPLE).unwrap();
        let before = doc.widget_value("input-field", 0, "position");
        let t = Tokens {
            accent: "#ff0000".into(),
            font: "Inter".into(),
            ..Tokens::default()
        };
        match_theme(&mut doc, &t);
        assert_eq!(doc.widget_value("input-field", 0, "position"), before);
        assert_eq!(
            doc.widget_value("input-field", 0, "check_color").as_deref(),
            Some("rgba(ff0000ff)")
        );
        for i in 0..doc.widgets("label") {
            assert_eq!(
                doc.widget_value("label", i, "font_family").as_deref(),
                Some("Inter")
            );
        }
        Doc::parse(&doc.text()).unwrap();
    }
    #[test]
    fn thumbnails_draw() {
        let surface =
            gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 160, 90).unwrap();
        let cr = gtk::cairo::Context::new(&surface).unwrap();
        for d in &DESIGNS {
            draw(&cr, 160., 90., d.id, &Tokens::default());
        }
    }
}
