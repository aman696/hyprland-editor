//! The launcher as a rofi theme: `.rasi` generated from the `launcher` part's
//! tokens in one of four layouts, a drawn preview, and the `@theme` line in
//! rofi's `config.rasi` that selects it.
use super::theme::{hex, Tokens};

pub(crate) struct Design {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
}

pub(crate) const DESIGNS: [Design; 4] = [
    Design {
        id: "centred",
        title: "Centred Box",
        summary: "A search box and list in the middle of the screen",
    },
    Design {
        id: "side",
        title: "Side Panel",
        summary: "A full-height panel along the left edge",
    },
    Design {
        id: "grid",
        title: "Grid",
        summary: "Large app icons in a grid",
    },
    Design {
        id: "line",
        title: "Minimal Line",
        summary: "One line across the top: search and results side by side",
    },
];

/// A token colour as `#rrggbbaa`.
fn colour(c: &str, alpha: f64) -> String {
    let (h, a) = hex(c).unwrap_or_else(|| ("#808080".into(), 1.));
    format!(
        "{h}{:02x}",
        ((a * alpha).clamp(0., 1.) * 255.).round() as u8
    )
}

/// The rofi theme for design `id` in tokens `t`.
pub(crate) fn rasi(id: &str, t: &Tokens) -> String {
    let r = t.radius;
    let inner = (r * 6 / 10).max(if r > 0 { 2 } else { 0 });
    let pad = t.padding;
    let font = format!("{} {}", t.font.replace('"', ""), t.font_size);
    let mut out = format!(
        "/* Launcher theme written by hyprland-editor (design: {id}). */\n\n\
         * {{\n    bg: {bg};\n    surface: {surface};\n    fg: {fg};\n    muted: {muted};\n    accent: {accent};\n    on-accent: {on_accent};\n    edge: {edge};\n\
         \x20   background-color: transparent;\n    text-color: @fg;\n    font: \"{font}\";\n}}\n\n",
        bg = colour(&t.background, t.opacity),
        surface = colour(&t.surface, 1.),
        fg = colour(&t.text, 1.),
        muted = colour(&t.muted, 1.),
        accent = colour(&t.accent, 1.),
        on_accent = colour(&t.accent_text, 1.),
        edge = colour(&t.border, 1.),
    );
    let bw = t.border_width;
    let window = match id {
        "side" => format!(
            "window {{\n    location: west;\n    anchor: west;\n    width: 420px;\n    height: 100%;\n    border: 0px {bw}px 0px 0px;\n    border-color: @edge;\n    border-radius: 0px {r}px {r}px 0px;\n    background-color: @bg;\n    padding: {p}px;\n}}\n",
            p = pad * 2
        ),
        "line" => format!(
            "window {{\n    location: north;\n    anchor: north;\n    width: 100%;\n    border: 0px 0px {bw}px 0px;\n    border-color: @edge;\n    background-color: @bg;\n    padding: {pad}px;\n}}\n"
        ),
        "grid" => format!(
            "window {{\n    location: center;\n    anchor: center;\n    width: 760px;\n    border: {bw}px;\n    border-color: @edge;\n    border-radius: {r}px;\n    background-color: @bg;\n    padding: {p}px;\n}}\n",
            p = pad * 2
        ),
        _ => format!(
            "window {{\n    location: center;\n    anchor: center;\n    width: 600px;\n    border: {bw}px;\n    border-color: @edge;\n    border-radius: {r}px;\n    background-color: @bg;\n    padding: {pad}px;\n}}\n"
        ),
    };
    out.push_str(&window);
    let horizontal = id == "line";
    out.push_str(&format!(
        "\nmainbox {{\n    spacing: {pad}px;\n    orientation: {};\n    children: [ inputbar, listview ];\n}}\n\n\
         inputbar {{\n    children: [ prompt, entry ];\n    spacing: {pad}px;\n    padding: {p2}px {pad}px;\n    border-radius: {inner}px;\n    background-color: @surface;\n{width}}}\n\n\
         prompt {{\n    text-color: @accent;\n}}\n\n\
         entry {{\n    placeholder: \"Search\";\n    placeholder-color: @muted;\n}}\n\n",
        if horizontal { "horizontal" } else { "vertical" },
        p2 = (pad * 6 / 10).max(2),
        width = if horizontal { "    width: 25%;\n" } else { "" },
    ));
    let (columns, lines, layout) = match id {
        "grid" => (5, 3, "vertical"),
        "line" => (1, 8, "horizontal"),
        "side" => (1, 14, "vertical"),
        _ => (1, 8, "vertical"),
    };
    out.push_str(&format!(
        "listview {{\n    columns: {columns};\n    lines: {lines};\n    layout: {layout};\n    spacing: {s}px;\n    fixed-height: false;\n    scrollbar: false;\n}}\n\n",
        s = (pad * 4 / 10).max(2)
    ));
    let grid = id == "grid";
    out.push_str(&format!(
        "element {{\n    orientation: {};\n    padding: {p}px;\n    spacing: {s}px;\n    border-radius: {inner}px;\n}}\n\n\
         element selected.normal {{\n    background-color: @accent;\n    text-color: @on-accent;\n}}\n\n\
         element-icon {{\n    size: {icon}px;\n    background-color: transparent;\n}}\n\n\
         element-text {{\n    text-color: inherit;\n    background-color: transparent;\n    vertical-align: 0.5;\n    horizontal-align: {align};\n}}\n",
        if grid { "vertical" } else { "horizontal" },
        p = if grid { pad } else { (pad * 7 / 10).max(2) },
        s = (pad * 8 / 10).max(2),
        icon = if grid { 48 } else { 24 },
        align = if grid { "0.5" } else { "0.0" },
    ));
    out
}

/// A new `config.rasi`: the app list is called "Apps", not rofi's mode name.
pub(crate) const NEW_CONFIG: &str = "configuration {\n  display-drun: \"Apps\";\n}\n";

/// `config.rasi` with its `@theme` line pointing at `theme` (added when missing).
pub(crate) fn select_theme(config: &str, theme: &str) -> String {
    let line = format!("@theme \"{theme}\"");
    let mut found = false;
    let mut out: Vec<String> = config
        .lines()
        .map(|l| {
            if !found && l.trim_start().starts_with("@theme") {
                found = true;
                line.clone()
            } else {
                l.to_owned()
            }
        })
        .collect();
    if !found {
        if out.last().is_some_and(|l| !l.trim().is_empty()) {
            out.push(String::new());
        }
        out.push(line);
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// A drawing of the open launcher in design `id` over a plain desktop.
pub(crate) fn draw(cr: &gtk::cairo::Context, w: f64, h: f64, id: &str, t: &Tokens) {
    use super::theme_page::rounded;
    let set = |c: &str, a: f64| {
        let c = gtk::gdk::RGBA::parse(c).unwrap_or(gtk::gdk::RGBA::BLACK);
        cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, a);
    };
    let wall = gtk::cairo::LinearGradient::new(0., 0., w, h);
    wall.add_color_stop_rgb(0., 0.20, 0.24, 0.38);
    wall.add_color_stop_rgb(1., 0.42, 0.28, 0.40);
    let _ = cr.set_source(&wall);
    cr.rectangle(0., 0., w, h);
    let _ = cr.fill();
    let s = (w / 1280.).clamp(0.1, 1.5);
    let (bx, by, bw, bh, r) = match id {
        "side" => (0., 0., 420. * s, h, t.radius as f64 * s),
        "line" => (
            0.,
            0.,
            w,
            (t.font_size as f64 * 2.4 + 2. * t.padding as f64) * s,
            0.,
        ),
        "grid" => {
            let (bw, bh) = (760. * s, 420. * s);
            ((w - bw) / 2., (h - bh) / 2., bw, bh, t.radius as f64 * s)
        }
        _ => {
            let (bw, bh) = (600. * s, 380. * s);
            ((w - bw) / 2., (h - bh) / 2., bw, bh, t.radius as f64 * s)
        }
    };
    rounded(cr, bx, by, bw, bh, r);
    set(&t.background, t.opacity);
    let _ = cr.fill_preserve();
    set(&t.border, 1.);
    cr.set_line_width((t.border_width as f64 * s).max(0.5));
    let _ = cr.stroke();
    let pad = t.padding as f64 * s;
    let size = t.font_size as f64 * s;
    let field_h = size * 2.2;
    let inner = t.radius as f64 * s * 0.6;
    let field_w = if id == "line" {
        bw * 0.25
    } else {
        bw - 2. * pad
    };
    rounded(
        cr,
        bx + pad,
        by + pad,
        field_w,
        field_h.min(bh - 2. * pad),
        inner,
    );
    set(&t.surface, 1.);
    let _ = cr.fill();
    cr.select_font_face(
        &t.font,
        gtk::cairo::FontSlant::Normal,
        gtk::cairo::FontWeight::Normal,
    );
    cr.set_font_size(size);
    set(&t.muted, 1.);
    cr.move_to(bx + 2. * pad, by + pad + field_h / 2. + size * 0.35);
    let _ = cr.show_text("Search");
    let names = [
        "Firefox", "Files", "Terminal", "Settings", "Music", "Editor", "Photos", "Mail",
    ];
    match id {
        "grid" => {
            let top = by + 2. * pad + field_h;
            let cell = (bw - 2. * pad) / 5.;
            for (i, name) in names.iter().enumerate() {
                let (cx, cy) = (
                    bx + pad + (i % 5) as f64 * cell,
                    top + (i / 5) as f64 * cell,
                );
                if cy + cell > by + bh {
                    break;
                }
                if i == 0 {
                    rounded(cr, cx + 2., cy + 2., cell - 4., cell - 4., inner);
                    set(&t.accent, 1.);
                    let _ = cr.fill();
                }
                rounded(
                    cr,
                    cx + cell * 0.3,
                    cy + cell * 0.15,
                    cell * 0.4,
                    cell * 0.4,
                    cell * 0.1,
                );
                set(if i == 0 { &t.accent_text } else { &t.muted }, 1.);
                let _ = cr.fill();
                let tw = cr.text_extents(name).map(|e| e.x_advance()).unwrap_or(0.);
                cr.move_to(cx + (cell - tw) / 2., cy + cell * 0.8);
                set(if i == 0 { &t.accent_text } else { &t.text }, 1.);
                let _ = cr.show_text(name);
            }
        }
        _ => {
            let horizontal = id == "line";
            let row = size * 2.;
            let mut x = if horizontal {
                bx + 2. * pad + field_w
            } else {
                bx + pad
            };
            let mut y = if horizontal {
                by + pad
            } else {
                by + 2. * pad + field_h
            };
            for (i, name) in names.iter().enumerate() {
                let tw = cr.text_extents(name).map(|e| e.x_advance()).unwrap_or(0.);
                let (iw, ih) = if horizontal {
                    (tw + 2. * pad, field_h)
                } else {
                    (bw - 2. * pad, row)
                };
                if (horizontal && x + iw > bx + bw) || (!horizontal && y + ih > by + bh - pad / 2.)
                {
                    break;
                }
                if i == 0 {
                    rounded(cr, x, y, iw, ih, inner);
                    set(&t.accent, 1.);
                    let _ = cr.fill();
                }
                set(if i == 0 { &t.accent_text } else { &t.text }, 1.);
                cr.move_to(x + pad, y + ih / 2. + size * 0.35);
                let _ = cr.show_text(name);
                if horizontal {
                    x += iw + pad / 2.;
                } else {
                    y += ih + 2.;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_new_config_names_the_app_list_plainly() {
        let text = select_theme(NEW_CONFIG, "t.rasi");
        assert!(text.starts_with("configuration {\n  display-drun: \"Apps\";\n}\n"));
        assert!(text.ends_with("@theme \"t.rasi\"\n"));
    }
    #[test]
    fn every_design_is_a_balanced_theme_using_the_tokens() {
        for d in &DESIGNS {
            let text = rasi(d.id, &Tokens::default());
            assert_eq!(
                text.matches('{').count(),
                text.matches('}').count(),
                "{}",
                d.id
            );
            assert!(text.contains("accent: #6f9cf0ff;"), "{}", d.id);
            assert!(text.contains("element selected.normal"));
        }
        assert!(rasi("grid", &Tokens::default()).contains("columns: 5;"));
    }
    #[test]
    fn the_theme_line_is_replaced_or_added() {
        assert_eq!(
            select_theme(
                "configuration {\n  modi: \"drun\";\n}\n@theme \"old\"\n",
                "new"
            ),
            "configuration {\n  modi: \"drun\";\n}\n@theme \"new\"\n"
        );
        assert_eq!(
            select_theme("configuration {}\n", "x"),
            "configuration {}\n\n@theme \"x\"\n"
        );
        assert_eq!(select_theme("", "x"), "@theme \"x\"\n");
    }
    #[test]
    fn previews_draw() {
        let surface =
            gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 320, 180).unwrap();
        let cr = gtk::cairo::Context::new(&surface).unwrap();
        for d in &DESIGNS {
            draw(&cr, 320., 180., d.id, &Tokens::default());
        }
    }
}

/// Writes each design's theme for checking with rofi:
/// `HYE_RASI_OUT=<dir> cargo test -p hyprland-editor --bin hyprland-editor dump_rasi -- --ignored`.
/// Does nothing without `HYE_RASI_OUT` (the GUI CI run includes ignored tests).
#[cfg(test)]
#[test]
#[ignore]
fn dump_rasi_samples() {
    let Some(dir) = std::env::var_os("HYE_RASI_OUT").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    for d in &DESIGNS {
        std::fs::write(
            dir.join(format!("{}.rasi", d.id)),
            rasi(d.id, &Tokens::default()),
        )
        .unwrap();
    }
}
