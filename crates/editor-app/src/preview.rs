//! In-app animation simulator. It approximates Hyprland's animation styles on a mock
//! desktop so curves, speeds and styles can be compared without a compositor.
//! It is a visual approximation, not a pixel-exact reproduction of Hyprland's renderer.
use gtk::cairo::{self, Context};
use std::f64::consts::PI;

#[derive(Clone, Debug, PartialEq)]
pub enum Motion {
    Instant,
    Bezier {
        p1: [f64; 2],
        p2: [f64; 2],
        ms: f64,
    },
    /// Pre-sampled spring response at 1 ms resolution.
    Spring {
        samples: std::rc::Rc<Vec<f64>>,
    },
}
impl Motion {
    pub fn spring(stiffness: f64, damping: f64, mass: f64) -> Self {
        let (mut x, mut v) = (0.0_f64, 0.0_f64);
        let dt = 0.001;
        let mut samples = Vec::with_capacity(1024);
        for _ in 0..6000 {
            samples.push(x);
            let a = (-stiffness * (x - 1.) - damping * v) / mass;
            v += a * dt;
            x += v * dt;
            if (x - 1.).abs() < 0.0008 && v.abs() < 0.01 && samples.len() > 30 {
                break;
            }
        }
        samples.push(1.);
        Self::Spring {
            samples: std::rc::Rc::new(samples),
        }
    }
    pub fn duration_ms(&self) -> f64 {
        match self {
            Self::Instant => 0.,
            Self::Bezier { ms, .. } => *ms,
            Self::Spring { samples } => samples.len() as f64,
        }
    }
    /// Animation progress for elapsed milliseconds; may overshoot 1 for elastic curves.
    pub fn at(&self, t: f64) -> f64 {
        if t <= 0. {
            return if matches!(self, Self::Instant) {
                1.
            } else {
                0.
            };
        }
        match self {
            Self::Instant => 1.,
            Self::Bezier { p1, p2, ms } => {
                if t >= *ms {
                    return 1.;
                }
                bezier_y(*p1, *p2, t / ms)
            }
            Self::Spring { samples } => samples.get(t as usize).copied().unwrap_or(1.),
        }
    }
}
fn cubic(a: f64, b: f64, u: f64) -> f64 {
    let v = 1. - u;
    3. * v * v * u * a + 3. * v * u * u * b + u * u * u
}
/// Solve x(u) = x by bisection (x is monotonic for control x in 0..1) and return y(u).
pub fn bezier_y(p1: [f64; 2], p2: [f64; 2], x: f64) -> f64 {
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..40 {
        let mid = (lo + hi) / 2.;
        if cubic(p1[0], p2[0], mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    cubic(p1[1], p2[1], (lo + hi) / 2.)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Anim {
    pub motion: Motion,
    pub style: String,
}
impl Anim {
    pub fn instant() -> Self {
        Self {
            motion: Motion::Instant,
            style: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    OpenClose,
    Move,
    Workspace,
    Special,
    Layer,
    Focus,
    Dim,
    BorderAngle,
    Zoom,
    Popup,
    Dpms,
    Monitor,
}
impl Scenario {
    pub const ALL: [Scenario; 12] = [
        Self::OpenClose,
        Self::Move,
        Self::Workspace,
        Self::Special,
        Self::Layer,
        Self::Focus,
        Self::Dim,
        Self::BorderAngle,
        Self::Zoom,
        Self::Popup,
        Self::Dpms,
        Self::Monitor,
    ];
    pub fn slug(self) -> &'static str {
        match self {
            Self::OpenClose => "window-open-close",
            Self::Move => "window-move",
            Self::Workspace => "workspace-switch",
            Self::Special => "special-workspace",
            Self::Layer => "layer-panel",
            Self::Focus => "focus-border",
            Self::Dim => "dim-inactive",
            Self::BorderAngle => "border-angle",
            Self::Zoom => "zoom",
            Self::Popup => "popup",
            Self::Dpms => "dpms",
            Self::Monitor => "monitor-added",
        }
    }
    pub fn for_node(node: &str) -> Self {
        match node {
            "windowsMove" => Self::Move,
            "workspaces" | "workspacesIn" | "workspacesOut" => Self::Workspace,
            n if n.starts_with("specialWorkspace") => Self::Special,
            "layers" | "layersIn" | "layersOut" | "fadeLayers" | "fadeLayersIn"
            | "fadeLayersOut" => Self::Layer,
            "border" | "fadeSwitch" | "fadeShadow" | "fadeGlow" => Self::Focus,
            "fadeDim" => Self::Dim,
            "borderangle" | "shadowangle" | "glowangle" => Self::BorderAngle,
            "zoomFactor" => Self::Zoom,
            n if n.starts_with("fadePopups") => Self::Popup,
            "fadeDpms" => Self::Dpms,
            "monitorAdded" => Self::Monitor,
            _ => Self::OpenClose,
        }
    }
    /// Animation nodes whose resolved values drive this scenario, in a fixed order.
    pub fn nodes(self) -> &'static [&'static str] {
        match self {
            Self::OpenClose => &[
                "windowsIn",
                "fadeIn",
                "windowsOut",
                "fadeOut",
                "windowsMove",
            ],
            Self::Move => &["windowsMove"],
            Self::Workspace => &["workspacesIn", "workspacesOut"],
            Self::Special => &["specialWorkspaceIn", "specialWorkspaceOut"],
            Self::Layer => &["layersIn", "fadeLayersIn", "layersOut", "fadeLayersOut"],
            Self::Focus => &["border", "fadeSwitch", "fadeShadow"],
            Self::Dim => &["fadeDim"],
            Self::BorderAngle => &["borderangle"],
            Self::Zoom => &["zoomFactor"],
            Self::Popup => &["fadePopupsIn", "fadePopupsOut"],
            Self::Dpms => &["fadeDpms"],
            Self::Monitor => &["monitorAdded"],
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::OpenClose => "Open and close a window",
            Self::Move => "Swap tiled windows",
            Self::Workspace => "Switch workspaces",
            Self::Special => "Toggle the special workspace",
            Self::Layer => "Show and hide a panel layer",
            Self::Focus => "Move focus between windows",
            Self::Dim => "Dim inactive windows",
            Self::BorderAngle => "Rotate the border gradient",
            Self::Zoom => "Cursor zoom",
            Self::Popup => "Open a popup menu",
            Self::Dpms => "Screen off and on",
            Self::Monitor => "Connect a monitor",
        }
    }
}

const HOLD: f64 = 650.;
/// Two phases (forward, backward) with holds; returns (phase, elapsed-in-phase).
pub struct Timeline {
    pub forward: f64,
    pub backward: f64,
}
impl Timeline {
    pub fn cycle(&self) -> f64 {
        self.forward + self.backward + 2. * HOLD + 200.
    }
    pub fn locate(&self, t: f64) -> (bool, f64) {
        let t = t % self.cycle();
        let start = 200.;
        if t < start + self.forward + HOLD {
            (true, t - start)
        } else {
            (false, t - start - self.forward - HOLD)
        }
    }
}

pub fn timeline(scenario: Scenario, a: &[Anim]) -> Timeline {
    let d = |i: usize| a.get(i).map_or(0., |x| x.motion.duration_ms());
    match scenario {
        Scenario::OpenClose => Timeline {
            forward: d(0).max(d(1)).max(d(4)),
            backward: d(2).max(d(3)).max(d(4)),
        },
        Scenario::Workspace | Scenario::Special | Scenario::Popup => Timeline {
            forward: d(0),
            backward: d(1).max(d(0)),
        },
        Scenario::Layer => Timeline {
            forward: d(0).max(d(1)),
            backward: d(2).max(d(3)),
        },
        Scenario::Focus => Timeline {
            forward: d(0).max(d(1)).max(d(2)),
            backward: d(0).max(d(1)).max(d(2)),
        },
        Scenario::BorderAngle => Timeline {
            forward: d(0).max(300.) * 2.,
            backward: 0.,
        },
        _ => Timeline {
            forward: d(0),
            backward: d(0),
        },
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
    fn scaled(self, sx: f64, sy: f64) -> Rect {
        let (cx, cy) = (self.x + self.w / 2., self.y + self.h / 2.);
        Rect {
            x: cx - self.w * sx / 2.,
            y: cy - self.h * sy / 2.,
            w: self.w * sx,
            h: self.h * sy,
        }
    }
    fn shifted(self, dx: f64, dy: f64) -> Rect {
        Rect {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }
}

const PALETTE: [(f64, f64, f64); 5] = [
    (0.16, 0.18, 0.26),
    (0.14, 0.20, 0.24),
    (0.20, 0.16, 0.25),
    (0.15, 0.17, 0.22),
    (0.18, 0.19, 0.17),
];

fn rounded(cr: &Context, r: Rect, radius: f64) {
    let radius = radius.min(r.w / 2.).min(r.h / 2.).max(0.);
    cr.new_sub_path();
    cr.arc(r.x + r.w - radius, r.y + radius, radius, -PI / 2., 0.);
    cr.arc(r.x + r.w - radius, r.y + r.h - radius, radius, 0., PI / 2.);
    cr.arc(r.x + radius, r.y + r.h - radius, radius, PI / 2., PI);
    cr.arc(r.x + radius, r.y + radius, radius, PI, 1.5 * PI);
    cr.close_path();
}

struct Win {
    rect: Rect,
    alpha: f64,
    active: f64,
    angle: f64,
    tone: usize,
    shadow: f64,
}
impl Win {
    fn new(rect: Rect, tone: usize) -> Self {
        Self {
            rect,
            alpha: 1.,
            active: 0.,
            angle: 0.,
            tone,
            shadow: 0.5,
        }
    }
}

fn draw_window(cr: &Context, w: &Win, unit: f64) {
    if w.alpha <= 0.002 || w.rect.w < 1. || w.rect.h < 1. {
        return;
    }
    let r = w.rect;
    let radius = 10. * unit;
    cr.push_group();
    // shadow
    for i in 0..6 {
        let spread = (i as f64 + 1.) * 2.5 * unit;
        rounded(
            cr,
            Rect {
                x: r.x - spread,
                y: r.y - spread + 4. * unit,
                w: r.w + spread * 2.,
                h: r.h + spread * 2.,
            },
            radius + spread,
        );
        cr.set_source_rgba(0., 0., 0., 0.05 * w.shadow);
        let _ = cr.fill();
    }
    // border gradient (inactive grey -> active teal/violet)
    let bw = 2.5 * unit;
    let (cx, cy) = (r.x + r.w / 2., r.y + r.h / 2.);
    let len = (r.w.max(r.h)) / 2.;
    let (dx, dy) = (w.angle.cos() * len, w.angle.sin() * len);
    let grad = cairo::LinearGradient::new(cx - dx, cy - dy, cx + dx, cy + dy);
    let mix = |a: f64, b: f64| a + (b - a) * w.active.clamp(0., 1.);
    // Hyprland's stock borders: inactive #595959, active #33ccff → #00ff99.
    grad.add_color_stop_rgb(0., mix(0.35, 0.20), mix(0.35, 0.80), mix(0.35, 1.0));
    grad.add_color_stop_rgb(1., mix(0.35, 0.0), mix(0.35, 1.0), mix(0.35, 0.60));
    rounded(cr, r, radius);
    cr.set_source(&grad).ok();
    let _ = cr.fill();
    let inner = Rect {
        x: r.x + bw,
        y: r.y + bw,
        w: (r.w - 2. * bw).max(0.),
        h: (r.h - 2. * bw).max(0.),
    };
    let (tr, tg, tb) = PALETTE[w.tone % PALETTE.len()];
    rounded(cr, inner, radius - bw);
    cr.set_source_rgb(tr, tg, tb);
    let _ = cr.fill();
    // title dots and faux content
    cr.save().ok();
    rounded(cr, inner, radius - bw);
    cr.clip();
    let pad = 10. * unit;
    for (i, c) in [(0.93, 0.42, 0.45), (0.95, 0.77, 0.38), (0.45, 0.82, 0.55)]
        .iter()
        .enumerate()
    {
        cr.arc(
            inner.x + pad + i as f64 * 9. * unit,
            inner.y + pad,
            3. * unit,
            0.,
            2. * PI,
        );
        cr.set_source_rgba(c.0, c.1, c.2, 0.9);
        let _ = cr.fill();
    }
    for line in 0..8 {
        let y = inner.y + pad * 2.4 + line as f64 * 9. * unit;
        if y + 4. * unit > inner.y + inner.h - pad {
            break;
        }
        let frac = [0.7, 0.45, 0.85, 0.3, 0.6, 0.75, 0.4, 0.55][(line + w.tone) % 8];
        rounded(
            cr,
            Rect {
                x: inner.x + pad,
                y,
                w: (inner.w - 2. * pad) * frac,
                h: 4. * unit,
            },
            2. * unit,
        );
        cr.set_source_rgba(1., 1., 1., if line == 0 { 0.28 } else { 0.11 });
        let _ = cr.fill();
    }
    cr.restore().ok();
    let _ = cr.pop_group_to_source();
    let _ = cr.paint_with_alpha(w.alpha.clamp(0., 1.));
}

fn wallpaper(cr: &Context, m: Rect, shift: f64) {
    let g = cairo::LinearGradient::new(m.x, m.y, m.x + m.w, m.y + m.h);
    g.add_color_stop_rgb(0., 0.10, 0.11, 0.13);
    g.add_color_stop_rgb(0.55 + 0.1 * shift.sin(), 0.13, 0.14, 0.17);
    g.add_color_stop_rgb(1., 0.08, 0.12, 0.13);
    cr.rectangle(m.x, m.y, m.w, m.h);
    cr.set_source(&g).ok();
    let _ = cr.fill();
    // soft glow blobs
    for (fx, fy, rad, c) in [
        (0.2, 0.85, 0.5, (0.20, 0.80, 1.0)),
        (0.9, 0.15, 0.35, (0.0, 1.0, 0.60)),
    ] {
        let (x, y, r) = (m.x + m.w * fx, m.y + m.h * fy, m.w * rad);
        let rg = cairo::RadialGradient::new(x, y, 0., x, y, r);
        rg.add_color_stop_rgba(0., c.0, c.1, c.2, 0.07);
        rg.add_color_stop_rgba(1., c.0, c.1, c.2, 0.);
        cr.rectangle(m.x, m.y, m.w, m.h);
        cr.set_source(&rg).ok();
        let _ = cr.fill();
    }
}

fn bar(cr: &Context, m: Rect, unit: f64, rect: Rect, alpha: f64, workspace: usize) {
    if alpha <= 0.002 {
        return;
    }
    cr.push_group();
    rounded(cr, rect, 8. * unit);
    cr.set_source_rgba(0.08, 0.09, 0.13, 0.92);
    let _ = cr.fill();
    for i in 0..5 {
        let active = i + 1 == workspace;
        let x = rect.x + 12. * unit + i as f64 * 13. * unit;
        rounded(
            cr,
            Rect {
                x,
                y: rect.y + rect.h / 2. - 3. * unit,
                w: if active { 18. * unit } else { 6. * unit },
                h: 6. * unit,
            },
            3. * unit,
        );
        if active {
            cr.set_source_rgb(0.20, 0.80, 1.0);
        } else {
            cr.set_source_rgba(1., 1., 1., 0.3);
        }
        let _ = cr.fill();
    }
    cr.set_source_rgba(1., 1., 1., 0.55);
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(8. * unit);
    cr.move_to(
        rect.x + rect.w - 34. * unit,
        rect.y + rect.h / 2. + 3. * unit,
    );
    let _ = cr.show_text("12:00");
    let _ = cr.pop_group_to_source();
    let _ = cr.paint_with_alpha(alpha.clamp(0., 1.));
    let _ = m;
}

fn percent(style: &str, default: f64) -> f64 {
    style
        .split_whitespace()
        .find_map(|t| t.strip_suffix('%'))
        .and_then(|t| t.parse::<f64>().ok())
        .map_or(default, |v| (v / 100.).clamp(0., 1.))
}

/// Geometry of a window entering (`p` 0→1) or leaving (`p` 1→0) under a window style.
fn window_style(style: &str, target: Rect, m: Rect, p: f64) -> Rect {
    let s = style.trim();
    if let Some(rest) = s.strip_prefix("slide") {
        let dir = rest.trim();
        let (cx, cy) = (target.x + target.w / 2., target.y + target.h / 2.);
        let left = cx - m.x;
        let right = m.x + m.w - cx;
        let top = cy - m.y;
        let bottom = m.y + m.h - cy;
        let edge = match dir {
            "left" => 0,
            "right" => 1,
            "top" => 2,
            "bottom" => 3,
            _ => {
                let min = left.min(right).min(top).min(bottom);
                if min == left {
                    0
                } else if min == right {
                    1
                } else if min == top {
                    2
                } else {
                    3
                }
            }
        };
        let start = match edge {
            0 => target.shifted(m.x - target.x - target.w, 0.),
            1 => target.shifted(m.x + m.w - target.x, 0.),
            2 => target.shifted(0., m.y - target.y - target.h),
            _ => target.shifted(0., m.y + m.h - target.y),
        };
        Rect::lerp(start, target, p)
    } else if s.starts_with("gnome") {
        target.scaled(1., p.max(0.))
    } else {
        let min = percent(s, 0.8);
        let sc = min + (1. - min) * p;
        target.scaled(sc, sc)
    }
}

pub struct Frame<'a> {
    pub scenario: Scenario,
    pub anims: &'a [Anim],
    pub t: f64,
}

pub fn draw(cr: &Context, width: f64, height: f64, frame: &Frame) {
    // Letterboxed 16:9 monitor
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
    let unit = mw / 640.;
    cr.save().ok();
    rounded(cr, m, 12. * unit);
    cr.clip();
    let a = |i: usize| frame.anims.get(i).cloned().unwrap_or_else(Anim::instant);
    let tl = timeline(frame.scenario, frame.anims);
    let (forward, local) = tl.locate(frame.t);
    let gap = 10. * unit;
    let bar_h = 22. * unit;
    let bar_rect = Rect {
        x: m.x + gap,
        y: m.y + gap * 0.7,
        w: m.w - 2. * gap,
        h: bar_h,
    };
    let area = Rect {
        x: m.x + gap,
        y: m.y + gap * 1.4 + bar_h,
        w: m.w - 2. * gap,
        h: m.h - gap * 2.4 - bar_h,
    };
    let half = |i: usize, n: usize| Rect {
        x: area.x + (area.w + gap) / n as f64 * i as f64,
        y: area.y,
        w: (area.w + gap) / n as f64 - gap,
        h: area.h,
    };
    let stack = |n: usize| -> Vec<Rect> {
        // master-left, stack on the right
        if n == 1 {
            return vec![area];
        }
        let master = Rect {
            w: (area.w - gap) * 0.55,
            ..area
        };
        let sx = area.x + master.w + gap;
        let sw = area.w - master.w - gap;
        let sh = (area.h - gap * (n - 2) as f64) / (n - 1) as f64;
        let mut out = vec![master];
        for i in 0..n - 1 {
            out.push(Rect {
                x: sx,
                y: area.y + i as f64 * (sh + gap),
                w: sw,
                h: sh,
            });
        }
        out
    };
    match frame.scenario {
        Scenario::OpenClose => {
            wallpaper(cr, m, 0.);
            bar(cr, m, unit, bar_rect, 1., 1);
            let (geo, fade) = if forward { (a(0), a(1)) } else { (a(2), a(3)) };
            let mv = a(4);
            let pg = geo.motion.at(local);
            let pf = fade.motion.at(local).clamp(0., 1.);
            let pm = mv.motion.at(local);
            let (pg, pf, pm) = if forward {
                (pg, pf, pm)
            } else {
                (1. - pg, 1. - pf, 1. - pm)
            };
            let mut w1 = Win::new(Rect::lerp(area, half(0, 2), pm), 0);
            w1.active = 1. - pf;
            draw_window(cr, &w1, unit);
            let mut w2 = Win::new(window_style(&geo.style, half(1, 2), m, pg), 2);
            w2.alpha = pf;
            w2.active = pf;
            draw_window(cr, &w2, unit);
        }
        Scenario::Move => {
            wallpaper(cr, m, 0.);
            bar(cr, m, unit, bar_rect, 1., 1);
            let p = a(0).motion.at(local);
            let p = if forward { p } else { 1. - p };
            let r = stack(3);
            let mut w0 = Win::new(Rect::lerp(r[0], r[1], p), 0);
            w0.active = 1.;
            draw_window(cr, &Win::new(r[2], 3), unit);
            draw_window(cr, &Win::new(Rect::lerp(r[1], r[0], p), 1), unit);
            draw_window(cr, &w0, unit);
        }
        Scenario::Workspace | Scenario::Special => {
            let special = frame.scenario == Scenario::Special;
            let anim = if forward { a(0) } else { a(1) };
            let raw = anim.motion.at(local);
            let style = if anim.style.is_empty() {
                if special { "slidevert" } else { "slide" }.to_string()
            } else {
                anim.style.clone()
            };
            let vertical = style.contains("vert");
            let fade_only = style == "fade";
            let slidefade = style.starts_with("slidefade");
            let dist = if slidefade { percent(&style, 0.2) } else { 1. };
            let ws_a: Vec<Win> = stack(2)
                .into_iter()
                .enumerate()
                .map(|(i, r)| Win::new(r, i))
                .collect();
            let ws_b: Vec<Win> = stack(3)
                .into_iter()
                .enumerate()
                .map(|(i, r)| Win::new(r, i + 2))
                .collect();
            wallpaper(cr, m, 0.);
            if special {
                draw_ws(cr, &ws_a, 0., 0., 1., unit);
                bar(cr, m, unit, bar_rect, 1., 1);
                let p = if forward { raw } else { 1. - raw };
                cr.rectangle(m.x, m.y, m.w, m.h);
                cr.set_source_rgba(0., 0., 0., 0.45 * p.clamp(0., 1.));
                let _ = cr.fill();
                let target = area.scaled(0.72, 0.8);
                let (dx, dy, alpha) = if fade_only {
                    (0., 0., p)
                } else if vertical {
                    (0., -(1. - p) * m.h * dist, if slidefade { p } else { 1. })
                } else {
                    (-(1. - p) * m.w * dist, 0., if slidefade { p } else { 1. })
                };
                let mut w = Win::new(target.shifted(dx, dy), 4);
                w.alpha = alpha;
                w.active = 1.;
                draw_window(cr, &w, unit);
            } else {
                // forward: 1 -> 2 (new from the right), backward: 2 -> 1
                let (old, new, sign, ws_num) = if forward {
                    (&ws_a, &ws_b, 1., 2)
                } else {
                    (&ws_b, &ws_a, -1., 1)
                };
                let p = raw;
                let (ox, oy, nx, ny) = if fade_only {
                    (0., 0., 0., 0.)
                } else if vertical {
                    let d = m.h * dist * sign;
                    (0., -p * d, 0., (1. - p) * d)
                } else {
                    let d = m.w * dist * sign;
                    (-p * d, 0., (1. - p) * d, 0.)
                };
                let (oa, na) = if fade_only || slidefade {
                    (1. - p, p)
                } else {
                    (1., 1.)
                };
                draw_ws(cr, old, ox, oy, oa.clamp(0., 1.), unit);
                draw_ws(cr, new, nx, ny, na.clamp(0., 1.), unit);
                bar(
                    cr,
                    m,
                    unit,
                    bar_rect,
                    1.,
                    if p > 0.5 { ws_num } else { 3 - ws_num },
                );
            }
        }
        Scenario::Layer => {
            wallpaper(cr, m, 0.);
            let r = stack(2);
            let ws: Vec<Win> = r.iter().enumerate().map(|(i, r)| Win::new(*r, i)).collect();
            draw_ws(cr, &ws, 0., 0., 1., unit);
            let (geo, fade) = if forward { (a(0), a(1)) } else { (a(2), a(3)) };
            let pg = geo.motion.at(local);
            let pf = fade.motion.at(local).clamp(0., 1.);
            let (pg, pf) = if forward {
                (pg, pf)
            } else {
                (1. - pg, 1. - pf)
            };
            let style = geo.style.trim();
            let rect = if style.starts_with("popin") {
                let min = percent(style, 0.8);
                let s = min + (1. - min) * pg;
                bar_rect.scaled(s, s)
            } else if style == "fade" {
                bar_rect
            } else {
                // slide (default): from the nearest edge, which is the top for a bar
                let start = bar_rect.shifted(0., -(bar_rect.y - m.y) - bar_rect.h);
                Rect::lerp(start, bar_rect, pg)
            };
            bar(cr, m, unit, rect, pf, 1);
        }
        Scenario::Focus => {
            wallpaper(cr, m, 0.);
            bar(cr, m, unit, bar_rect, 1., 1);
            let border = a(0).motion.at(local);
            let switch = a(1).motion.at(local).clamp(0., 1.);
            let shadow = a(2).motion.at(local).clamp(0., 1.);
            let (b, s, sh) = if forward {
                (border, switch, shadow)
            } else {
                (1. - border, 1. - switch, 1. - shadow)
            };
            let mut w1 = Win::new(half(0, 2), 0);
            let mut w2 = Win::new(half(1, 2), 1);
            w1.active = 1. - b;
            w2.active = b;
            w1.alpha = 1. - 0.18 * s;
            w2.alpha = 0.82 + 0.18 * s;
            w1.shadow = 1. - 0.7 * sh;
            w2.shadow = 0.3 + 0.7 * sh;
            draw_window(cr, &w1, unit);
            draw_window(cr, &w2, unit);
            cursor(
                cr,
                Rect::lerp(half(0, 2), half(1, 2), b.clamp(0., 1.)),
                unit,
            );
        }
        Scenario::Dim => {
            wallpaper(cr, m, 0.);
            bar(cr, m, unit, bar_rect, 1., 1);
            let p = a(0).motion.at(local).clamp(0., 1.);
            let p = if forward { p } else { 1. - p };
            let mut w1 = Win::new(half(0, 2), 0);
            w1.active = 1.;
            draw_window(cr, &w1, unit);
            draw_window(cr, &Win::new(half(1, 2), 1), unit);
            rounded(cr, half(1, 2), 10. * unit);
            cr.set_source_rgba(0., 0., 0., 0.5 * p);
            let _ = cr.fill();
        }
        Scenario::BorderAngle => {
            wallpaper(cr, m, 0.);
            bar(cr, m, unit, bar_rect, 1., 1);
            let anim = a(0);
            let period = anim.motion.duration_ms().max(1.);
            let once = anim.style.trim() == "once";
            let turns = if matches!(anim.motion, Motion::Instant) {
                0.
            } else if once {
                anim.motion.at(local)
            } else {
                frame.t / period
            };
            let mut w = Win::new(area.scaled(0.7, 0.85), 0);
            w.active = 1.;
            w.angle = turns * 2. * PI;
            draw_window(cr, &w, unit);
        }
        Scenario::Zoom => {
            let p = a(0).motion.at(local);
            let p = if forward { p } else { 1. - p };
            let z = 1. + 1.2 * p;
            let (cx, cy) = (m.x + m.w * 0.62, m.y + m.h * 0.45);
            cr.save().ok();
            cr.translate(cx, cy);
            cr.scale(z, z);
            cr.translate(-cx, -cy);
            wallpaper(cr, m, 0.);
            bar(cr, m, unit, bar_rect, 1., 1);
            for (i, r) in stack(2).into_iter().enumerate() {
                let mut w = Win::new(r, i);
                w.active = if i == 1 { 1. } else { 0. };
                draw_window(cr, &w, unit);
            }
            cursor(
                cr,
                Rect {
                    x: cx - 1.,
                    y: cy - 1.,
                    w: 2.,
                    h: 2.,
                },
                unit,
            );
            cr.restore().ok();
        }
        Scenario::Popup => {
            wallpaper(cr, m, 0.);
            bar(cr, m, unit, bar_rect, 1., 1);
            let mut w = Win::new(area.scaled(0.8, 0.9), 0);
            w.active = 1.;
            draw_window(cr, &w, unit);
            let anim = if forward { a(0) } else { a(1) };
            let p = anim.motion.at(local).clamp(0., 1.);
            let p = if forward { p } else { 1. - p };
            let menu = Rect {
                x: area.x + area.w * 0.42,
                y: area.y + area.h * 0.3,
                w: 120. * unit,
                h: 110. * unit,
            };
            cr.push_group();
            rounded(cr, menu, 8. * unit);
            cr.set_source_rgb(0.12, 0.13, 0.19);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(1., 1., 1., 0.12);
            cr.set_line_width(unit);
            let _ = cr.stroke();
            for i in 0..5 {
                rounded(
                    cr,
                    Rect {
                        x: menu.x + 10. * unit,
                        y: menu.y + 12. * unit + i as f64 * 19. * unit,
                        w: menu.w * [0.6, 0.45, 0.7, 0.5, 0.35][i],
                        h: 5. * unit,
                    },
                    2. * unit,
                );
                cr.set_source_rgba(1., 1., 1., 0.25);
                let _ = cr.fill();
            }
            let _ = cr.pop_group_to_source();
            let _ = cr.paint_with_alpha(p);
            cursor(cr, menu.shifted(-4. * unit, -4. * unit), unit);
        }
        Scenario::Dpms => {
            wallpaper(cr, m, 0.);
            bar(cr, m, unit, bar_rect, 1., 1);
            for (i, r) in stack(2).into_iter().enumerate() {
                draw_window(cr, &Win::new(r, i), unit);
            }
            let p = a(0).motion.at(local).clamp(0., 1.);
            let p = if forward { p } else { 1. - p };
            cr.rectangle(m.x, m.y, m.w, m.h);
            cr.set_source_rgba(0., 0., 0., p);
            let _ = cr.fill();
        }
        Scenario::Monitor => {
            cr.set_source_rgb(0.05, 0.05, 0.07);
            let _ = cr.paint();
            let p = a(0).motion.at(local);
            let p = if forward { p } else { 1. - p };
            cr.save().ok();
            let s = 0.6 + 0.4 * p;
            cr.translate(m.x + m.w / 2., m.y + m.h / 2.);
            cr.scale(s, s);
            cr.translate(-(m.x + m.w / 2.), -(m.y + m.h / 2.));
            cr.push_group();
            wallpaper(cr, m, 0.);
            bar(cr, m, unit, bar_rect, 1., 1);
            for (i, r) in stack(2).into_iter().enumerate() {
                draw_window(cr, &Win::new(r, i), unit);
            }
            let _ = cr.pop_group_to_source();
            let _ = cr.paint_with_alpha(p.clamp(0., 1.));
            cr.restore().ok();
        }
    }
    cr.restore().ok();
    // monitor bezel
    rounded(cr, m, 12. * unit);
    cr.set_source_rgba(1., 1., 1., 0.08);
    cr.set_line_width(1.);
    let _ = cr.stroke();
}

fn draw_ws(cr: &Context, wins: &[Win], dx: f64, dy: f64, alpha: f64, unit: f64) {
    for (i, w) in wins.iter().enumerate() {
        let mut moved = Win::new(w.rect.shifted(dx, dy), w.tone);
        moved.alpha = alpha;
        moved.active = if i == 0 { 1. } else { 0. };
        draw_window(cr, &moved, unit);
    }
}

fn cursor(cr: &Context, target: Rect, unit: f64) {
    let (x, y) = (target.x + target.w * 0.5, target.y + target.h * 0.5);
    cr.move_to(x, y);
    cr.line_to(x, y + 16. * unit);
    cr.line_to(x + 4.5 * unit, y + 12. * unit);
    cr.line_to(x + 11. * unit, y + 12. * unit);
    cr.close_path();
    cr.set_source_rgb(1., 1., 1.);
    let _ = cr.fill_preserve();
    cr.set_source_rgb(0., 0., 0.);
    cr.set_line_width(unit);
    let _ = cr.stroke();
}

/// Small curve plot: progress over normalized time, with the overshoot visible.
pub fn draw_curve(cr: &Context, width: f64, height: f64, motion: &Motion, playhead: Option<f64>) {
    let pad = 10.;
    let (w, h) = (width - 2. * pad, height - 2. * pad);
    let y0 = pad + h * 0.8;
    let y1 = pad + h * 0.2;
    cr.set_source_rgba(1., 1., 1., 0.06);
    rounded(
        cr,
        Rect {
            x: 0.,
            y: 0.,
            w: width,
            h: height,
        },
        10.,
    );
    let _ = cr.fill();
    cr.set_line_width(1.);
    cr.set_source_rgba(1., 1., 1., 0.15);
    cr.set_dash(&[3., 4.], 0.);
    for y in [y0, y1] {
        cr.move_to(pad, y);
        cr.line_to(pad + w, y);
    }
    let _ = cr.stroke();
    cr.set_dash(&[], 0.);
    let dur = motion.duration_ms().max(1.);
    let point = |f: f64| {
        let v = motion.at(f * dur);
        (pad + f * w, y0 + (y1 - y0) * v)
    };
    let g = cairo::LinearGradient::new(pad, 0., pad + w, 0.);
    g.add_color_stop_rgb(0., 0.20, 0.80, 1.0);
    g.add_color_stop_rgb(1., 0.0, 1.0, 0.60);
    cr.set_source(&g).ok();
    cr.set_line_width(2.5);
    let (x, y) = point(0.);
    cr.move_to(x, y);
    for i in 1..=120 {
        let (x, y) = point(i as f64 / 120.);
        cr.line_to(x, y);
    }
    let _ = cr.stroke();
    if let Some(f) = playhead {
        let (x, y) = point(f.clamp(0., 1.));
        cr.arc(x, y, 4.5, 0., 2. * PI);
        cr.set_source_rgb(1., 1., 1.);
        let _ = cr.fill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bezier_endpoints_and_overshoot() {
        let m = Motion::Bezier {
            p1: [0.05, 0.9],
            p2: [0.1, 1.05],
            ms: 700.,
        };
        assert_eq!(m.at(0.), 0.);
        assert_eq!(m.at(700.), 1.);
        assert!((0..700).any(|t| m.at(t as f64) > 1.));
        let linear = Motion::Bezier {
            p1: [0., 0.],
            p2: [1., 1.],
            ms: 100.,
        };
        assert!((linear.at(50.) - 0.5).abs() < 1e-6);
    }
    #[test]
    fn spring_settles() {
        let m = Motion::spring(250., 25., 1.);
        let d = m.duration_ms();
        assert!(d > 50. && d < 6001.);
        assert!((m.at(d) - 1.).abs() < 1e-9);
    }
    #[test]
    fn scenario_mapping_covers_public_nodes() {
        assert_eq!(Scenario::for_node("workspacesIn"), Scenario::Workspace);
        assert_eq!(Scenario::for_node("specialWorkspaceOut"), Scenario::Special);
        assert_eq!(Scenario::for_node("windowsIn"), Scenario::OpenClose);
        assert_eq!(Scenario::for_node("borderangle"), Scenario::BorderAngle);
    }
}

#[cfg(test)]
mod render_tests {
    use super::*;
    /// Set HYPRLAND_EDITOR_PREVIEW_FRAMES=<dir> to dump a contact sheet of frames.
    #[test]
    fn frames_change_over_time() {
        let anims = vec![
            Anim {
                motion: Motion::Bezier {
                    p1: [0.05, 0.9],
                    p2: [0.1, 1.05],
                    ms: 600.,
                },
                style: "slide".into(),
            },
            Anim {
                motion: Motion::spring(220., 11., 1.),
                style: "slide".into(),
            },
        ];
        let mut hashes = vec![];
        for (i, t) in [150., 300., 400., 500., 900.].iter().enumerate() {
            let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 320, 180).unwrap();
            {
                let cr = Context::new(&surface).unwrap();
                draw(
                    &cr,
                    320.,
                    180.,
                    &Frame {
                        scenario: Scenario::Workspace,
                        anims: &anims,
                        t: *t,
                    },
                );
            }
            surface.flush();
            let data = surface.take_data().unwrap().to_vec();
            hashes.push(data.iter().map(|b| *b as u64).sum::<u64>());
            if let Ok(dir) = std::env::var("HYPRLAND_EDITOR_PREVIEW_FRAMES") {
                std::fs::write(format!("{dir}/frame{i}.bgra"), &data).unwrap();
            }
        }
        assert!(
            hashes.windows(2).any(|w| w[0] != w[1]),
            "preview did not animate"
        );
    }
}
