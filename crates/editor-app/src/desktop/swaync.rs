//! Notifications as SwayNotificationCenter (swaync) files: `style.css` from
//! the `notifications` part's tokens, and the popup position and widths
//! merged into the user's `config.json` (other keys kept). Selectors and keys
//! checked against swaync 0.12.6 (`data/style/style.scss`, `configSchema.json`);
//! user CSS is layered over swaync's own, so only what changes is written.
use super::theme::{hex, with_alpha, Tokens};
use serde_json::{json, Map, Value};

pub(crate) struct Design {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
}

pub(crate) const DESIGNS: [Design; 3] = [
    Design {
        id: "card",
        title: "Card",
        summary: "Roomy cards in the top-right corner",
    },
    Design {
        id: "compact",
        title: "Compact",
        summary: "Narrow, tight cards in the top-right corner",
    },
    Design {
        id: "banner",
        title: "Banner",
        summary: "A wide banner at the top centre",
    },
];

/// (positionX, positionY, popup width).
fn placement(id: &str) -> (&'static str, &'static str, u32) {
    match id {
        "compact" => ("right", "top", 320),
        "banner" => ("center", "top", 600),
        _ => ("right", "top", 400),
    }
}

fn solid(c: &str) -> String {
    hex(c).map_or_else(|| c.to_owned(), |(h, _)| h)
}

/// `style.css` for design `id` in tokens `t`.
pub(crate) fn css(id: &str, t: &Tokens) -> String {
    let compact = id == "compact";
    let pad = if compact { t.padding / 2 } else { t.padding };
    let size = if compact {
        t.font_size.saturating_sub(1).max(6)
    } else {
        t.font_size
    };
    let radius = if id == "banner" {
        format!("0 0 {r}px {r}px", r = t.radius)
    } else {
        format!("{}px", t.radius)
    };
    format!(
        "/* Notifications written by hyprland-editor (design: {id}). */\n\n\
         .notification-row {{\n  outline: none;\n}}\n\n\
         .notification-row .notification-background {{\n  padding: {gap}px;\n}}\n\n\
         .notification-row .notification-background .notification {{\n  background: {bg};\n  color: {fg};\n  border: {bw}px solid {edge};\n  border-radius: {radius};\n  padding: {pad}px;\n  font-family: \"{font}\";\n  font-size: {size}px;\n}}\n\n\
         .notification-row .notification-background .notification.critical {{\n  border-color: {urgent};\n}}\n\n\
         .notification .summary {{\n  color: {fg};\n  font-weight: bold;\n}}\n\n\
         .notification .body, .notification .time {{\n  color: {muted};\n}}\n\n\
         .notification .notification-action {{\n  background: {surface};\n  color: {fg};\n  border-radius: {inner}px;\n}}\n\n\
         .notification .notification-action:hover {{\n  background: {accent};\n  color: {on_accent};\n}}\n\n\
         .close-button {{\n  background: {surface};\n  color: {fg};\n}}\n\n\
         .control-center {{\n  background: {bg};\n  color: {fg};\n  border: {bw}px solid {edge};\n  border-radius: {r}px;\n}}\n\n\
         .control-center .control-center-list .notification {{\n  background: {surface};\n}}\n",
        gap = t.gap,
        bg = with_alpha(&t.background, t.opacity),
        fg = solid(&t.text),
        muted = solid(&t.muted),
        edge = solid(&t.border),
        urgent = solid(&t.urgent),
        surface = solid(&t.surface),
        accent = solid(&t.accent),
        on_accent = solid(&t.accent_text),
        bw = t.border_width,
        r = t.radius,
        inner = t.radius * 6 / 10,
        font = t.font.replace('"', ""),
    )
}

/// The user's config (JSON, comments allowed) with this design's position and
/// widths; every other key stays. An unreadable config starts empty.
pub(crate) fn config(existing: &str, id: &str) -> String {
    let mut map: Map<String, Value> =
        serde_json::from_str(&super::waybar::strip_jsonc(existing)).unwrap_or_default();
    let (x, y, width) = placement(id);
    map.insert("positionX".into(), json!(x));
    map.insert("positionY".into(), json!(y));
    map.insert("notification-window-width".into(), json!(width));
    let mut text = serde_json::to_string_pretty(&Value::Object(map)).unwrap_or_default();
    text.push('\n');
    text
}

/// A drawing of design `id`: two notifications on a plain desktop.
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
    let (x, _, width) = placement(id);
    let compact = id == "compact";
    let nw = width as f64 * s;
    let nh = if compact { 56. } else { 80. } * s;
    let gap = t.gap as f64 * s;
    let nx = match x {
        "center" => (w - nw) / 2.,
        _ => w - nw - gap,
    };
    let size = t.font_size as f64 * s;
    let r = t.radius as f64 * s;
    let pad = (if compact { t.padding / 2 } else { t.padding }) as f64 * s;
    let texts = [
        ("Download finished", "photos.zip · 24 MB"),
        ("Calendar", "Meeting in 10 minutes"),
    ];
    for (i, (title, body)) in texts.iter().enumerate() {
        let ny = if id == "banner" { 0. } else { gap } + i as f64 * (nh + gap);
        rounded(cr, nx, ny, nw, nh, r);
        set(&t.background, t.opacity.max(0.6));
        let _ = cr.fill_preserve();
        set(if i == 1 { &t.urgent } else { &t.border }, 1.);
        cr.set_line_width((t.border_width as f64 * s).max(0.5));
        let _ = cr.stroke();
        cr.arc(
            nx + pad + nh * 0.25,
            ny + nh / 2.,
            nh * 0.22,
            0.,
            std::f64::consts::TAU,
        );
        set(&t.accent, 1.);
        let _ = cr.fill();
        cr.select_font_face(
            &t.font,
            gtk::cairo::FontSlant::Normal,
            gtk::cairo::FontWeight::Bold,
        );
        cr.set_font_size(size);
        set(&t.text, 1.);
        let tx = nx + pad + nh * 0.6;
        cr.move_to(tx, ny + nh / 2. - size * 0.2);
        let _ = cr.show_text(title);
        cr.select_font_face(
            &t.font,
            gtk::cairo::FontSlant::Normal,
            gtk::cairo::FontWeight::Normal,
        );
        set(&t.muted, 1.);
        cr.move_to(tx, ny + nh / 2. + size * 1.1);
        let _ = cr.show_text(body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn styles_use_swaync_selectors_and_the_tokens() {
        for d in &DESIGNS {
            let css = css(d.id, &Tokens::default());
            assert_eq!(css.matches('{').count(), css.matches('}').count());
            assert!(css.contains(".notification-row .notification-background .notification {"));
            assert!(css.contains("border-color: #e8606a"), "{}", d.id);
        }
        assert!(css("banner", &Tokens::default()).contains("border-radius: 0 0 10px 10px"));
    }
    #[test]
    fn config_keeps_other_keys() {
        let text = config(
            "{\n  // mine\n  \"timeout\": 4,\n  \"positionX\": \"left\",\n}\n",
            "banner",
        );
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["timeout"], 4);
        assert_eq!(v["positionX"], "center");
        assert_eq!(v["notification-window-width"], 600);
        let fresh: Value = serde_json::from_str(&config("", "card")).unwrap();
        assert_eq!(fresh["positionX"], "right");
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
