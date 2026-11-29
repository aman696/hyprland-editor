//! A simulated before → after preview of visual settings on a mock desktop.
//! It reads draft values only; live mode is the real check.
use gtk::{cairo, prelude::*};
use hyprland_editor_core::{Setting, Value};
use std::{collections::BTreeMap, f64::consts::PI};

/// Settings the preview draws, in the order the owner asked for.
pub(super) const COVERED: [&str; 15] = [
    "general:gaps_in",
    "general:gaps_out",
    "general:border_size",
    "general:col.active_border",
    "general:col.inactive_border",
    "decoration:rounding",
    "decoration:active_opacity",
    "decoration:inactive_opacity",
    "decoration:dim_inactive",
    "decoration:dim_strength",
    "decoration:blur:enabled",
    "decoration:blur:size",
    "decoration:shadow:enabled",
    "decoration:shadow:range",
    "decoration:shadow:color",
];

type Rgba = [f64; 4];

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Look {
    gaps_in: f64,
    gaps_out: [f64; 4],
    border: f64,
    active: (Rgba, Rgba, f64),
    inactive: (Rgba, Rgba, f64),
    rounding: f64,
    active_opacity: f64,
    inactive_opacity: f64,
    /// Dim amount for inactive windows (dim_inactive × dim_strength).
    dim: f64,
    blur: f64,
    shadow: f64,
    shadow_range: f64,
    shadow_color: Rgba,
}

fn argb(c: u32) -> Rgba {
    let byte = |shift: u32| f64::from((c >> shift) & 0xff) / 255.;
    [byte(16), byte(8), byte(0), byte(24)]
}
fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Int(i) => Some(*i as f64),
        Value::Float(f) => Some(*f),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    }
}
fn gradient(v: &Value) -> Option<(Rgba, Rgba, f64)> {
    match v {
        Value::Color(c) => Some((argb(*c), argb(*c), 0.)),
        Value::Gradient { colors, angle } => Some((
            argb(*colors.first()?),
            argb(*colors.last()?),
            angle.to_radians(),
        )),
        _ => None,
    }
}

impl Look {
    /// The look of `values`, with catalogue defaults for missing settings.
    pub fn of(values: &BTreeMap<String, Value>, catalogue: &[Setting], version: &str) -> Look {
        let get = |id: &str| -> Option<Value> {
            values.get(id).cloned().or_else(|| {
                catalogue
                    .iter()
                    .find(|s| s.version == version && s.id == id)
                    .and_then(Setting::known_default)
            })
        };
        let num = |id: &str, default: f64| get(id).as_ref().and_then(number).unwrap_or(default);
        let colors = |id: &str, default: u32| {
            get(id)
                .as_ref()
                .and_then(gradient)
                .unwrap_or((argb(default), argb(default), 0.))
        };
        let gaps_out = match get("general:gaps_out") {
            Some(Value::CssGap([t, r, b, l])) => [t, r, b, l].map(|v| v as f64),
            other => [other.as_ref().and_then(number).unwrap_or(20.); 4],
        };
        let gaps_in = match get("general:gaps_in") {
            Some(Value::CssGap([t, ..])) => t as f64,
            other => other.as_ref().and_then(number).unwrap_or(5.),
        };
        Look {
            gaps_in,
            gaps_out,
            border: num("general:border_size", 1.),
            active: colors("general:col.active_border", 0xffffffff),
            inactive: colors("general:col.inactive_border", 0xff444444),
            rounding: num("decoration:rounding", 0.),
            active_opacity: num("decoration:active_opacity", 1.),
            inactive_opacity: num("decoration:inactive_opacity", 1.),
            dim: num("decoration:dim_inactive", 0.) * num("decoration:dim_strength", 0.5),
            blur: num("decoration:blur:enabled", 1.) * num("decoration:blur:size", 8.),
            shadow: num("decoration:shadow:enabled", 1.),
            shadow_range: num("decoration:shadow:range", 4.),
            shadow_color: colors("decoration:shadow:color", 0xee1a1a1a).0,
        }
    }
    pub fn mix(a: &Look, b: &Look, p: f64) -> Look {
        let l = |x: f64, y: f64| x + (y - x) * p;
        let c = |x: Rgba, y: Rgba| [l(x[0], y[0]), l(x[1], y[1]), l(x[2], y[2]), l(x[3], y[3])];
        let g =
            |x: (Rgba, Rgba, f64), y: (Rgba, Rgba, f64)| (c(x.0, y.0), c(x.1, y.1), l(x.2, y.2));
        Look {
            gaps_in: l(a.gaps_in, b.gaps_in),
            gaps_out: [0, 1, 2, 3].map(|i| l(a.gaps_out[i], b.gaps_out[i])),
            border: l(a.border, b.border),
            active: g(a.active, b.active),
            inactive: g(a.inactive, b.inactive),
            rounding: l(a.rounding, b.rounding),
            active_opacity: l(a.active_opacity, b.active_opacity),
            inactive_opacity: l(a.inactive_opacity, b.inactive_opacity),
            dim: l(a.dim, b.dim),
            blur: l(a.blur, b.blur),
            shadow: l(a.shadow, b.shadow),
            shadow_range: l(a.shadow_range, b.shadow_range),
            shadow_color: c(a.shadow_color, b.shadow_color),
        }
    }
}

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
fn rounded(cr: &cairo::Context, r: Rect, radius: f64) {
    let radius = radius.min(r.w / 2.).min(r.h / 2.).max(0.);
    cr.new_sub_path();
    cr.arc(r.x + r.w - radius, r.y + radius, radius, -PI / 2., 0.);
    cr.arc(r.x + r.w - radius, r.y + r.h - radius, radius, 0., PI / 2.);
    cr.arc(r.x + radius, r.y + r.h - radius, radius, PI / 2., PI);
    cr.arc(r.x + radius, r.y + radius, radius, PI, 1.5 * PI);
    cr.close_path();
}
fn wallpaper(cr: &cairo::Context, m: Rect) {
    let g = cairo::LinearGradient::new(m.x, m.y, m.x + m.w, m.y + m.h);
    g.add_color_stop_rgb(0., 0.13, 0.20, 0.36);
    g.add_color_stop_rgb(0.5, 0.42, 0.22, 0.45);
    g.add_color_stop_rgb(1., 0.90, 0.52, 0.32);
    cr.rectangle(m.x, m.y, m.w, m.h);
    cr.set_source(&g).ok();
    let _ = cr.fill();
    for (fx, fy, fr, c) in [
        (0.2, 0.7, 0.18, (0.98, 0.83, 0.42)),
        (0.75, 0.3, 0.22, (0.35, 0.80, 0.85)),
        (0.55, 0.8, 0.12, (0.95, 0.45, 0.55)),
    ] {
        cr.arc(m.x + m.w * fx, m.y + m.h * fy, m.w * fr, 0., 2. * PI);
        cr.set_source_rgba(c.0, c.1, c.2, 0.55);
        let _ = cr.fill();
    }
}

/// One frame: a monitor with a bar and three tiled windows, the first active.
pub(super) fn draw(cr: &cairo::Context, width: f64, height: f64, look: &Look, caption: &str) {
    cr.set_source_rgb(0.05, 0.05, 0.07);
    cr.paint().ok();
    let mw = width.min(height * 16. / 9.) - 16.;
    let mh = mw * 9. / 16.;
    let m = Rect {
        x: (width - mw) / 2.,
        y: (height - mh) / 2.,
        w: mw,
        h: mh,
    };
    // Sizes are pixels of a 1280×720 monitor.
    let unit = mw / 1280.;
    cr.save().ok();
    rounded(cr, m, 12. * unit);
    cr.clip();
    wallpaper(cr, m);
    let bar_h = 34. * unit;
    cr.rectangle(m.x, m.y, m.w, bar_h);
    cr.set_source_rgba(0.06, 0.07, 0.10, 0.85);
    let _ = cr.fill();
    let [top, right, bottom, left] = look.gaps_out.map(|g| g.max(0.) * unit);
    let gin = look.gaps_in.max(0.) * unit;
    let area = Rect {
        x: m.x + left,
        y: m.y + bar_h + top,
        w: (m.w - left - right).max(40.),
        h: (m.h - bar_h - top - bottom).max(40.),
    };
    let master = Rect {
        w: (area.w - 2. * gin) * 0.55,
        ..area
    };
    let sx = area.x + master.w + 2. * gin;
    let sw = area.w - master.w - 2. * gin;
    let sh = (area.h - 2. * gin) / 2.;
    let windows = [
        (master, true, 0),
        (
            Rect {
                x: sx,
                y: area.y,
                w: sw,
                h: sh,
            },
            false,
            1,
        ),
        (
            Rect {
                x: sx,
                y: area.y + sh + 2. * gin,
                w: sw,
                h: sh,
            },
            false,
            2,
        ),
    ];
    for (rect, active, tone) in windows {
        window(cr, rect, active, tone, look, unit);
    }
    cr.restore().ok();
    // Caption: always says it is a simulation.
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size((13. * mw / 640.).clamp(9., 18.));
    let text = format!("Simulation · {caption}");
    let extents = cr.text_extents(&text).ok();
    let (tw, th) = extents.map_or((0., 0.), |e| (e.width(), e.height()));
    let pad = 6. * mw / 640.;
    rounded(
        cr,
        Rect {
            x: m.x + 10. * unit,
            y: m.y + m.h - th - 3. * pad - 10. * unit,
            w: tw + 2. * pad,
            h: th + 2. * pad,
        },
        pad,
    );
    cr.set_source_rgba(0., 0., 0., 0.6);
    let _ = cr.fill();
    cr.move_to(m.x + 10. * unit + pad, m.y + m.h - pad * 2. - 10. * unit);
    cr.set_source_rgb(1., 1., 1.);
    let _ = cr.show_text(&text);
}

fn window(cr: &cairo::Context, r: Rect, active: bool, tone: usize, look: &Look, unit: f64) {
    let radius = look.rounding.max(0.) * unit;
    // Shadow rings, fading out over the range.
    let range = look.shadow_range.max(0.) * unit;
    if look.shadow > 0.01 && range > 0.5 {
        let [sr, sg, sb, sa] = look.shadow_color;
        let steps = 8;
        for i in 0..steps {
            let spread = range * (i + 1) as f64 / steps as f64;
            rounded(
                cr,
                Rect {
                    x: r.x - spread,
                    y: r.y - spread,
                    w: r.w + 2. * spread,
                    h: r.h + 2. * spread,
                },
                radius + spread,
            );
            cr.set_source_rgba(sr, sg, sb, sa * look.shadow * 0.9 / steps as f64);
            let _ = cr.fill();
        }
    }
    let opacity = if active {
        look.active_opacity
    } else {
        look.inactive_opacity
    }
    .clamp(0., 1.);
    // Blur behind a translucent window: a frosted fill whose strength grows
    // with the blur size (cairo has no real blur).
    if opacity < 0.999 && look.blur > 0.01 {
        rounded(cr, r, radius);
        cr.set_source_rgba(
            0.55,
            0.45,
            0.55,
            (look.blur / 16.).min(0.75) * (1. - opacity),
        );
        let _ = cr.fill();
    }
    let (c0, c1, angle) = if active { look.active } else { look.inactive };
    let bw = look.border.max(0.) * unit;
    cr.push_group();
    if bw > 0.05 {
        let (cx, cy) = (r.x + r.w / 2., r.y + r.h / 2.);
        let len = r.w.max(r.h) / 2.;
        let (dx, dy) = (angle.cos() * len, angle.sin() * len);
        let g = cairo::LinearGradient::new(cx - dx, cy - dy, cx + dx, cy + dy);
        g.add_color_stop_rgba(0., c0[0], c0[1], c0[2], c0[3]);
        g.add_color_stop_rgba(1., c1[0], c1[1], c1[2], c1[3]);
        rounded(cr, r, radius);
        rounded(
            cr,
            Rect {
                x: r.x + bw,
                y: r.y + bw,
                w: (r.w - 2. * bw).max(0.),
                h: (r.h - 2. * bw).max(0.),
            },
            (radius - bw).max(0.),
        );
        cr.set_fill_rule(cairo::FillRule::EvenOdd);
        cr.set_source(&g).ok();
        let _ = cr.fill();
        cr.set_fill_rule(cairo::FillRule::Winding);
    }
    let inner = Rect {
        x: r.x + bw,
        y: r.y + bw,
        w: (r.w - 2. * bw).max(0.),
        h: (r.h - 2. * bw).max(0.),
    };
    let tones = [(0.16, 0.18, 0.26), (0.14, 0.20, 0.24), (0.20, 0.16, 0.25)];
    let (tr, tg, tb) = tones[tone % tones.len()];
    // The content is translucent, the border is not.
    cr.push_group();
    rounded(cr, inner, (radius - bw).max(0.));
    cr.set_source_rgb(tr, tg, tb);
    let _ = cr.fill();
    let pad = 14. * unit;
    for line in 0..10 {
        let y = inner.y + pad * 2. + line as f64 * 16. * unit;
        if y + 6. * unit > inner.y + inner.h - pad {
            break;
        }
        let frac = [0.7, 0.45, 0.85, 0.3, 0.6][(line + tone) % 5];
        rounded(
            cr,
            Rect {
                x: inner.x + pad,
                y,
                w: (inner.w - 2. * pad) * frac,
                h: 6. * unit,
            },
            3. * unit,
        );
        cr.set_source_rgba(1., 1., 1., if line == 0 { 0.3 } else { 0.12 });
        let _ = cr.fill();
    }
    if !active && look.dim > 0.001 {
        rounded(cr, inner, (radius - bw).max(0.));
        cr.set_source_rgba(0., 0., 0., look.dim.clamp(0., 1.));
        let _ = cr.fill();
    }
    let _ = cr.pop_group_to_source();
    let _ = cr.paint_with_alpha(opacity);
    let _ = cr.pop_group_to_source();
    let _ = cr.paint();
}

/// Position in the 4 s loop: hold before, morph, hold after, morph back.
pub(super) fn phase(t: f64) -> (f64, &'static str) {
    let t = t.rem_euclid(4.);
    let ease = |u: f64| u * u * (3. - 2. * u);
    match t {
        t if t < 1. => (0., "before"),
        t if t < 2. => (ease(t - 1.), "before → after"),
        t if t < 3. => (1., "after"),
        t => (1. - ease(t - 3.), "after → before"),
    }
}

/// An animated before → after drawing; it stays still when nothing differs.
pub(super) fn widget(before: Look, after: Look) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_height(220)
        .hexpand(true)
        .build();
    let same = before == after;
    let start = std::time::Instant::now();
    area.set_draw_func(move |_, cr, w, h| {
        let (p, caption) = if same {
            (1., "no visual change in the draft")
        } else {
            phase(start.elapsed().as_secs_f64())
        };
        draw(
            cr,
            w as f64,
            h as f64,
            &Look::mix(&before, &after, p),
            caption,
        );
    });
    if !same {
        area.add_tick_callback(|area, _| {
            area.queue_draw();
            gtk::glib::ControlFlow::Continue
        });
    }
    area
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyprland_editor_core::{catalogue, BASELINE};

    #[test]
    fn looks_read_draft_values_over_defaults_and_mix_linearly() {
        let catalogue = catalogue();
        for id in COVERED {
            assert!(
                catalogue
                    .iter()
                    .any(|s| s.version == BASELINE && s.id == id),
                "{id} is not in the catalogue"
            );
        }
        let defaults = Look::of(&BTreeMap::new(), &catalogue, BASELINE);
        assert_eq!(defaults.border, 1.);
        assert_eq!(defaults.gaps_out, [20.; 4]);
        let mut values = BTreeMap::new();
        values.insert("general:border_size".into(), Value::Int(5));
        values.insert("general:gaps_out".into(), Value::CssGap([10, 20, 30, 40]));
        values.insert("decoration:dim_inactive".into(), Value::Bool(true));
        let after = Look::of(&values, &catalogue, BASELINE);
        assert_eq!(after.border, 5.);
        assert_eq!(after.gaps_out, [10., 20., 30., 40.]);
        assert_eq!(after.dim, 0.5);
        let half = Look::mix(&defaults, &after, 0.5);
        assert_eq!(half.border, 3.);
        assert_eq!(Look::mix(&defaults, &after, 1.), after);
        assert_eq!(phase(0.5), (0., "before"));
        assert_eq!(phase(2.5), (1., "after"));
    }
}
