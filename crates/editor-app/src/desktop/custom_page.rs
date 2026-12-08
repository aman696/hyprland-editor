//! The Custom page (phase I): lay out your own bars, panels and desktop
//! widgets on a drawn canvas; written as one Quickshell `shell.qml`.
use super::canvas::{
    self, Action, Align, Element, Kind, Layer, Level, Place, Show, Source, Surface,
};
use super::{run, theme};
use adw::prelude::*;
use gtk::cairo;
use gtk::prelude::GdkCairoContextExt;
use std::{cell::RefCell, rc::Rc};

/// The trial key and the applied config's folder name.
const TRIAL: &str = "quickshell-custom";
const DIR: &str = "quickshell/hyprland-editor-custom";

/// What the page is editing; the surfaces themselves live in the design file.
#[derive(Default)]
struct Editor {
    surface: usize,
    element: Option<usize>,
    /// Canvas zoom: `None` fits the surface in about 560 px, `Some(k)` draws
    /// it at `k` canvas pixels per surface pixel (scrolling when wider).
    zoom: Option<f64>,
    /// The child being edited inside a group: (the group's index, the
    /// child's); only counts while that group is the selected element.
    child: Option<(usize, usize)>,
    /// A click or drag on the canvas asked for this rebuild: the new canvas
    /// takes focus (once), so arrow keys keep nudging.
    focus: bool,
}

/// The zoom choices above the canvas: label, widget name, zoom.
const ZOOMS: [(&str, &str, Option<f64>); 3] = [
    ("Fit", "custom-zoom-fit", None),
    ("100 %", "custom-zoom-100", Some(1.)),
    ("200 %", "custom-zoom-200", Some(2.)),
];

/// The child of group `element` being edited, if any.
fn selected_child(element: usize) -> Option<usize> {
    EDITOR.with(|ed| {
        let ed = ed.borrow();
        ed.child
            .filter(|(g, _)| Some(*g) == ed.element && *g == element)
            .map(|(_, c)| c)
    })
}

/// Point the editor at surface `surface` with nothing selected (zoom stays).
fn select_surface(surface: usize) {
    EDITOR.with(|ed| {
        let mut ed = ed.borrow_mut();
        ed.surface = surface;
        ed.element = None;
        ed.child = None;
    });
}

thread_local! {
    static EDITOR: RefCell<Editor> = RefCell::new(Editor::default());
}

fn load() -> Vec<Surface> {
    theme::with(|c| canvas::surfaces(&c.design.part("custom").options))
}

fn store(list: &[Surface]) {
    theme::with(|c| {
        let part = c.design.part("custom");
        part.program = Some("quickshell".into());
        canvas::store(&mut part.options, list);
    });
    theme::save_later();
}

/// Change the edited surface's data and keep it.
fn edit(f: impl FnOnce(&mut Surface, Option<usize>)) {
    let mut list = load();
    let (s, e) = EDITOR.with(|ed| {
        let ed = ed.borrow();
        (ed.surface, ed.element)
    });
    if let Some(surface) = list.get_mut(s) {
        f(surface, e.filter(|i| *i < surface.elements.len()));
        store(&list);
    }
}

/// Change the selected element, or the selected child inside it; a group
/// is then sized to its children again.
fn edit_element(f: impl FnOnce(&mut Element)) {
    let child = EDITOR
        .with(|ed| ed.borrow().element)
        .and_then(selected_child);
    edit(|s, e| {
        let Some(e) = e.and_then(|i| s.elements.get_mut(i)) else {
            return;
        };
        match (child, &mut e.kind) {
            (Some(j), Kind::Group { children, .. }) => {
                if let Some(c) = children.get_mut(j) {
                    f(c);
                }
            }
            _ => f(e),
        }
        canvas::fit_group(e);
    });
}

/// What an element is, in a word or two.
fn kind_label(k: &Kind) -> &'static str {
    match k {
        Kind::Text { source } => SOURCES[source_index(source)],
        Kind::Level { .. } => "Level bar",
        Kind::Workspaces => "Workspaces",
        Kind::Tray => "Tray icons",
        Kind::Image { .. } => "Image",
        Kind::Shape { .. } => "Shape",
        Kind::Group {
            vertical: false, ..
        } => "Row group",
        Kind::Group { vertical: true, .. } => "Column group",
    }
}

/// The custom surfaces as a component for the bar's folder, or `None`
/// when the design has none.
pub(crate) fn component() -> Option<String> {
    let list = load();
    (!list.is_empty()).then(|| {
        let title = theme::with(|c| c.design.name.clone());
        canvas::component_qml(&list, &theme::resolved("custom"), &title)
    })
}

fn qml() -> String {
    let title = theme::with(|c| c.design.name.clone());
    canvas::shell_qml(&load(), &theme::resolved("custom"), &title)
}

fn config_dir() -> Option<std::path::PathBuf> {
    run::config_path(DIR)
}

/// The command that starts the applied custom surfaces on their own (none
/// when they run inside the bar's process, or were never applied).
pub(crate) fn start_command() -> Option<String> {
    if super::bar_page::joined_dir().is_some() {
        return None;
    }
    let dir = config_dir().filter(|d| d.join("shell.qml").exists())?;
    Some(super::bar_page::autostart_command(&dir))
}

/// A sample of a Qt date format, for the canvas.
fn sample_time(format: &str) -> String {
    let chars: Vec<char> = format.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let mut n = 1;
        while i + n < chars.len() && chars[i + n] == c {
            n += 1;
        }
        out.push_str(&match (c, n) {
            ('H' | 'h', _) => "12".into(),
            ('m', _) => "34".into(),
            ('s', _) => "56".into(),
            ('d', 1 | 2) => "1".into(),
            ('d', 3) => "Mon".into(),
            ('d', _) => "Monday".into(),
            ('M', 1 | 2) => "12".into(),
            ('M', 3) => "Dec".into(),
            ('M', _) => "December".into(),
            ('y', _) => "2026".into(),
            ('A' | 'a', _) => "PM".into(),
            _ => c.to_string().repeat(n),
        });
        i += n;
    }
    out
}

/// What an element shows on the canvas.
fn sample(kind: &Kind) -> String {
    match kind {
        Kind::Text { source } => match source {
            Source::Static { text } => text.clone(),
            Source::Clock { format } => sample_time(format),
            Source::Window => "Firefox — Hyprland Wiki".into(),
            Source::Battery => "87%".into(),
            Source::Volume => "45%".into(),
            Source::Brightness => "70%".into(),
            Source::Network => "Wi-Fi".into(),
            Source::Cpu => "12%".into(),
            Source::Memory => "38%".into(),
            Source::Command { command, .. } => format!("$ {command}"),
            Source::Workspace => "2".into(),
            Source::Submap => "resize".into(),
            Source::Media => "Artist – Song".into(),
        },
        Kind::Image { .. } => "Image".into(),
        _ => String::new(),
    }
}

fn rgba(hex: &str, alpha: f64) -> (f64, f64, f64, f64) {
    let (h, a) = theme::hex(hex).unwrap_or_else(|| ("#808080".into(), 1.));
    let n = u32::from_str_radix(&h[1..], 16).unwrap_or(0x808080);
    let c = |s: u32| f64::from((n >> s) & 0xff) / 255.;
    (c(16), c(8), c(0), a * alpha)
}

fn rounded(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.).min(h / 2.).max(0.);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.);
    cr.arc(x + w - r, y + h - r, r, 0., std::f64::consts::FRAC_PI_2);
    cr.arc(
        x + r,
        y + h - r,
        r,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(
        x + r,
        y + r,
        r,
        std::f64::consts::PI,
        1.5 * std::f64::consts::PI,
    );
    cr.close_path();
}

/// Canvas pixels per surface pixel: the zoom, or (`None`) what fits the
/// surface in about 560 × 480 px (the page's content is about 570 px wide).
fn scale(s: &Surface, zoom: Option<f64>) -> f64 {
    zoom.unwrap_or_else(|| {
        (560. / f64::from(s.width.max(1)))
            .min(480. / f64::from(s.height.max(1)))
            .min(2.)
    })
}

/// The scale the canvas currently draws `s` at.
fn shown_scale(s: &Surface) -> f64 {
    scale(s, EDITOR.with(|ed| ed.borrow().zoom))
}

/// A decoded image at the canvas size it was asked for.
type Picture = (i32, i32, Option<gtk::gdk_pixbuf::Pixbuf>);

thread_local! {
    /// The last image drawn per path, at the size it was drawn (redraws
    /// while dragging reuse it instead of decoding the file again).
    static PICTURES: RefCell<std::collections::HashMap<String, Picture>> =
        RefCell::default();
}

/// `path` scaled to cover `w` × `h` with its aspect ratio kept (centre it
/// and clip, as the generated `PreserveAspectCrop` shows it), or `None`
/// when it can't be read.
fn picture(path: &str, w: i32, h: i32) -> Option<gtk::gdk_pixbuf::Pixbuf> {
    if path.is_empty() || w < 1 || h < 1 {
        return None;
    }
    PICTURES.with(|p| {
        let mut cache = p.borrow_mut();
        if let Some((cw, ch, pic)) = cache.get(path) {
            if (*cw, *ch) == (w, h) {
                return pic.clone();
            }
        }
        let pic = gtk::gdk_pixbuf::Pixbuf::from_file(path)
            .ok()
            .and_then(|full| {
                let (cover_w, cover_h) = cover((full.width(), full.height()), (w, h));
                full.scale_simple(cover_w, cover_h, gtk::gdk_pixbuf::InterpType::Bilinear)
            });
        cache.insert(path.to_string(), (w, h, pic.clone()));
        pic
    })
}

/// The smallest size with `image`'s aspect ratio that covers `area`.
fn cover(image: (i32, i32), area: (i32, i32)) -> (i32, i32) {
    let (iw, ih) = (f64::from(image.0.max(1)), f64::from(image.1.max(1)));
    let f = (f64::from(area.0) / iw).max(f64::from(area.1) / ih);
    (
        ((iw * f).round() as i32).max(area.0),
        ((ih * f).round() as i32).max(area.1),
    )
}

fn set_source(cr: &cairo::Context, (r, g, b, a): (f64, f64, f64, f64)) {
    cr.set_source_rgba(r, g, b, a);
}

/// Draw `s` at scale `k` with tokens `t`; `selected` gets an outline and a
/// resize handle.
fn draw(cr: &cairo::Context, s: &Surface, t: &theme::Tokens, selected: Option<usize>, k: f64) {
    cr.scale(k, k);
    let (w, h) = (f64::from(s.width), f64::from(s.height));
    // A dark desktop behind it, like the wallpaper it will sit on.
    set_source(cr, (0.16, 0.17, 0.21, 1.));
    cr.rectangle(0., 0., w, h);
    let _ = cr.fill();
    if s.background {
        rounded(cr, 0., 0., w, h, f64::from(t.radius));
        set_source(cr, rgba(&t.background, t.opacity));
        let _ = cr.fill();
    }
    for (i, e) in s.elements.iter().enumerate() {
        draw_element(cr, e, t, k);
        if selected != Some(i) {
            continue;
        }
        let (x, y, ew, eh) = (
            f64::from(e.x),
            f64::from(e.y),
            f64::from(e.w),
            f64::from(e.h),
        );
        cr.set_line_width(1.5 / k);
        cr.set_source_rgba(0.35, 0.6, 1., 1.);
        cr.rectangle(x, y, ew, eh);
        let _ = cr.stroke();
        let hs = 8. / k;
        cr.rectangle(x + ew - hs, y + eh - hs, hs, hs);
        let _ = cr.fill();
        // The child being edited inside a group: a dashed outline.
        if let Some(c) = selected_child(i).and_then(|j| placed_children(e).into_iter().nth(j)) {
            cr.set_dash(&[3. / k, 2. / k], 0.);
            cr.rectangle(
                f64::from(c.x),
                f64::from(c.y),
                f64::from(c.w),
                f64::from(c.h),
            );
            let _ = cr.stroke();
            cr.set_dash(&[], 0.);
        }
    }
}

/// A group's children with their surface positions (others: none).
fn placed_children(e: &Element) -> Vec<Element> {
    let Kind::Group { children, .. } = &e.kind else {
        return vec![];
    };
    children
        .iter()
        .zip(canvas::group_layout(e))
        .map(|(c, (cx, cy))| Element {
            x: e.x + cx,
            y: e.y + cy,
            ..c.clone()
        })
        .collect()
}

/// Draw one element at its own position (scale `k` for hairlines).
fn draw_element(cr: &cairo::Context, e: &Element, t: &theme::Tokens, k: f64) {
    let (x, y, ew, eh) = (
        f64::from(e.x),
        f64::from(e.y),
        f64::from(e.w),
        f64::from(e.h),
    );
    let radius = f64::from(e.style.radius.unwrap_or(t.radius));
    if let Some(bg) = &e.style.background {
        if !matches!(e.kind, Kind::Shape { .. }) {
            rounded(cr, x, y, ew, eh, radius);
            set_source(cr, rgba(bg, 1.));
            let _ = cr.fill();
        }
    }
    let fg = rgba(e.style.color.as_deref().unwrap_or(&t.text), 1.);
    match &e.kind {
        Kind::Level { .. } => {
            rounded(cr, x, y, ew, eh, radius);
            set_source(cr, rgba(&t.muted, 0.35));
            let _ = cr.fill();
            rounded(cr, x, y, ew * 0.6, eh, radius);
            set_source(cr, rgba(e.style.color.as_deref().unwrap_or(&t.accent), 1.));
            let _ = cr.fill();
        }
        Kind::Shape { round } => {
            let r = if *round { ew.min(eh) / 2. } else { radius };
            rounded(cr, x, y, ew, eh, r);
            set_source(
                cr,
                rgba(e.style.background.as_deref().unwrap_or(&t.accent), 1.),
            );
            let _ = cr.fill();
        }
        Kind::Workspaces => {
            let cell = eh.max(8.);
            for n in 0..4 {
                let cx = x + f64::from(n) * (cell + 4.);
                if cx + cell > x + ew {
                    break;
                }
                rounded(cr, cx, y, cell, cell, radius.min(cell / 2.));
                if n == 0 {
                    set_source(cr, rgba(&t.accent, 1.));
                    let _ = cr.fill();
                } else {
                    set_source(cr, rgba(&t.muted, 0.25));
                    let _ = cr.fill();
                }
            }
        }
        Kind::Tray => {
            let d = eh.min(24.);
            for n in 0..3 {
                cr.arc(
                    x + d / 2. + f64::from(n) * (d + 6.),
                    y + eh / 2.,
                    d / 2.5,
                    0.,
                    2. * std::f64::consts::PI,
                );
                set_source(cr, rgba(&t.muted, 0.7));
                let _ = cr.fill();
            }
        }
        Kind::Image { path } => match picture(path, (ew * k) as i32, (eh * k) as i32) {
            // Painted at canvas resolution, so zoom stays sharp.
            Some(pixbuf) => {
                cr.save().ok();
                cr.rectangle(x, y, ew, eh);
                cr.clip();
                cr.translate(x, y);
                cr.scale(1. / k, 1. / k);
                let (pw, ph) = (f64::from(pixbuf.width()), f64::from(pixbuf.height()));
                cr.set_source_pixbuf(&pixbuf, (ew * k - pw) / 2., (eh * k - ph) / 2.);
                let _ = cr.paint();
                cr.restore().ok();
            }
            None => {
                cr.rectangle(x, y, ew, eh);
                set_source(cr, rgba(&t.muted, 0.3));
                let _ = cr.fill();
            }
        },
        Kind::Text { .. } => {}
        Kind::Group { .. } => {
            // A faint outline; the children draw themselves in place.
            cr.set_line_width(1. / k);
            cr.set_dash(&[4. / k, 3. / k], 0.);
            cr.rectangle(x, y, ew, eh);
            set_source(cr, rgba(&t.muted, 0.6));
            let _ = cr.stroke();
            cr.set_dash(&[], 0.);
            for c in placed_children(e) {
                draw_element(cr, &c, t, k);
            }
        }
    }
    let text = sample(&e.kind);
    if !text.is_empty() {
        let size = f64::from(e.style.font_size.unwrap_or(t.font_size).max(6));
        cr.select_font_face(
            &t.font,
            cairo::FontSlant::Normal,
            if e.style.bold || t.font_weight >= 600 {
                cairo::FontWeight::Bold
            } else {
                cairo::FontWeight::Normal
            },
        );
        cr.set_font_size(size);
        if let Ok(ext) = cr.text_extents(&text) {
            cr.save().ok();
            cr.rectangle(x, y, ew, eh);
            cr.clip();
            set_source(cr, fg);
            cr.move_to(
                x + (ew - ext.width()).max(0.) / 2. - ext.x_bearing(),
                y + (eh - ext.height()) / 2. - ext.y_bearing(),
            );
            let _ = cr.show_text(&text);
            cr.restore().ok();
        }
    }
}

/// The element under `(x, y)` (surface units), topmost first, and whether
/// the point is on its resize handle (10 canvas px at scale `k`).
fn hit(s: &Surface, x: f64, y: f64, k: f64, selected: Option<usize>) -> Option<(usize, bool)> {
    let handle = 10. / k;
    if let Some(i) = selected {
        if let Some(e) = s.elements.get(i) {
            let (ex, ey) = (f64::from(e.x + e.w as i32), f64::from(e.y + e.h as i32));
            if (x - ex).abs() <= handle && (y - ey).abs() <= handle {
                return Some((i, true));
            }
        }
    }
    s.elements.iter().enumerate().rev().find_map(|(i, e)| {
        let inside = x >= f64::from(e.x)
            && y >= f64::from(e.y)
            && x <= f64::from(e.x) + f64::from(e.w)
            && y <= f64::from(e.y) + f64::from(e.h);
        inside.then_some((i, false))
    })
}

fn snap(v: f64) -> i32 {
    ((v / 4.).round() * 4.) as i32
}

/// Lines a dragged element lines up with: the surface's edges and middle,
/// and the other elements' edges and middles (x lines, or y with `vertical`).
fn guides(s: &Surface, skip: usize, vertical: bool) -> Vec<f64> {
    let full = f64::from(if vertical { s.height } else { s.width });
    let mut lines = vec![0., full / 2., full];
    for (i, e) in s.elements.iter().enumerate() {
        if i != skip {
            let (at, len) = if vertical { (e.y, e.h) } else { (e.x, e.w) };
            let (at, len) = (f64::from(at), f64::from(len));
            lines.extend([at, at + len / 2., at + len]);
        }
    }
    lines
}

/// Where a span of length `len` starting at `start` goes: lined up with the
/// nearest guide that one of its edges or its middle comes within `reach`
/// of, else on the 4 px grid. With `len` 0 it places a single edge.
fn snap_to(start: f64, len: f64, lines: &[f64], reach: f64) -> i32 {
    let offsets: &[f64] = if len > 0. {
        &[0., len / 2., len]
    } else {
        &[0.]
    };
    lines
        .iter()
        .flat_map(|line| offsets.iter().map(move |o| line - o))
        .map(|at| (at, (at - start).abs()))
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or_else(|| snap(start), |(at, _)| at.round() as i32)
}

/// Move the selected element by `(dx, dy)` surface px, kept on the surface.
fn nudge(dx: i32, dy: i32) -> Option<(i32, i32)> {
    let mut moved = None;
    edit(|s, e| {
        let (sw, sh) = (s.width as i32, s.height as i32);
        if let Some(e) = e.and_then(|i| s.elements.get_mut(i)) {
            e.x = (e.x + dx).clamp(0, (sw - e.w as i32).max(0));
            e.y = (e.y + dy).clamp(0, (sh - e.h as i32).max(0));
            moved = Some((e.x, e.y));
        }
    });
    moved
}

/// A drag in progress: the element, whether it resizes, and its starting
/// x, y, width and height.
type Drag = (usize, bool, (i32, i32, u32, u32));

/// The canvas: draw, select, move and resize by dragging.
fn canvas_widget(host: &gtk::Box) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_widget_name("custom-canvas");
    area.set_halign(gtk::Align::Center);
    let size = |area: &gtk::DrawingArea| {
        let list = load();
        let s = EDITOR.with(|ed| ed.borrow().surface);
        if let Some(s) = list.get(s) {
            let k = shown_scale(s);
            area.set_content_width((f64::from(s.width) * k).ceil() as i32);
            area.set_content_height((f64::from(s.height) * k).ceil() as i32);
        }
    };
    size(&area);
    area.set_draw_func(|_, cr, _, _| {
        let list = load();
        let (s, e) = EDITOR.with(|ed| {
            let ed = ed.borrow();
            (ed.surface, ed.element)
        });
        if let Some(s) = list.get(s) {
            draw(cr, s, &theme::resolved("custom"), e, shown_scale(s));
        }
    });
    // Drag state: (element, resizing, its starting rectangle).
    let start: Rc<RefCell<Option<Drag>>> = Rc::default();
    let drag = gtk::GestureDrag::new();
    {
        let (start, host) = (start.clone(), host.downgrade());
        drag.connect_drag_begin(move |g, x, y| {
            let list = load();
            let (si, selected) = EDITOR.with(|ed| {
                let ed = ed.borrow();
                (ed.surface, ed.element)
            });
            let Some(s) = list.get(si) else { return };
            let k = shown_scale(s);
            let found = hit(s, x / k, y / k, k, selected);
            if let Some(w) = g.widget() {
                w.grab_focus();
            }
            // A click inside the selected group picks the child under it.
            let child = found
                .filter(|f| Some(f.0) == selected && !f.1)
                .and_then(|(i, _)| {
                    let (px, py) = (x / k, y / k);
                    placed_children(&s.elements[i])
                        .iter()
                        .position(|c| {
                            px >= f64::from(c.x)
                                && py >= f64::from(c.y)
                                && px <= f64::from(c.x) + f64::from(c.w)
                                && py <= f64::from(c.y) + f64::from(c.h)
                        })
                        .map(|j| (i, j))
                });
            let child_changed = child.is_some() && child != EDITOR.with(|ed| ed.borrow().child);
            let changed = found.map(|f| f.0) != selected || child_changed;
            EDITOR.with(|ed| {
                let mut ed = ed.borrow_mut();
                ed.element = found.map(|f| f.0);
                if found.map(|f| f.0) != selected || child.is_some() {
                    ed.child = child;
                }
                ed.focus = changed;
            });
            *start.borrow_mut() = found.map(|(i, resize)| {
                let e = &s.elements[i];
                // A group takes its children's size: no corner resizing.
                let resize = resize && !matches!(e.kind, Kind::Group { .. });
                (i, resize, (e.x, e.y, e.w, e.h))
            });
            if changed {
                // The element's rows change with the selection.
                if let Some(host) = host.upgrade() {
                    gtk::glib::idle_add_local_once(move || show(&host));
                }
            } else if let Some(w) = g.widget() {
                w.queue_draw();
            }
        });
    }
    {
        let start = start.clone();
        drag.connect_drag_update(move |g, dx, dy| {
            let Some((i, resize, (x, y, w, h))) = *start.borrow() else {
                return;
            };
            let mut list = load();
            let si = EDITOR.with(|ed| ed.borrow().surface);
            let Some(s) = list.get_mut(si) else { return };
            let k = shown_scale(s);
            let (sw, sh) = (s.width as i32, s.height as i32);
            // Edges line up within 6 canvas px, whatever the zoom.
            let reach = 6. / k;
            let (xs, ys) = (guides(s, i, false), guides(s, i, true));
            if let Some(e) = s.elements.get_mut(i) {
                if resize {
                    let right = snap_to(f64::from(x + w as i32) + dx / k, 0., &xs, reach);
                    let bottom = snap_to(f64::from(y + h as i32) + dy / k, 0., &ys, reach);
                    e.w = (right - e.x).clamp(4, (sw - e.x.max(0)).max(4)) as u32;
                    e.h = (bottom - e.y).clamp(4, (sh - e.y.max(0)).max(4)) as u32;
                } else {
                    e.x = snap_to(f64::from(x) + dx / k, f64::from(w), &xs, reach)
                        .clamp(0, (sw - e.w as i32).max(0));
                    e.y = snap_to(f64::from(y) + dy / k, f64::from(h), &ys, reach)
                        .clamp(0, (sh - e.h as i32).max(0));
                }
            }
            // Only the data changes while dragging; saved once at the end.
            theme::with(|c| canvas::store(&mut c.design.part("custom").options, &list));
            if let Some(w) = g.widget() {
                w.queue_draw();
            }
        });
    }
    {
        let host = host.downgrade();
        drag.connect_drag_end(move |_, dx, dy| {
            if start.borrow_mut().take().is_some() && (dx != 0. || dy != 0.) {
                store(&load());
                EDITOR.with(|ed| ed.borrow_mut().focus = true);
                if let Some(host) = host.upgrade() {
                    gtk::glib::idle_add_local_once(move || show(&host));
                }
            }
        });
    }
    area.add_controller(drag);
    // Arrow keys move the selected element 4 px (1 px with Shift).
    area.set_focusable(true);
    let keys = gtk::EventControllerKey::new();
    {
        let host = host.downgrade();
        keys.connect_key_pressed(move |c, key, _, state| {
            let step = if state.contains(gtk::gdk::ModifierType::SHIFT_MASK) {
                1
            } else {
                4
            };
            let (dx, dy) = match key {
                gtk::gdk::Key::Left => (-step, 0),
                gtk::gdk::Key::Right => (step, 0),
                gtk::gdk::Key::Up => (0, -step),
                gtk::gdk::Key::Down => (0, step),
                _ => return gtk::glib::Propagation::Proceed,
            };
            let Some((x, y)) = nudge(dx, dy) else {
                return gtk::glib::Propagation::Proceed;
            };
            if let Some(w) = c.widget() {
                w.queue_draw();
            }
            // The position rows follow without a rebuild, so focus stays.
            if let Some(host) = host.upgrade() {
                for (name, v) in [("custom-element-x", x), ("custom-element-y", y)] {
                    if let Some(row) =
                        find(&host, name).and_then(|w| w.downcast::<adw::SpinRow>().ok())
                    {
                        row.set_value(f64::from(v));
                    }
                }
            }
            gtk::glib::Propagation::Stop
        });
    }
    area.add_controller(keys);
    if EDITOR.with(|ed| std::mem::take(&mut ed.borrow_mut().focus)) {
        // The canvas had focus before this rebuild; give it back.
        let weak = area.downgrade();
        gtk::glib::idle_add_local_once(move || {
            if let Some(area) = weak.upgrade() {
                area.grab_focus();
            }
        });
    }
    area
}

/// Fit / 100 % / 200 % toggles; choosing one redraws the page at that zoom.
fn zoom_buttons(host: &gtk::Box) -> gtk::Box {
    let current = EDITOR.with(|ed| ed.borrow().zoom);
    let linked = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    linked.add_css_class("linked");
    linked.set_valign(gtk::Align::Center);
    let mut first: Option<gtk::ToggleButton> = None;
    for (label, name, zoom) in ZOOMS {
        let button = gtk::ToggleButton::with_label(label);
        button.set_widget_name(name);
        button.set_tooltip_text(Some(match zoom {
            None => "Fit the whole surface",
            Some(_) => "Draw at this size; scroll to see the rest",
        }));
        if let Some(first) = &first {
            button.set_group(Some(first));
        } else {
            first = Some(button.clone());
        }
        button.set_active(current == zoom);
        let h = host.downgrade();
        button.connect_toggled(move |b| {
            if !b.is_active() || EDITOR.with(|ed| ed.borrow().zoom) == zoom {
                return;
            }
            EDITOR.with(|ed| ed.borrow_mut().zoom = zoom);
            if let Some(host) = h.upgrade() {
                again(&host);
            }
        });
        linked.append(&button);
    }
    linked
}

/// Rebuild the page later (from handlers whose widgets the rebuild removes).
fn again(host: &gtk::Box) {
    let host = host.downgrade();
    gtk::glib::idle_add_local_once(move || {
        if let Some(host) = host.upgrade() {
            show(&host);
        }
    });
}

fn spin(title: &str, value: f64, range: (f64, f64), apply: impl Fn(f64) + 'static) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(range.0, range.1, 1.);
    row.set_title(title);
    row.set_value(value);
    row.set_update_policy(gtk::SpinButtonUpdatePolicy::Always);
    row.connect_value_notify(move |r| apply(r.value()));
    row
}

fn switch(title: &str, on: bool, apply: impl Fn(bool) + 'static) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder().title(title).active(on).build();
    row.connect_active_notify(move |r| apply(r.is_active()));
    row
}

fn combo(
    title: &str,
    items: &[&str],
    selected: usize,
    apply: impl Fn(usize) + 'static,
) -> adw::ComboRow {
    let row = adw::ComboRow::builder()
        .title(title)
        .model(&gtk::StringList::new(items))
        .selected(selected as u32)
        .build();
    row.connect_selected_notify(move |r| apply(r.selected() as usize));
    row
}

fn entry(title: &str, text: &str, apply: impl Fn(String) + 'static) -> adw::EntryRow {
    let row = adw::EntryRow::builder()
        .title(title)
        .text(text)
        .show_apply_button(true)
        .build();
    row.connect_apply(move |r| apply(r.text().to_string()));
    row
}

/// A colour that follows the theme until switched on.
fn colour_row(
    title: &str,
    value: Option<&str>,
    fallback: &str,
    apply: impl Fn(Option<String>) + 'static,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .subtitle(if value.is_some() {
            "Own colour"
        } else {
            "From theme"
        })
        .build();
    let start = theme::hex(value.unwrap_or(fallback))
        .and_then(|(h, _)| u32::from_str_radix(&h[1..], 16).ok())
        .unwrap_or(0x808080);
    let button = crate::controls::color_button(0xff00_0000 | start);
    button.set_valign(gtk::Align::Center);
    button.set_sensitive(value.is_some());
    let on = gtk::Switch::builder()
        .active(value.is_some())
        .valign(gtk::Align::Center)
        .build();
    row.add_suffix(&button);
    row.add_suffix(&on);
    let apply = Rc::new(apply);
    let hex = |b: &gtk::ColorDialogButton| {
        format!("#{:06x}", crate::controls::color_value(b) & 0xff_ffff)
    };
    {
        let (apply, button, row) = (apply.clone(), button.downgrade(), row.downgrade());
        on.connect_active_notify(move |s| {
            let Some(button) = button.upgrade() else {
                return;
            };
            button.set_sensitive(s.is_active());
            if let Some(row) = row.upgrade() {
                row.set_subtitle(if s.is_active() {
                    "Own colour"
                } else {
                    "From theme"
                });
            }
            apply(s.is_active().then(|| hex(&button)));
        });
    }
    {
        let on = on.downgrade();
        button.connect_rgba_notify(move |b| {
            if on.upgrade().is_some_and(|s| s.is_active()) {
                apply(Some(hex(b)));
            }
        });
    }
    row
}

const SOURCES: [&str; 13] = [
    "Fixed text",
    "Clock",
    "Active window title",
    "Battery",
    "Volume",
    "Brightness",
    "Network",
    "CPU use",
    "Memory use",
    "Command output",
    "Workspace name",
    "Submap (empty outside one)",
    "Media playing",
];

fn source_index(s: &Source) -> usize {
    match s {
        Source::Static { .. } => 0,
        Source::Clock { .. } => 1,
        Source::Window => 2,
        Source::Battery => 3,
        Source::Volume => 4,
        Source::Brightness => 5,
        Source::Network => 6,
        Source::Cpu => 7,
        Source::Memory => 8,
        Source::Command { .. } => 9,
        Source::Workspace => 10,
        Source::Submap => 11,
        Source::Media => 12,
    }
}

fn source_at(i: usize) -> Source {
    match i {
        1 => Source::Clock {
            format: "HH:mm".into(),
        },
        2 => Source::Window,
        3 => Source::Battery,
        4 => Source::Volume,
        5 => Source::Brightness,
        6 => Source::Network,
        7 => Source::Cpu,
        8 => Source::Memory,
        9 => Source::Command {
            command: "echo hello".into(),
            interval: 60,
        },
        10 => Source::Workspace,
        11 => Source::Submap,
        12 => Source::Media,
        _ => Source::Static {
            text: "Text".into(),
        },
    }
}

const LEVELS: [(Level, &str); 5] = [
    (Level::Battery, "Battery"),
    (Level::Volume, "Volume"),
    (Level::Brightness, "Brightness"),
    (Level::Cpu, "CPU use"),
    (Level::Memory, "Memory use"),
];

const ACTIONS: [&str; 9] = [
    "Nothing",
    "Hyprland dispatcher",
    "Run a command",
    "Mute or unmute",
    "Volume up",
    "Volume down",
    "Media play or pause",
    "Media next",
    "Media previous",
];

fn action_index(a: &Action) -> usize {
    match a {
        Action::None => 0,
        Action::Dispatch { .. } => 1,
        Action::Command { .. } => 2,
        Action::ToggleMute => 3,
        Action::VolumeUp => 4,
        Action::VolumeDown => 5,
        Action::MediaToggle => 6,
        Action::MediaNext => 7,
        Action::MediaPrevious => 8,
    }
}

fn action_at(i: usize) -> Action {
    match i {
        1 => Action::Dispatch {
            dispatcher: "workspace +1".into(),
            lua: String::new(),
        },
        2 => Action::Command {
            command: "notify-send Hello".into(),
        },
        3 => Action::ToggleMute,
        4 => Action::VolumeUp,
        5 => Action::VolumeDown,
        6 => Action::MediaToggle,
        7 => Action::MediaNext,
        8 => Action::MediaPrevious,
        _ => Action::None,
    }
}

/// Which action of an element a row edits.
#[derive(Clone, Copy)]
enum Slot {
    Click,
    Up,
    Down,
}

fn slot(e: &mut Element, which: Slot) -> &mut Action {
    match which {
        Slot::Click => &mut e.on_click,
        Slot::Up => &mut e.on_scroll_up,
        Slot::Down => &mut e.on_scroll_down,
    }
}

/// An action row: the kind, and the dispatcher or command when it takes one.
fn action_rows(
    group: &adw::PreferencesGroup,
    host: &gtk::Box,
    title: &str,
    action: &Action,
    which: Slot,
) {
    let h = host.downgrade();
    group.add(&combo(title, &ACTIONS, action_index(action), move |i| {
        edit_element(|e| {
            if action_index(slot(e, which)) != i {
                *slot(e, which) = action_at(i);
            }
        });
        if let Some(host) = h.upgrade() {
            again(&host);
        }
    }));
    let text = match action {
        Action::Dispatch { dispatcher, .. } => {
            Some(("Dispatcher and argument", dispatcher.clone()))
        }
        Action::Command { command } => Some(("Command", command.clone())),
        _ => None,
    };
    if let Some((label, value)) = text {
        group.add(&entry(&format!("{title}: {label}"), &value, move |v| {
            edit_element(|e| match slot(e, which) {
                Action::Dispatch { dispatcher, .. } => *dispatcher = v,
                Action::Command { command } => *command = v,
                _ => {}
            })
        }));
    }
    if let Action::Dispatch { dispatcher, lua } = action {
        // hyprland.lua configs take a Lua expression instead (Quickshell
        // picks the form that fits the running Hyprland).
        let auto = canvas::lua_dispatch(dispatcher);
        let shown = if lua.is_empty() {
            auto.clone().unwrap_or_default()
        } else {
            lua.clone()
        };
        let row = entry(&format!("{title}: Lua form"), &shown, move |v| {
            edit_element(|e| {
                if let Action::Dispatch { dispatcher, lua } = slot(e, which) {
                    // The automatic form keeps following the dispatcher line.
                    *lua = if canvas::lua_dispatch(dispatcher).as_deref() == Some(v.trim()) {
                        String::new()
                    } else {
                        v.trim().to_string()
                    };
                }
            })
        });
        row.set_widget_name("custom-action-lua");
        row.set_tooltip_text(Some(if auto.is_some() || !lua.is_empty() {
            "Used when your Hyprland config is hyprland.lua, e.g. hl.dsp.focus({ workspace = \"+1\" })"
        } else {
            "Needed when your Hyprland config is hyprland.lua (this dispatcher has no automatic \
             Lua form), e.g. hl.dsp.focus({ direction = \"left\" })"
        }));
        group.add(&row);
    }
}

/// A group's rows: direction and spacing into `group`; its contents
/// (select, move, remove, add) as the returned group.
fn group_rows(
    group: &adw::PreferencesGroup,
    host: &gtk::Box,
    s: &Surface,
    i: usize,
    vertical: bool,
    spacing: u32,
    children: &[Element],
) -> adw::PreferencesGroup {
    let h = host.downgrade();
    let reload = move || {
        if let Some(host) = h.upgrade() {
            again(&host);
        }
    };
    let r = reload.clone();
    group.add(&combo(
        "Direction",
        &["Side by side", "Stacked"],
        usize::from(vertical),
        move |v| {
            edit_element(|e| {
                if let Kind::Group { vertical, .. } = &mut e.kind {
                    *vertical = v == 1;
                }
            });
            r();
        },
    ));
    let r = reload.clone();
    let gap = spin("Spacing", f64::from(spacing), (0., 200.), move |v| {
        edit_element(|e| {
            if let Kind::Group { spacing, .. } = &mut e.kind {
                *spacing = v as u32;
            }
        });
        r();
    });
    group.add(&gap);
    let contents = adw::PreferencesGroup::builder()
        .title("Contents")
        .description("In order; click one to edit it.")
        .build();
    contents.set_widget_name("custom-group-contents");
    let r = reload.clone();
    let change: Rc<dyn Fn(u8, usize)> = Rc::new(move |op, j| {
        edit_element(|e| {
            if let Kind::Group { children, .. } = &mut e.kind {
                let n = children.len();
                match op {
                    1 if j > 0 && j < n => children.swap(j, j - 1),
                    2 if j + 1 < n => children.swap(j, j + 1),
                    3 if j < n => children.insert(j + 1, children[j].clone()),
                    4 if j < n => {
                        children.remove(j);
                    }
                    _ => {}
                }
            }
        });
        r();
    });
    for (j, c) in children.iter().enumerate() {
        let row = adw::ActionRow::builder()
            .title(kind_label(&c.kind))
            .subtitle(gtk::glib::markup_escape_text(&format!(
                "{} · {} × {}",
                sample(&c.kind),
                c.w,
                c.h
            )))
            .activatable(true)
            .build();
        row.set_widget_name(&format!("custom-group-child-{j}"));
        crate::controls::row_buttons(
            &row,
            false,
            (j, children.len()),
            "Move up",
            [1, 2, 3, 4],
            &change,
        );
        let r = reload.clone();
        row.connect_activated(move |_| {
            EDITOR.with(|ed| ed.borrow_mut().child = Some((i, j)));
            r();
        });
        contents.add(&row);
    }
    // Everything but another group can go in.
    let kinds: Vec<&str> = ADD
        .iter()
        .copied()
        .filter(|k| !k.contains("group"))
        .collect();
    let add = combo("Add to the Group", &kinds, 0, |_| {});
    add.set_widget_name("custom-group-add");
    let pick = gtk::Button::with_label("Add");
    pick.set_valign(gtk::Align::Center);
    {
        let (add, s) = (add.downgrade(), s.clone());
        pick.connect_clicked(move |_| {
            let Some(add) = add.upgrade() else { return };
            let child = new_element(add.selected() as usize, &s);
            edit_element(|e| {
                if let Kind::Group { children, .. } = &mut e.kind {
                    children.push(child);
                }
            });
            reload();
        });
    }
    add.add_suffix(&pick);
    contents.add(&add);
    contents
}

/// The rows for the selected element.
fn element_group(page: &adw::PreferencesPage, host: &gtk::Box, s: &Surface, i: usize) {
    let top = &s.elements[i];
    let e = match (selected_child(i), &top.kind) {
        (Some(j), Kind::Group { children, .. }) => children.get(j).unwrap_or(top),
        _ => top,
    };
    let in_group = !std::ptr::eq(e, top);
    let is_group = matches!(e.kind, Kind::Group { .. });
    let mut contents = None;
    let group = adw::PreferencesGroup::builder()
        .title(if in_group {
            "Element in the Group"
        } else {
            "Element"
        })
        .description(if in_group {
            "The group places it; its width and height still count."
        } else if is_group {
            "Its elements sit side by side (or stacked); it takes their size. Click one on \
             the canvas, or in Contents, to edit it."
        } else {
            "Drag it on the canvas to move it (edges line up with the others), drag its \
             corner square to resize it, or use the arrow keys (Shift: 1 px)."
        })
        .build();
    group.set_widget_name("custom-element");
    if in_group {
        let back = gtk::Button::with_label("Back to the Group");
        back.set_widget_name("custom-group-back");
        back.set_valign(gtk::Align::Center);
        let h = host.downgrade();
        back.connect_clicked(move |_| {
            EDITOR.with(|ed| ed.borrow_mut().child = None);
            if let Some(host) = h.upgrade() {
                again(&host);
            }
        });
        group.set_header_suffix(Some(&back));
    }
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    for (icon, tip, op) in [
        ("go-up-symbolic", "Bring forward", 0u8),
        ("go-down-symbolic", "Send backward", 1),
        ("edit-copy-symbolic", "Duplicate", 2),
        ("user-trash-symbolic", "Remove", 3),
    ] {
        let b = crate::controls::icon(icon, tip, true);
        let h = host.downgrade();
        b.connect_clicked(move |_| {
            let mut next = Some(i);
            edit(|s, _| {
                let n = s.elements.len();
                match op {
                    0 if i + 1 < n => {
                        s.elements.swap(i, i + 1);
                        next = Some(i + 1);
                    }
                    1 if i > 0 => {
                        s.elements.swap(i, i - 1);
                        next = Some(i - 1);
                    }
                    2 => {
                        let mut copy = s.elements[i].clone();
                        copy.x += 8;
                        copy.y += 8;
                        s.elements.push(copy);
                        next = Some(n);
                    }
                    3 => {
                        s.elements.remove(i);
                        next = None;
                    }
                    _ => {}
                }
            });
            EDITOR.with(|ed| {
                let mut ed = ed.borrow_mut();
                ed.element = next;
                ed.child = None;
            });
            if let Some(host) = h.upgrade() {
                again(&host);
            }
        });
        buttons.append(&b);
    }
    if !in_group {
        group.set_header_suffix(Some(&buttons));
    }
    let h = host.downgrade();
    let reload = move || {
        if let Some(host) = h.upgrade() {
            again(&host);
        }
    };
    match &e.kind {
        Kind::Text { source } => {
            let r = reload.clone();
            group.add(&combo("Shows", &SOURCES, source_index(source), move |i| {
                edit_element(|e| {
                    if let Kind::Text { source } = &mut e.kind {
                        if source_index(source) != i {
                            *source = source_at(i);
                        }
                    }
                });
                r();
            }));
            match source {
                Source::Static { text } => group.add(&entry("Text", text, |v| {
                    edit_element(|e| {
                        e.kind = Kind::Text {
                            source: Source::Static { text: v },
                        }
                    })
                })),
                Source::Clock { format } => {
                    let row = entry("Time format (Qt: HH:mm, ddd d MMM)", format, |v| {
                        edit_element(|e| {
                            e.kind = Kind::Text {
                                source: Source::Clock { format: v },
                            }
                        })
                    });
                    group.add(&row);
                }
                Source::Command { command, interval } => {
                    let interval = *interval;
                    group.add(&entry("Command", command, move |v| {
                        edit_element(|e| {
                            e.kind = Kind::Text {
                                source: Source::Command {
                                    command: v,
                                    interval,
                                },
                            }
                        })
                    }));
                    let row = spin(
                        "Run again every (seconds, 0 = once)",
                        f64::from(interval),
                        (0., 86400.),
                        |v| {
                            edit_element(|e| {
                                if let Kind::Text {
                                    source: Source::Command { interval, .. },
                                } = &mut e.kind
                                {
                                    *interval = v as u32;
                                }
                            })
                        },
                    );
                    row.set_subtitle(
                        "Each run starts a shell; keep it as long as the value allows.",
                    );
                    group.add(&row);
                }
                _ => {}
            }
        }
        Kind::Level { level } => {
            let at = LEVELS.iter().position(|(l, _)| l == level).unwrap_or(0);
            let names: Vec<&str> = LEVELS.iter().map(|(_, n)| *n).collect();
            group.add(&combo("Shows", &names, at, |i| {
                edit_element(|e| e.kind = Kind::Level { level: LEVELS[i].0 })
            }));
        }
        Kind::Image { path } => {
            let row = entry("Image file", path, |v| {
                edit_element(|e| e.kind = Kind::Image { path: v })
            });
            row.set_widget_name("custom-image-path");
            let choose = gtk::Button::with_label("Choose…");
            choose.set_valign(gtk::Align::Center);
            let r = reload.clone();
            choose.connect_clicked(move |b| {
                let filter = gtk::FileFilter::new();
                filter.set_name(Some("Images"));
                filter.add_pixbuf_formats();
                let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
                filters.append(&filter);
                let dialog = gtk::FileDialog::builder()
                    .title("Choose an Image")
                    .filters(&filters)
                    .build();
                let r = r.clone();
                dialog.open(
                    b.root().and_downcast::<gtk::Window>().as_ref(),
                    gtk::gio::Cancellable::NONE,
                    move |picked| {
                        let Some(path) = picked.ok().and_then(|f| f.path()) else {
                            return;
                        };
                        let path = path.display().to_string();
                        edit_element(|e| e.kind = Kind::Image { path });
                        r();
                    },
                );
            });
            row.add_suffix(&choose);
            group.add(&row);
        }
        Kind::Shape { round } => group.add(&switch("Round", *round, |v| {
            edit_element(|e| e.kind = Kind::Shape { round: v })
        })),
        Kind::Workspaces | Kind::Tray => {}
        Kind::Group {
            vertical,
            spacing,
            children,
        } => {
            contents = Some(group_rows(
                &group, host, s, i, *vertical, *spacing, children,
            ))
        }
    }
    let h = host.downgrade();
    let draw_later = move || {
        if let Some(host) = h.upgrade() {
            if let Some(area) = find(&host, "custom-canvas") {
                area.queue_draw();
            }
        }
    };
    for (title, value, max, which) in [
        ("X", e.x, s.width, 0u8),
        ("Y", e.y, s.height, 1),
        ("Width", e.w as i32, s.width, 2),
        ("Height", e.h as i32, s.height, 3),
    ] {
        // The group places its children and takes their size.
        if (in_group && which < 2) || (is_group && which >= 2) {
            continue;
        }
        let d = draw_later.clone();
        let row = spin(title, f64::from(value), (0., f64::from(max)), move |v| {
            edit_element(|e| match which {
                0 => e.x = v as i32,
                1 => e.y = v as i32,
                2 => e.w = (v as u32).max(4),
                _ => e.h = (v as u32).max(4),
            });
            d();
        });
        row.set_widget_name(&format!("custom-element-{}", title.to_lowercase()));
        group.add(&row);
    }
    if s.span && s.place.edge() && !in_group {
        let row = combo(
            "Keeps its distance to",
            if s.place.vertical() {
                &["The top", "The middle", "The bottom"]
            } else {
                &["The left end", "The middle", "The right end"]
            },
            match e.align {
                Align::Start => 0,
                Align::Center => 1,
                Align::End => 2,
            },
            |i| {
                edit_element(|e| {
                    e.align = [Align::Start, Align::Center, Align::End][i.min(2)];
                })
            },
        );
        row.set_subtitle(
            "The surface stretches with the screen; the element stays this far from that side.",
        );
        group.add(&row);
    }
    page.add(&group);
    if let Some(contents) = &contents {
        page.add(contents);
    }
    let look = adw::PreferencesGroup::builder().title("Look").build();
    let t = theme::resolved("custom");
    let d = draw_later.clone();
    look.add(&colour_row(
        "Text or fill colour",
        e.style.color.as_deref(),
        &t.text,
        move |c| {
            edit_element(|e| e.style.color = c);
            d();
        },
    ));
    let d = draw_later.clone();
    look.add(&colour_row(
        "Background",
        e.style.background.as_deref(),
        &t.surface,
        move |c| {
            edit_element(|e| e.style.background = c);
            d();
        },
    ));
    let d = draw_later.clone();
    let size = spin(
        "Font size (0 = theme)",
        f64::from(e.style.font_size.unwrap_or(0)),
        (0., 200.),
        move |v| {
            edit_element(|e| e.style.font_size = (v >= 1.).then_some(v as u32));
            d();
        },
    );
    look.add(&size);
    let d = draw_later.clone();
    look.add(&switch("Bold", e.style.bold, move |v| {
        edit_element(|e| e.style.bold = v);
        d();
    }));
    let d = draw_later;
    look.add(&spin(
        "Corner radius (0 = theme)",
        f64::from(e.style.radius.unwrap_or(0)),
        (0., 200.),
        move |v| {
            edit_element(|e| e.style.radius = (v >= 1.).then_some(v as u32));
            d();
        },
    ));
    page.add(&look);
    let actions = adw::PreferencesGroup::builder()
        .title("When Clicked or Scrolled")
        .build();
    action_rows(&actions, host, "Click", &e.on_click, Slot::Click);
    action_rows(&actions, host, "Scroll up", &e.on_scroll_up, Slot::Up);
    action_rows(&actions, host, "Scroll down", &e.on_scroll_down, Slot::Down);
    page.add(&actions);
}

/// The first descendant of `root` named `name`.
fn find(root: &impl IsA<gtk::Widget>, name: &str) -> Option<gtk::Widget> {
    let mut stack = vec![root.clone().upcast::<gtk::Widget>()];
    while let Some(w) = stack.pop() {
        if w.widget_name() == name {
            return Some(w);
        }
        let mut child = w.first_child();
        while let Some(c) = child {
            stack.push(c.clone());
            child = c.next_sibling();
        }
    }
    None
}

const PLACES: [&str; 9] = [
    "Top edge",
    "Bottom edge",
    "Left edge",
    "Right edge",
    "Top left corner",
    "Top right corner",
    "Bottom left corner",
    "Bottom right corner",
    "Centre of the screen",
];

/// The rows for the selected surface.
fn surface_group(page: &adw::PreferencesPage, host: &gtk::Box, s: &Surface) {
    let group = adw::PreferencesGroup::builder().title("Surface").build();
    group.set_widget_name("custom-surface");
    let reload = {
        let h = host.downgrade();
        move || {
            if let Some(host) = h.upgrade() {
                again(&host);
            }
        }
    };
    let r = reload.clone();
    group.add(&entry("Name", &s.name, move |v| {
        edit(|s, _| s.name = v);
        r();
    }));
    let at = Place::ALL
        .iter()
        .position(|(p, _)| *p == s.place)
        .unwrap_or(0);
    let r = reload.clone();
    group.add(&combo("Where", &PLACES, at, move |i| {
        edit(|s, _| s.place = Place::ALL[i.min(8)].0);
        r();
    }));
    if s.place.edge() {
        let r = reload.clone();
        group.add(&switch("Stretch along the edge", s.span, move |v| {
            edit(|s, _| s.span = v);
            r();
        }));
        group.add(&switch("Keep windows out of its area", s.reserve, |v| {
            edit(|s, _| s.reserve = v)
        }));
    }
    for (title, value, which) in [("Width", s.width, 0u8), ("Height", s.height, 1)] {
        let r = reload.clone();
        let row = spin(title, f64::from(value), (16., 7680.), move |v| {
            edit(|s, _| {
                if which == 0 {
                    s.width = v as u32;
                } else {
                    s.height = v as u32;
                }
            });
            r();
        });
        if s.span && s.place.edge() && (which == 0) != s.place.vertical() {
            row.set_subtitle("The designed length; the surface stretches to the screen.");
        }
        group.add(&row);
    }
    group.add(&spin(
        "Distance from the screen edge",
        f64::from(s.margin),
        (0., 400.),
        |v| edit(|s, _| s.margin = v as u32),
    ));
    let layer = match s.layer {
        Layer::Top => 0,
        Layer::Bottom => 1,
        Layer::Overlay => 2,
    };
    group.add(&combo(
        "Layer",
        &[
            "Above windows",
            "Below windows (desktop widget)",
            "Above everything",
        ],
        layer,
        |i| edit(|s, _| s.layer = [Layer::Top, Layer::Bottom, Layer::Overlay][i.min(2)]),
    ));
    const SHOWS: [Show; 3] = [Show::Always, Show::OnVolume, Show::OnBrightness];
    let r = reload.clone();
    let shows = combo(
        "Shows",
        &[
            "Always",
            "For a moment when the volume changes",
            "For a moment when the brightness changes",
        ],
        SHOWS.iter().position(|x| *x == s.show).unwrap_or(0),
        move |i| {
            edit(|s, _| s.show = SHOWS[i.min(2)]);
            r();
        },
    );
    shows.set_widget_name("custom-surface-shows");
    group.add(&shows);
    if s.show != Show::Always {
        group.add(&spin(
            "Hides after (milliseconds)",
            f64::from(s.hide_after),
            (100., 10000.),
            |v| edit(|s, _| s.hide_after = v as u32),
        ));
    }
    let r = reload;
    group.add(&switch(
        "Theme background behind it",
        s.background,
        move |v| {
            edit(|s, _| s.background = v);
            r();
        },
    ));
    page.add(&group);
}

/// Elements the Add Element row offers, with their starting size.
fn new_element(i: usize, s: &Surface) -> Element {
    let h = s.height.clamp(16, 36);
    let (kind, w, eh) = match i {
        1 => (
            Kind::Text {
                source: Source::Clock {
                    format: "HH:mm".into(),
                },
            },
            80,
            h,
        ),
        2 => (Kind::Workspaces, 160, h.min(28)),
        3 => (
            Kind::Text {
                source: Source::Window,
            },
            300,
            h,
        ),
        4 => (
            Kind::Text {
                source: Source::Volume,
            },
            64,
            h,
        ),
        5 => (
            Kind::Level {
                level: Level::Volume,
            },
            120,
            8,
        ),
        6 => (Kind::Tray, 100, h.min(28)),
        7 => (
            Kind::Image {
                path: String::new(),
            },
            64,
            64.min(s.height),
        ),
        8 => (Kind::Shape { round: false }, 48, 48.min(s.height)),
        10 | 11 => {
            let word = |t: &str| {
                Element::new(
                    Kind::Text {
                        source: Source::Static { text: t.into() },
                    },
                    0,
                    0,
                    60,
                    h,
                )
            };
            let mut g = Element::new(
                Kind::Group {
                    vertical: i == 11,
                    spacing: 8,
                    children: vec![word("One"), word("Two")],
                },
                0,
                0,
                0,
                0,
            );
            canvas::fit_group(&mut g);
            (g.kind, g.w, g.h.min(s.height))
        }
        9 => (
            Kind::Text {
                source: Source::Command {
                    command: "echo hello".into(),
                    interval: 60,
                },
            },
            120,
            h,
        ),
        _ => (
            Kind::Text {
                source: Source::Static {
                    text: "Text".into(),
                },
            },
            100,
            h,
        ),
    };
    let w = w.min(s.width);
    Element::new(
        kind,
        ((s.width - w) / 2) as i32,
        ((s.height - eh) / 2) as i32,
        w,
        eh,
    )
}

const ADD: [&str; 12] = [
    "Text",
    "Clock",
    "Workspaces",
    "Window title",
    "Volume",
    "Level bar",
    "Tray icons",
    "Image",
    "Shape",
    "Command output",
    "Row group",
    "Column group",
];

/// Try, Apply and start-up for the whole design (one Quickshell process).
fn run_group(page: &adw::PreferencesPage, host: &gtk::Box) {
    let group = adw::PreferencesGroup::builder()
        .title("Run It")
        .description("All your custom surfaces run as one Quickshell process, next to your bar.")
        .build();
    let installed = super::tools::installed(&super::tools::QUICKSHELL);
    let trying = run::trial_running(TRIAL);
    let try_row = adw::ActionRow::builder()
        .title(if trying {
            "Trying on your desktop"
        } else {
            "Try on your desktop"
        })
        .subtitle(if installed {
            trial_memory()
                .unwrap_or_else(|| "Runs a temporary copy; edits follow while it runs.".into())
        } else {
            "Install Quickshell to try it".into()
        })
        .build();
    try_row.set_widget_name("custom-try");
    if trying {
        // The readout follows the running trial every 2 s while shown.
        let row = try_row.downgrade();
        gtk::glib::timeout_add_local(std::time::Duration::from_secs(2), move || {
            match (row.upgrade(), trial_memory()) {
                (Some(row), Some(text)) => {
                    row.set_subtitle(&text);
                    gtk::glib::ControlFlow::Continue
                }
                _ => gtk::glib::ControlFlow::Break,
            }
        });
    }
    let button = gtk::Button::with_label(if trying { "Stop" } else { "Try" });
    button.set_valign(gtk::Align::Center);
    button.set_sensitive(installed);
    try_row.add_suffix(&button);
    {
        let h = host.downgrade();
        button.connect_clicked(move |b| {
            let result = if run::trial_running(TRIAL) {
                run::stop_trial(TRIAL);
                Ok(())
            } else {
                write_trial()
                    .and_then(|dir| run::start_side_trial(TRIAL, "quickshell", &["-p".into(), dir]))
            };
            if let Err(e) = result {
                super::toast(b, &e);
            }
            if let Some(host) = h.upgrade() {
                again(&host);
            }
        });
    }
    group.add(&try_row);
    let joined = super::bar_page::joined_dir();
    let apply = adw::ActionRow::builder()
        .title("Apply")
        .name("custom-apply")
        .subtitle(match &joined {
            Some(bar) => format!(
                "{} (runs inside your Quickshell bar: one process)",
                bar.join(canvas::COMPONENT_FILE).display()
            ),
            None if super::bar_page::applied_quickshell() => format!(
                "{} (its own process; apply your Quickshell bar once more to run both as one)",
                config_dir()
                    .map(|d| d.join("shell.qml").display().to_string())
                    .unwrap_or_default()
            ),
            None => config_dir()
                .map(|d| d.join("shell.qml").display().to_string())
                .unwrap_or_default(),
        })
        .build();
    let apply_button = gtk::Button::with_label("Apply");
    apply_button.add_css_class("suggested-action");
    apply_button.set_valign(gtk::Align::Center);
    apply_button.set_sensitive(installed);
    apply.add_suffix(&apply_button);
    apply_button.connect_clicked(|b| match apply_now() {
        Ok(text) => {
            super::toast(b, &text);
        }
        Err(e) => {
            super::toast(b, &e);
        }
    });
    group.add(&apply);
    if joined.is_some() {
        // Your bar's start line starts these too.
        page.add(&group);
        group.add(&qml_row(component().unwrap_or_default()));
        return;
    }
    let start = adw::ActionRow::builder()
        .title("Start it with Hyprland")
        .subtitle("Adds the command to the Hyprland draft's startup entries.")
        .build();
    let add = gtk::Button::with_label("Add");
    add.set_valign(gtk::Align::Center);
    add.connect_clicked(|b| {
        let Some(dir) = config_dir() else { return };
        let text = match super::add_start_command(&format!("quickshell -p {}", dir.display())) {
            Ok(()) => "Added to the Hyprland draft".to_string(),
            Err(e) => e,
        };
        super::toast(b, &text);
    });
    start.add_suffix(&add);
    group.add(&start);
    group.add(&qml_row(qml()));
    page.add(&group);
}

/// The generated QML (`text`), read-only.
fn qml_row(text: String) -> adw::ExpanderRow {
    let code = adw::ExpanderRow::builder()
        .title("Generated QML")
        .subtitle("What Apply writes")
        .build();
    let view = gtk::TextView::builder()
        .editable(false)
        .monospace(true)
        .wrap_mode(gtk::WrapMode::None)
        .build();
    view.buffer().set_text(&text);
    code.add_row(
        &gtk::ScrolledWindow::builder()
            .child(&view)
            .min_content_height(240)
            .build(),
    );
    code
}

/// The running trial's memory (also kept in the design file) and CPU, as text.
fn trial_memory() -> Option<String> {
    let mb = (run::trial_rss_kb(TRIAL)? + 512) / 1024;
    super::theme_page::remember("custom", "quickshell", mb);
    // CPU needs two samples, so the first readout shows memory only.
    Some(match run::trial_cpu_percent(TRIAL) {
        Some(cpu) => format!("Trial uses {mb} MB of memory and {cpu:.1} % CPU"),
        None => format!("Trial uses {mb} MB of memory"),
    })
}

/// Write the trial copy; return its folder.
fn write_trial() -> Result<String, String> {
    let dir = run::trial_dir(TRIAL)?;
    std::fs::write(dir.join("shell.qml"), qml()).map_err(|e| e.to_string())?;
    Ok(dir.display().to_string())
}

/// Write the applied config (backup first) and restart only its instance.
fn apply_now() -> Result<String, String> {
    if let Some(bar) = super::bar_page::joined_dir() {
        // The bar's process loads the surfaces: write them there, restart it,
        // and end a separate instance from before.
        let path = bar.join(canvas::COMPONENT_FILE);
        let origin = hyprland_editor_core::storage::read_source(&path)
            .ok()
            .map(|c| c.identity);
        let text = component().ok_or("Add a surface first")?;
        let written = run::write_config(&path, origin.as_ref(), &text)?;
        run::stop_trial(TRIAL);
        // A separate instance applied before: stop it, and say that a start
        // line for it would now show the surfaces twice.
        let earlier = config_dir().filter(|own| own.join("shell.qml").exists());
        if let Some(own) = &earlier {
            run::stop_matching("quickshell", &own.display().to_string());
        }
        let bar = bar.display().to_string();
        run::restart_matching("quickshell", &bar, &["-p".into(), bar.clone()])?;
        let mut text = "Applied with your bar (one Quickshell process)".to_string();
        if let Some(b) = written.backup {
            text.push_str(&format!(
                "; the old file is kept as {}",
                crate::presentation::tilde(&b.display().to_string())
            ));
        }
        if let Some(own) = earlier {
            text.push_str(&format!(
                ". Remove any start line for {} from your Hyprland config",
                own.display()
            ));
        }
        return Ok(text);
    }
    let dir = config_dir().ok_or("No configuration folder (HOME is unset)")?;
    let path = dir.join("shell.qml");
    let origin = hyprland_editor_core::storage::read_source(&path)
        .ok()
        .map(|c| c.identity);
    let written = run::write_config(&path, origin.as_ref(), &qml())?;
    run::stop_trial(TRIAL);
    let dir = dir.display().to_string();
    run::restart_matching("quickshell", &dir, &["-p".into(), dir.clone()])?;
    Ok(match written.backup {
        Some(b) => format!(
            "Applied; the old file is kept as {}",
            crate::presentation::tilde(&b.display().to_string())
        ),
        None => "Applied".into(),
    })
}

/// Fill `host` with the Custom page.
pub(crate) fn show(host: &gtk::Box) {
    while let Some(child) = host.first_child() {
        host.remove(&child);
    }
    let list = load();
    let (si, ei) = EDITOR.with(|ed| {
        let mut ed = ed.borrow_mut();
        if ed.surface >= list.len() {
            ed.surface = list.len().saturating_sub(1);
        }
        let n = list.get(ed.surface).map_or(0, |s| s.elements.len());
        if ed.element.is_some_and(|e| e >= n) {
            ed.element = None;
        }
        (ed.surface, ed.element)
    });
    // A running trial follows every rebuild (Quickshell reloads on change).
    if run::trial_running(TRIAL) {
        let _ = write_trial();
    }
    let page = adw::PreferencesPage::new();
    page.set_widget_name("desktop-custom");
    page.set_vexpand(true);
    if let Some(section) = super::section("custom") {
        page.add(&super::tools_group(section));
    }
    let surfaces = adw::PreferencesGroup::builder()
        .title("Your Surfaces")
        .description("Bars, side panels and desktop widgets you lay out yourself.")
        .build();
    surfaces.set_widget_name("custom-surfaces");
    let change: Rc<dyn Fn(u8, usize)> = {
        let h = host.downgrade();
        Rc::new(move |op, i| {
            let mut list = load();
            let n = list.len();
            let next = match op {
                1 if i > 0 && i < n => {
                    list.swap(i, i - 1);
                    i - 1
                }
                2 if i + 1 < n => {
                    list.swap(i, i + 1);
                    i + 1
                }
                3 if i < n => {
                    let mut copy = list[i].clone();
                    copy.name = format!("{} (copy)", copy.name);
                    list.insert(i + 1, copy);
                    i + 1
                }
                4 if i < n => {
                    list.remove(i);
                    i.saturating_sub(1)
                }
                _ => return,
            };
            store(&list);
            select_surface(next);
            if let Some(host) = h.upgrade() {
                again(&host);
            }
        })
    };
    for (i, s) in list.iter().enumerate() {
        let row = adw::ActionRow::builder()
            .title(gtk::glib::markup_escape_text(&s.name))
            .subtitle(format!(
                "{} · {} × {} · {} elements",
                PLACES[Place::ALL
                    .iter()
                    .position(|(p, _)| *p == s.place)
                    .unwrap_or(0)],
                s.width,
                s.height,
                s.elements.len()
            ))
            .activatable(true)
            .build();
        row.set_widget_name(&format!("custom-surface-row-{i}"));
        crate::controls::row_buttons(
            &row,
            i == si,
            (i, list.len()),
            "Move up",
            [1, 2, 3, 4],
            &change,
        );
        let h = host.downgrade();
        row.connect_activated(move |_| {
            select_surface(i);
            if let Some(host) = h.upgrade() {
                again(&host);
            }
        });
        surfaces.add(&row);
    }
    for (kind, title, name) in [
        ("bar", "Add Bar", "custom-add-bar"),
        ("panel", "Add Side Panel", "custom-add-panel"),
        ("widget", "Add Desktop Widget", "custom-add-widget"),
        ("osd", "Add Volume Popup", "custom-add-osd"),
    ] {
        let add = crate::controls::add_row(title, name);
        let h = host.downgrade();
        add.connect_activated(move |_| {
            let mut list = load();
            list.push(canvas::starter(kind));
            store(&list);
            select_surface(list.len() - 1);
            if let Some(host) = h.upgrade() {
                again(&host);
            }
        });
        surfaces.add(&add);
    }
    page.add(&surfaces);
    if let Some(s) = list.get(si) {
        let canvas_group = adw::PreferencesGroup::builder()
            .title(gtk::glib::markup_escape_text(&s.name))
            .description("Click an element to edit it. Positions snap to 4 px.")
            .build();
        canvas_group.set_header_suffix(Some(&zoom_buttons(host)));
        // Zoomed surfaces wider or taller than the page scroll inside it.
        let frame = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            // A vertical scrollbar's minimum length would pad short bars.
            .vscrollbar_policy(if f64::from(s.height) * shown_scale(s) > 520. {
                gtk::PolicyType::Automatic
            } else {
                gtk::PolicyType::Never
            })
            .propagate_natural_width(true)
            .propagate_natural_height(true)
            .max_content_height(520)
            .margin_top(6)
            .margin_bottom(6)
            .child(&canvas_widget(host))
            .build();
        frame.set_widget_name("custom-canvas-scroll");
        canvas_group.add(&frame);
        page.add(&canvas_group);
        let add_group = adw::PreferencesGroup::new();
        let h = host.downgrade();
        let add = combo("Add Element", &ADD, 0, |_| {});
        add.set_widget_name("custom-add-element");
        let pick = gtk::Button::with_label("Add");
        pick.set_valign(gtk::Align::Center);
        {
            let add = add.downgrade();
            pick.connect_clicked(move |_| {
                let Some(add) = add.upgrade() else { return };
                let i = add.selected() as usize;
                let mut index = None;
                edit(|s, _| {
                    s.elements.push(new_element(i, s));
                    index = Some(s.elements.len() - 1);
                });
                EDITOR.with(|ed| {
                    let mut ed = ed.borrow_mut();
                    ed.element = index;
                    ed.child = None;
                });
                if let Some(host) = h.upgrade() {
                    again(&host);
                }
            });
        }
        add.add_suffix(&pick);
        add_group.add(&add);
        page.add(&add_group);
        if let Some(e) = ei {
            element_group(&page, host, s, e);
        }
        surface_group(&page, host, s);
        run_group(&page, host);
    }
    host.append(&page);
}

/// The page adds surfaces and elements, keeps them in the design, and writes
/// them as QML (GUI smoke test).
#[cfg(test)]
pub(crate) fn test_page(parent: &adw::ApplicationWindow) {
    let settle = || {
        for _ in 0..10 {
            let c = gtk::glib::MainContext::default();
            while c.pending() {
                c.iteration(false);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let window = adw::Window::builder()
        .transient_for(parent)
        .default_width(760)
        .default_height(1000)
        .content(&gtk::ScrolledWindow::builder().child(&host).build())
        .build();
    window.present();
    EDITOR.with(|ed| *ed.borrow_mut() = Editor::default());
    store(&[]);
    show(&host);
    let named = |name: &str| find(&host, name).unwrap_or_else(|| panic!("{name}"));
    assert!(
        find(&host, "custom-canvas").is_none(),
        "no canvas without a surface"
    );
    named("custom-add-widget")
        .downcast::<adw::ActionRow>()
        .unwrap()
        .emit_by_name::<()>("activated", &[]);
    settle();
    let _ = named("custom-surface-row-0");
    let canvas_width = |host: &gtk::Box| {
        find(host, "custom-canvas")
            .unwrap()
            .downcast::<gtk::DrawingArea>()
            .unwrap()
            .content_width()
    };
    // The 260 px clock fits at 2×; 100 % draws it at its own size.
    assert_eq!(canvas_width(&host), 520);
    named("custom-zoom-100")
        .downcast::<gtk::ToggleButton>()
        .unwrap()
        .set_active(true);
    settle();
    assert_eq!(canvas_width(&host), 260);
    assert!(named("custom-zoom-100")
        .downcast::<gtk::ToggleButton>()
        .unwrap()
        .is_active());
    named("custom-zoom-fit")
        .downcast::<gtk::ToggleButton>()
        .unwrap()
        .set_active(true);
    settle();
    assert_eq!(canvas_width(&host), 520);
    assert_eq!(load().len(), 1);
    EDITOR.with(|ed| ed.borrow_mut().element = Some(0));
    show(&host);
    let _ = named("custom-element");
    // Arrow keys: 4 px steps, kept on the surface.
    edit_element(|e| (e.x, e.w) = (8, 100));
    assert_eq!(nudge(4, 0).map(|p| p.0), Some(12));
    assert_eq!(nudge(-10_000, 0), Some((0, load()[0].elements[0].y)));
    show(&host);
    assert_eq!(
        named("custom-element-x")
            .downcast::<adw::SpinRow>()
            .unwrap()
            .value(),
        0.
    );
    let add = named("custom-add-element")
        .downcast::<adw::ComboRow>()
        .unwrap();
    add.set_selected(8);
    super::super::test_support::descendants(add.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.label().as_deref() == Some("Add"))
        .unwrap()
        .emit_clicked();
    settle();
    let list = load();
    assert_eq!(list[0].elements.len(), 3);
    assert!(matches!(list[0].elements[2].kind, Kind::Shape { .. }));
    assert_eq!(EDITOR.with(|ed| ed.borrow().element), Some(2));
    let code = qml();
    assert!(code.contains("// Desktop Clock") && code.contains("WlrLayer.Bottom"));
    // An image element: drawn from the file, with a Choose… button.
    let dir = std::env::temp_dir().join(format!("hye-custom-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png = dir.join("dot.png");
    let dot =
        gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, true, 8, 30, 10).unwrap();
    dot.fill(0xff0000ff);
    dot.savev(&png, "png", &[]).unwrap();
    let path = png.display().to_string();
    edit_element(|e| e.kind = Kind::Image { path: path.clone() });
    show(&host);
    settle();
    let row = named("custom-image-path");
    assert!(super::super::test_support::descendants(&row)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .any(|b| b.label().as_deref() == Some("Choose…")));
    let pic = picture(&path, 40, 40).expect("the image decodes");
    assert_eq!(
        (pic.width(), pic.height()),
        (120, 40),
        "covers, aspect kept"
    );
    assert!(picture("/nonexistent.png", 40, 40).is_none());
    let _ = std::fs::remove_dir_all(&dir);
    // A dispatcher action shows its Lua form; editing it to the automatic
    // form keeps nothing of its own.
    edit_element(|e| e.on_click = action_at(1));
    show(&host);
    settle();
    let lua = named("custom-action-lua")
        .downcast::<adw::EntryRow>()
        .unwrap();
    assert_eq!(lua.text(), "hl.dsp.focus({ workspace = \"+1\" })");
    lua.set_text("hl.dsp.focus({ workspace = \"+2\" })");
    lua.emit_by_name::<()>("apply", &[]);
    let own = |list: &[Surface]| match &list[0].elements[2].on_click {
        Action::Dispatch { lua, .. } => lua.clone(),
        _ => panic!("not a dispatcher"),
    };
    assert_eq!(own(&load()), "hl.dsp.focus({ workspace = \"+2\" })");
    lua.set_text("hl.dsp.focus({ workspace = \"+1\" })");
    lua.emit_by_name::<()>("apply", &[]);
    assert_eq!(own(&load()), "");
    // A volume popup: shown on change, with its timing row.
    named("custom-add-osd")
        .downcast::<adw::ActionRow>()
        .unwrap()
        .emit_by_name::<()>("activated", &[]);
    settle();
    let list = load();
    assert_eq!(list.len(), 2);
    assert_eq!(list[1].show, Show::OnVolume);
    let shows = named("custom-surface-shows")
        .downcast::<adw::ComboRow>()
        .unwrap();
    assert_eq!(shows.selected(), 1);
    shows.set_selected(0);
    settle();
    assert_eq!(load()[1].show, Show::Always);
    assert!(!qml().contains("popup1"));
    // A row group on the first surface: contents, a child page, refitting.
    select_surface(0);
    show(&host);
    settle();
    let add = named("custom-add-element")
        .downcast::<adw::ComboRow>()
        .unwrap();
    add.set_selected(10);
    super::super::test_support::descendants(add.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.label().as_deref() == Some("Add"))
        .unwrap()
        .emit_clicked();
    settle();
    let g = EDITOR.with(|ed| ed.borrow().element).unwrap();
    let group = |list: &[Surface]| list[0].elements[g].clone();
    assert_eq!((group(&load()).w, group(&load()).h), (128, 36));
    let _ = named("custom-group-child-1");
    assert!(
        find(&host, "custom-element-width").is_none(),
        "a group takes its children's size"
    );
    named("custom-group-child-1")
        .downcast::<adw::ActionRow>()
        .unwrap()
        .emit_by_name::<()>("activated", &[]);
    settle();
    let _ = named("custom-group-back");
    assert!(
        find(&host, "custom-element-x").is_none(),
        "the group places its children"
    );
    named("custom-element-width")
        .downcast::<adw::SpinRow>()
        .unwrap()
        .set_value(100.);
    settle();
    assert_eq!(group(&load()).w, 168, "the group grew with its child");
    named("custom-group-back")
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    settle();
    assert!(find(&host, "custom-group-back").is_none());
    assert!(qml().contains("clip: true"));
    super::super::test_support::capture(&window, ".desktop-custom.png");
    window.destroy();
    store(&[]);
}

/// Runs Try and Apply against a real Quickshell (opt-in: `HYE_LIVE_QS=1`,
/// with `quickshell` on PATH and a Wayland compositor in `WAYLAND_DISPLAY`).
/// Apply writes under a temporary `XDG_CONFIG_HOME`.
#[cfg(test)]
pub(crate) fn test_live_quickshell(parent: &adw::ApplicationWindow) {
    if std::env::var("HYE_LIVE_QS").as_deref() != Ok("1") {
        return;
    }
    let wait = |what: &str, test: &dyn Fn() -> bool| {
        let start = std::time::Instant::now();
        while !test() {
            let c = gtk::glib::MainContext::default();
            while c.pending() {
                c.iteration(false);
            }
            assert!(start.elapsed().as_secs() < 20, "timed out: {what}");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    };
    // Instances whose command line names `dir`, other than trials.
    let instances = |dir: &str| -> Vec<i32> {
        std::fs::read_dir("/proc")
            .unwrap()
            .flatten()
            .filter_map(|e| {
                let pid: i32 = e.file_name().to_str()?.parse().ok()?;
                let argv = std::fs::read(e.path().join("cmdline")).ok()?;
                let argv = String::from_utf8_lossy(&argv);
                (argv.starts_with("quickshell\0") && argv.contains(dir)).then_some(pid)
            })
            .collect()
    };
    let home = super::super::test_support::TempDir::new("live-qs");
    std::env::set_var("XDG_CONFIG_HOME", home.path());
    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let window = adw::Window::builder()
        .transient_for(parent)
        .default_width(760)
        .default_height(1000)
        .content(&gtk::ScrolledWindow::builder().child(&host).build())
        .build();
    window.present();
    EDITOR.with(|ed| *ed.borrow_mut() = Editor::default());
    store(&[canvas::starter("bar"), canvas::starter("widget")]);
    show(&host);
    let button = |label: &str| {
        let row = find(
            &host,
            if label == "Apply" {
                "custom-apply"
            } else {
                "custom-try"
            },
        )
        .unwrap_or_else(|| panic!("{label} row"));
        super::super::test_support::descendants(&row)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.label().as_deref() == Some(label))
            .unwrap_or_else(|| panic!("{label} button"))
    };
    assert!(button("Try").is_sensitive(), "quickshell must be on PATH");
    button("Try").emit_clicked();
    wait("trial starts", &|| run::trial_running(TRIAL));
    // Still running after a few seconds: Quickshell loaded the config.
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(run::trial_running(TRIAL), "the trial exited");
    let trial_dir = run::trial_dir(TRIAL).unwrap();
    assert!(std::fs::read_to_string(trial_dir.join("shell.qml"))
        .unwrap()
        .contains("// Desktop Clock"));
    let readout = || {
        find(&host, "custom-try")
            .and_downcast::<adw::ActionRow>()
            .and_then(|r| r.subtitle())
            .unwrap_or_default()
            .to_string()
    };
    wait("memory readout", &|| readout().contains("MB of memory"));
    let readout = readout();
    eprintln!("live Try readout: {readout}");
    super::super::test_support::capture(&window, ".custom-trying.png");
    button("Stop").emit_clicked();
    wait("trial stops", &|| !run::trial_running(TRIAL));
    button("Apply").emit_clicked();
    let dir = config_dir().unwrap();
    let file = dir.join("shell.qml");
    assert!(file.starts_with(home.path()));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), qml());
    let dir_text = dir.display().to_string();
    wait("applied instance", &|| !instances(&dir_text).is_empty());
    std::thread::sleep(std::time::Duration::from_secs(3));
    let first = instances(&dir_text);
    assert_eq!(first.len(), 1, "one applied instance");
    // Apply again: a backup of the previous file, and the instance restarted.
    edit(|s, _| s.name = "Renamed Bar".into());
    button("Apply").emit_clicked();
    wait("restarted instance", &|| {
        let now = instances(&dir_text);
        now.len() == 1 && now != first
    });
    let backups: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".bak"))
        .collect();
    assert_eq!(backups.len(), 1, "one backup");
    assert!(std::fs::read_to_string(&file)
        .unwrap()
        .contains("// Renamed Bar"));
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert_eq!(
        instances(&dir_text).len(),
        1,
        "the applied instance keeps running"
    );
    eprintln!(
        "live Apply: {} (+ backup), instance {:?}",
        file.display(),
        instances(&dir_text)
    );
    for pid in instances(&dir_text) {
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
    window.destroy();
    store(&[]);
    std::env::remove_var("XDG_CONFIG_HOME");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn samples_read_like_their_format() {
        assert_eq!(sample_time("HH:mm"), "12:34");
        assert_eq!(sample_time("dddd d MMMM"), "Monday 1 December");
        assert_eq!(sample_time("ddd, HH:mm:ss"), "Mon, 12:34:56");
    }
    #[test]
    fn new_elements_fit_their_surface() {
        let s = canvas::starter("widget");
        for i in 0..ADD.len() {
            let e = new_element(i, &s);
            assert!(e.x >= 0 && e.y >= 0, "{i}");
            assert!(
                e.x as u32 + e.w <= s.width && e.y as u32 + e.h <= s.height,
                "{i}"
            );
        }
    }
    #[test]
    fn hits_find_the_topmost_element_and_its_handle() {
        let mut s = canvas::starter("widget");
        s.elements
            .push(Element::new(Kind::Shape { round: false }, 0, 0, 40, 40));
        assert_eq!(hit(&s, 10., 10., 1., None), Some((2, false)));
        assert_eq!(hit(&s, 40., 40., 1., Some(2)), Some((2, true)));
        assert_eq!(hit(&s, 250., 115., 1., None), None);
        // The handle is 10 canvas px: at 200 % that is 5 surface px.
        assert_ne!(hit(&s, 47., 47., 2., Some(2)), Some((2, true)));
        assert_eq!(hit(&s, 44., 44., 2., Some(2)), Some((2, true)));
        assert_eq!(snap(13.), 12);
    }
    #[test]
    fn drags_line_up_with_other_edges_or_the_grid() {
        let lines = [0., 50., 100., 130., 200.];
        // Left edge 2 px from 100: lines up.
        assert_eq!(snap_to(102., 20., &lines, 6.), 100);
        // Right edge (93 + 40 = 133) 3 px from 130: lines up there.
        assert_eq!(snap_to(93., 40., &lines, 6.), 90);
        // Middle (41 + 10) 1 px from 50.
        assert_eq!(snap_to(41., 20., &lines, 6.), 40);
        // Nothing within reach: the grid.
        assert_eq!(snap_to(158., 20., &lines, 6.), 160);
        // A single edge (resizing).
        assert_eq!(snap_to(127., 0., &lines, 6.), 130);
        let mut s = canvas::starter("widget");
        s.elements = vec![
            Element::new(Kind::Shape { round: false }, 10, 0, 40, 20),
            Element::new(Kind::Shape { round: false }, 0, 30, 20, 20),
        ];
        let xs = guides(&s, 1, false);
        assert!(xs.contains(&10.) && xs.contains(&30.) && xs.contains(&50.));
        assert!(xs.contains(&130.) && xs.contains(&260.));
        assert!(!xs.contains(&20.), "its own edge is no guide");
    }
    #[test]
    fn images_cover_their_box_like_preserve_aspect_crop() {
        assert_eq!(cover((200, 100), (50, 50)), (100, 50));
        assert_eq!(cover((100, 200), (50, 50)), (50, 100));
        assert_eq!(cover((10, 10), (40, 20)), (40, 40));
    }
    #[test]
    fn every_source_and_action_choice_round_trips() {
        for (i, name) in SOURCES.iter().enumerate() {
            assert_eq!(source_index(&source_at(i)), i, "{name}");
        }
        for (i, name) in ACTIONS.iter().enumerate() {
            assert_eq!(action_index(&action_at(i)), i, "{name}");
        }
    }
    #[test]
    fn zoom_draws_wide_bars_at_their_size() {
        let bar = canvas::starter("bar");
        assert!(scale(&bar, None) < 1., "a full-width bar is shrunk to fit");
        assert_eq!(scale(&bar, Some(1.)), 1.);
        assert_eq!(scale(&bar, Some(2.)), 2.);
    }
}
