//! A simulated before → after preview of visual settings on a mock desktop.
//! It reads draft values only; live mode is the real check.
use gtk::{cairo, prelude::*};
use hyprland_editor_core::{Setting, Value};
use std::{collections::BTreeMap, f64::consts::PI};

/// Settings the preview draws, in the order the owner asked for.
pub(super) const COVERED: [&str; 19] = [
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
    "general:layout",
    "master:mfact",
    "dwindle:default_split_ratio",
    "master:orientation",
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
    /// 0 = dwindle, 1 = master.
    master: f64,
    mfact: f64,
    /// Weights of the master orientations left, right, top, bottom, center
    /// (one-hot for a value; mixed while morphing).
    orientation: [f64; 5],
    split: f64,
    pub target: Target,
}

/// The fourth window, shaped by a window rule: floating amount, floating size
/// as a share of the work area, opacity, and its own decoration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Target {
    pub float: f64,
    pub size: [f64; 2],
    pub opacity: f64,
    /// `border_size`, `rounding` and `border_color` (first colour) overrides.
    pub border: Option<f64>,
    pub rounding: Option<f64>,
    pub color: Option<Rgba>,
    pub no_shadow: bool,
    pub no_blur: bool,
    pub no_dim: bool,
    /// 1 while `dim_around` dims everything behind the window.
    pub dim_around: f64,
}
impl Default for Target {
    fn default() -> Self {
        Target {
            float: 0.,
            size: [0.5, 0.55],
            opacity: 1.,
            border: None,
            rounding: None,
            color: None,
            no_shadow: false,
            no_blur: false,
            no_dim: false,
            dim_around: 0.,
        }
    }
}
impl Target {
    /// The effects of one window rule that the preview can draw.
    pub fn of(rule: Option<&hyprland_editor_core::rule::Rule>) -> Target {
        use hyprland_editor_core::rule::EffectValue;
        let mut target = Target::default();
        let Some(rule) = rule.filter(|r| r.enabled != Some(false)) else {
            return target;
        };
        let numbers = |text: &str| -> Vec<f64> {
            text.split(|c: char| !(c.is_ascii_digit() || c == '.'))
                .filter_map(|n| n.parse().ok())
                .collect()
        };
        for effect in &rule.effects {
            let text = match &effect.value {
                EffectValue::Literal(Value::Bool(b)) => {
                    match effect.key.as_str() {
                        "float" => target.float = f64::from(u8::from(*b)),
                        "no_shadow" => target.no_shadow = *b,
                        "no_blur" => target.no_blur = *b,
                        "no_dim" => target.no_dim = *b,
                        "dim_around" => target.dim_around = f64::from(u8::from(*b)),
                        // An undecorated window has no border, rounding or shadow.
                        "decorate" if !*b => {
                            target.border = Some(0.);
                            target.rounding = Some(0.);
                            target.no_shadow = true;
                        }
                        _ => {}
                    }
                    continue;
                }
                EffectValue::Literal(Value::Gradient { colors, .. })
                    if effect.key == "border_color" =>
                {
                    target.color = colors.first().map(|c| argb(*c));
                    continue;
                }
                EffectValue::Literal(Value::Color(c)) if effect.key == "border_color" => {
                    target.color = Some(argb(*c));
                    continue;
                }
                value => value.lua(),
            };
            match effect.key.as_str() {
                "opacity" => {
                    if let Some(o) = numbers(&text).first() {
                        target.opacity = o.clamp(0., 1.);
                    }
                }
                "border_size" => {
                    if let Some(b) = numbers(&text).first() {
                        target.border = Some(*b);
                    }
                }
                "rounding" => {
                    if let Some(r) = numbers(&text).first() {
                        target.rounding = Some(*r);
                    }
                }
                // Pixels of a 1280×720 monitor's work area, or percentages.
                "size" => {
                    if let [w, h, ..] = numbers(&text)[..] {
                        let pct = text.contains('%');
                        target.size = if pct {
                            [w / 100., h / 100.]
                        } else {
                            [w / 1240., h / 640.]
                        }
                        .map(|v| v.clamp(0.1, 1.));
                    }
                }
                _ => {}
            }
        }
        target
    }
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
            master: match get("general:layout") {
                Some(Value::String(layout)) if layout == "master" => 1.,
                _ => 0.,
            },
            mfact: num("master:mfact", 0.55),
            orientation: {
                let index = match get("master:orientation") {
                    Some(Value::String(o)) => ORIENTATIONS.iter().position(|x| *x == o),
                    _ => None,
                }
                .unwrap_or(0);
                let mut weights = [0.; 5];
                weights[index] = 1.;
                weights
            },
            split: num("dwindle:default_split_ratio", 1.),
            target: Target::default(),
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
            master: l(a.master, b.master),
            orientation: [0, 1, 2, 3, 4].map(|i| l(a.orientation[i], b.orientation[i])),
            mfact: l(a.mfact, b.mfact),
            split: l(a.split, b.split),
            target: Target {
                float: l(a.target.float, b.target.float),
                size: [
                    l(a.target.size[0], b.target.size[0]),
                    l(a.target.size[1], b.target.size[1]),
                ],
                opacity: l(a.target.opacity, b.target.opacity),
                // Switches and overrides change half way through the morph.
                ..if p < 0.5 { a.target } else { b.target }
            },
        }
    }
}

impl Look {
    /// The look of the window a rule targets: its own border, rounding,
    /// border colour, and shadow, blur and dim switches.
    fn for_target(&self) -> Look {
        let t = &self.target;
        let mut look = self.clone();
        if let Some(b) = t.border {
            look.border = b;
        }
        if let Some(r) = t.rounding {
            look.rounding = r;
        }
        if let Some(c) = t.color {
            look.inactive = (c, c, look.inactive.2);
        }
        if t.no_shadow {
            look.shadow = 0.;
        }
        if t.no_blur {
            look.blur = 0.;
        }
        if t.no_dim {
            look.dim = 0.;
        }
        look
    }
    /// This look on a workspace that `rule` applies to: its gaps, border size,
    /// layout, and the no-border/rounding/shadow and decorate switches.
    /// Other fields (monitor, persistence, names) change nothing drawn here.
    pub fn on_workspace(&self, rule: Option<&hyprland_editor_core::workspace_rule::Rule>) -> Look {
        let mut look = self.clone();
        let Some(rule) = rule.filter(|r| r.is_enabled()) else {
            return look;
        };
        let on = |key: &str| rule.fields.get(key) == Some(&Value::Bool(true));
        let gap = |key: &str| match rule.fields.get(key) {
            Some(Value::CssGap(g)) => Some(g.map(|v| v as f64)),
            Some(v) => number(v).map(|n| [n; 4]),
            None => None,
        };
        if let Some(g) = gap("gaps_in") {
            look.gaps_in = g[0];
        }
        if let Some(g) = gap("gaps_out") {
            look.gaps_out = g;
        }
        if let Some(b) = rule.fields.get("border_size").and_then(number) {
            look.border = b;
        }
        if let Some(Value::String(layout)) = rule.fields.get("layout") {
            match layout.as_str() {
                "dwindle" => look.master = 0.,
                "master" => look.master = 1.,
                _ => {}
            }
        }
        let bare = rule.fields.get("decorate") == Some(&Value::Bool(false));
        if on("no_border") || bare {
            look.border = 0.;
        }
        if on("no_rounding") || bare {
            look.rounding = 0.;
        }
        if on("no_shadow") || bare {
            look.shadow = 0.;
        }
        look
    }
}

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
impl Rect {
    fn lerp(a: Rect, b: Rect, p: f64) -> Rect {
        Rect {
            x: a.x + (b.x - a.x) * p,
            y: a.y + (b.y - a.y) * p,
            w: a.w + (b.w - a.w) * p,
            h: a.h + (b.h - a.h) * p,
        }
    }
    fn inset(self, by: f64) -> Rect {
        Rect {
            x: self.x + by,
            y: self.y + by,
            w: (self.w - 2. * by).max(1.),
            h: (self.h - 2. * by).max(1.),
        }
    }
}
/// Dwindle: each window takes part of the remaining space, split along its
/// longer side; `ratio` 1 splits evenly (Hyprland's default_split_ratio).
fn dwindle(mut rest: Rect, n: usize, ratio: f64) -> Vec<Rect> {
    let share = (ratio.clamp(0.1, 1.9)) / 2.;
    let mut out = vec![];
    for _ in 1..n {
        if rest.w > rest.h {
            let w = rest.w * share;
            out.push(Rect { w, ..rest });
            rest = Rect {
                x: rest.x + w,
                w: rest.w - w,
                ..rest
            };
        } else {
            let h = rest.h * share;
            out.push(Rect { h, ..rest });
            rest = Rect {
                y: rest.y + h,
                h: rest.h - h,
                ..rest
            };
        }
    }
    out.push(rest);
    out
}
const ORIENTATIONS: [&str; 5] = ["left", "right", "top", "bottom", "center"];
/// Stack `n` windows in a column (or a row) filling `area`.
fn stack(area: Rect, n: usize, column: bool) -> Vec<Rect> {
    (0..n)
        .map(|i| {
            if column {
                let h = area.h / n as f64;
                Rect {
                    y: area.y + h * i as f64,
                    h,
                    ..area
                }
            } else {
                let w = area.w / n as f64;
                Rect {
                    x: area.x + w * i as f64,
                    w,
                    ..area
                }
            }
        })
        .collect()
}
/// Master: one window taking `mfact` of the area on the side `orientation`
/// names (0 left … 4 center), the rest stacked beside it.
fn master_at(area: Rect, n: usize, mfact: f64, orientation: usize) -> Vec<Rect> {
    if n == 1 {
        return vec![area];
    }
    let f = mfact.clamp(0.05, 0.95);
    let (w, h) = (area.w * f, area.h * f);
    let rest = n - 1;
    let (main, others) = match orientation {
        1 => (
            Rect {
                x: area.x + area.w - w,
                w,
                ..area
            },
            stack(
                Rect {
                    w: area.w - w,
                    ..area
                },
                rest,
                true,
            ),
        ),
        2 => (
            Rect { h, ..area },
            stack(
                Rect {
                    y: area.y + h,
                    h: area.h - h,
                    ..area
                },
                rest,
                false,
            ),
        ),
        3 => (
            Rect {
                y: area.y + area.h - h,
                h,
                ..area
            },
            stack(
                Rect {
                    h: area.h - h,
                    ..area
                },
                rest,
                false,
            ),
        ),
        4 if rest >= 2 => {
            // Hyprland alternates the stack between the right and left sides.
            let side = (area.w - w) / 2.;
            let right = rest.div_ceil(2);
            let mut others = stack(
                Rect {
                    x: area.x + side + w,
                    w: side,
                    ..area
                },
                right,
                true,
            );
            others.extend(stack(Rect { w: side, ..area }, rest - right, true));
            (
                Rect {
                    x: area.x + side,
                    w,
                    ..area
                },
                others,
            )
        }
        _ => (
            Rect { w, ..area },
            stack(
                Rect {
                    x: area.x + w,
                    w: area.w - w,
                    ..area
                },
                rest,
                true,
            ),
        ),
    };
    let mut out = vec![main];
    out.extend(others);
    out
}
/// The master layout blended over orientation weights.
fn master(area: Rect, n: usize, mfact: f64, weights: [f64; 5]) -> Vec<Rect> {
    let total: f64 = weights.iter().sum::<f64>().max(1e-9);
    let mut out = vec![
        Rect {
            x: 0.,
            y: 0.,
            w: 0.,
            h: 0.
        };
        n
    ];
    for (orientation, weight) in weights.iter().enumerate() {
        if *weight <= 0. {
            continue;
        }
        for (slot, r) in out.iter_mut().zip(master_at(area, n, mfact, orientation)) {
            let k = weight / total;
            slot.x += r.x * k;
            slot.y += r.y * k;
            slot.w += r.w * k;
            slot.h += r.h * k;
        }
    }
    out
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
    // Tile over the area grown by gaps_in, then inset each window by it, so
    // outer edges keep gaps_out and neighbours sit 2 × gaps_in apart.
    let grown = Rect {
        x: area.x - gin,
        y: area.y - gin,
        w: area.w + 2. * gin,
        h: area.h + 2. * gin,
    };
    let tiled = |n: usize| -> Vec<Rect> {
        let dwindle = dwindle(grown, n, look.split);
        let master = master(grown, n, look.mfact, look.orientation);
        dwindle
            .into_iter()
            .zip(master)
            .map(|(d, m)| Rect::lerp(d, m, look.master.clamp(0., 1.)).inset(gin))
            .collect()
    };
    // The fourth window is the rule target: tiled at float 0, centred and
    // sized by the rule at float 1.
    let (four, three) = (tiled(4), tiled(3));
    let f = look.target.float.clamp(0., 1.);
    let floating = Rect {
        x: area.x + (area.w - area.w * look.target.size[0]) / 2.,
        y: area.y + (area.h - area.h * look.target.size[1]) / 2.,
        w: area.w * look.target.size[0],
        h: area.h * look.target.size[1],
    };
    for (i, rect) in four.iter().take(3).enumerate() {
        window(
            cr,
            Rect::lerp(*rect, three[i], f),
            i == 0,
            i,
            look,
            unit,
            1.,
        );
    }
    // dim_around: Hyprland's default 0.4 dim over everything behind it.
    if look.target.dim_around > 0.01 {
        cr.rectangle(m.x, m.y, m.w, m.h);
        cr.set_source_rgba(0., 0., 0., 0.4 * look.target.dim_around.clamp(0., 1.));
        let _ = cr.fill();
    }
    window(
        cr,
        Rect::lerp(four[3], floating, f),
        false,
        3,
        &look.for_target(),
        unit,
        look.target.opacity.clamp(0., 1.),
    );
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

fn window(
    cr: &cairo::Context,
    r: Rect,
    active: bool,
    tone: usize,
    look: &Look,
    unit: f64,
    alpha: f64,
) {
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
    let tones = [
        (0.16, 0.18, 0.26),
        (0.14, 0.20, 0.24),
        (0.20, 0.16, 0.25),
        (0.22, 0.20, 0.14),
    ];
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
    let _ = cr.paint_with_alpha(alpha);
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

/// An animated before → after drawing. `after` is read on every frame, so it
/// follows a form being edited; it stays still while nothing differs.
pub(super) fn widget(before: Look, after: impl Fn() -> Look + 'static) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_height(220)
        .hexpand(true)
        .build();
    let start = std::time::Instant::now();
    area.set_draw_func(move |_, cr, w, h| {
        let after = after();
        let (p, caption) = if before == after {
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
    area.add_tick_callback(|area, _| {
        area.queue_draw();
        gtk::glib::ControlFlow::Continue
    });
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
        // Layouts: dwindle halves along the longer side, master keeps mfact.
        let area = Rect {
            x: 0.,
            y: 0.,
            w: 200.,
            h: 100.,
        };
        let d = dwindle(area, 3, 1.);
        assert_eq!((d[0].w, d[1].h, d[2].y), (100., 50., 50.));
        let m = master(area, 3, 0.75, [1., 0., 0., 0., 0.]);
        assert_eq!((m[0].w, m[1].x, m[2].h), (150., 150., 50.));
        let right = master(area, 3, 0.75, [0., 1., 0., 0., 0.]);
        assert_eq!((right[0].x, right[1].x), (50., 0.));
        let top = master(area, 3, 0.5, [0., 0., 1., 0., 0.]);
        assert_eq!((top[0].h, top[1].y, top[2].x), (50., 50., 100.));
        let center = master(area, 4, 0.5, [0., 0., 0., 0., 1.]);
        assert_eq!((center[0].x, center[1].x, center[3].x), (50., 150., 0.));
        let mut values = BTreeMap::new();
        values.insert("master:orientation".into(), Value::String("center".into()));
        assert_eq!(
            Look::of(&values, &catalogue, BASELINE).orientation,
            [0., 0., 0., 0., 1.]
        );
        let mut values = BTreeMap::new();
        values.insert("general:layout".into(), Value::String("master".into()));
        assert_eq!(Look::of(&values, &catalogue, BASELINE).master, 1.);
        // Rule effects the preview draws.
        use hyprland_editor_core::rule::{Effect, EffectValue, Geometry, Kind, Rule};
        let mut rule = Rule::new("r", Kind::Window);
        rule.effects = vec![
            Effect {
                key: "float".into(),
                value: EffectValue::Literal(Value::Bool(true)),
            },
            Effect {
                key: "size".into(),
                value: EffectValue::Geometry(Geometry::Text("60% 50%".into())),
            },
            Effect {
                key: "opacity".into(),
                value: EffectValue::Literal(Value::Float(0.8)),
            },
        ];
        assert_eq!(
            Target::of(Some(&rule)),
            Target {
                float: 1.,
                size: [0.6, 0.5],
                opacity: 0.8,
                ..Target::default()
            }
        );
        rule.effects = [
            ("border_size", Value::Int(5)),
            ("rounding", Value::Int(0)),
            ("no_shadow", Value::Bool(true)),
            ("no_blur", Value::Bool(true)),
            ("no_dim", Value::Bool(true)),
            ("dim_around", Value::Bool(true)),
            (
                "border_color",
                Value::Gradient {
                    colors: vec![0xffff0000, 0xff0000ff],
                    angle: 45.,
                },
            ),
        ]
        .into_iter()
        .map(|(key, value)| Effect {
            key: key.into(),
            value: EffectValue::Literal(value),
        })
        .collect();
        let target = Target::of(Some(&rule));
        assert_eq!(
            (target.border, target.rounding, target.color),
            (Some(5.), Some(0.), Some([1., 0., 0., 1.]))
        );
        assert!(target.no_shadow && target.no_blur && target.no_dim);
        assert_eq!(target.dim_around, 1.);
        let mut look = Look::of(&BTreeMap::new(), &catalogue, BASELINE);
        look.target = target;
        let window = look.for_target();
        assert_eq!(
            (
                window.border,
                window.rounding,
                window.shadow,
                window.blur,
                window.dim
            ),
            (5., 0., 0., 0., 0.)
        );
        rule.effects = vec![Effect {
            key: "decorate".into(),
            value: EffectValue::Literal(Value::Bool(false)),
        }];
        let bare = Target::of(Some(&rule));
        assert_eq!(
            (bare.border, bare.rounding, bare.no_shadow),
            (Some(0.), Some(0.), true)
        );
        rule.enabled = Some(false);
        assert_eq!(Target::of(Some(&rule)), Target::default());
        assert_eq!(phase(2.5), (1., "after"));
    }
    #[test]
    fn workspace_rules_change_gaps_borders_layout_and_decoration() {
        use hyprland_editor_core::workspace_rule::Rule;
        let look = Look::of(&BTreeMap::new(), &[], "none");
        assert_eq!(look.on_workspace(None), look);
        let mut rule = Rule::new("ws");
        rule.fields.insert("gaps_in".into(), Value::CssGap([2; 4]));
        rule.fields.insert("gaps_out".into(), Value::Int(40));
        rule.fields.insert("border_size".into(), Value::Int(4));
        rule.fields
            .insert("layout".into(), Value::String("master".into()));
        rule.fields.insert("persistent".into(), Value::Bool(true));
        let on = look.on_workspace(Some(&rule));
        assert_eq!(
            (on.gaps_in, on.gaps_out, on.border, on.master),
            (2., [40.; 4], 4., 1.)
        );
        rule.fields.insert("decorate".into(), Value::Bool(false));
        let bare = look.on_workspace(Some(&rule));
        assert_eq!((bare.border, bare.rounding, bare.shadow), (0., 0., 0.));
        rule.enabled = Some(false);
        assert_eq!(look.on_workspace(Some(&rule)), look);
    }
}
