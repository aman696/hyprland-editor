//! The Theme section: the shared tokens every part of the desktop reads,
//! built-in palettes, and a preview of the whole desktop drawn together.
use super::theme::{self, Design, Tokens};
use super::token_rows::{self, Binding};
use adw::prelude::*;
use gtk::cairo::Context;
use std::rc::Rc;

/// Fill `host` with the Theme page.
pub(crate) fn show(host: &gtk::Box) {
    while let Some(child) = host.first_child() {
        host.remove(&child);
    }
    let page = adw::PreferencesPage::new();
    page.set_widget_name("desktop-theme");
    page.set_vexpand(true);
    host.append(&page);

    let area = gtk::DrawingArea::builder()
        .content_height(320)
        .hexpand(true)
        .build();
    area.set_widget_name("theme-preview");
    area.set_draw_func(|_, cr, w, h| {
        let design = theme::with(|c| c.design.clone());
        draw(cr, w as f64, h as f64, &design);
    });
    let changed: Rc<dyn Fn()> = {
        let area = area.downgrade();
        Rc::new(move || {
            if let Some(a) = area.upgrade() {
                a.queue_draw();
            }
            theme::save_later();
        })
    };

    page.add(&file_group(host));
    page.add(&whole_group());
    if let Some(saved) = saved_group(host) {
        page.add(&saved);
    }
    let preview = adw::PreferencesGroup::builder()
        .title("Preview")
        .description("The bar, windows, a notification and the launcher in this theme. Each part can change any of these for itself on its own page.")
        .build();
    preview.add(&gtk::Frame::builder().child(&area).build());
    page.add(&preview);
    page.add(&palette_group(host));
    let tokens = theme::with(|c| c.design.theme.clone());
    for (title, group_tokens) in theme::GROUPS {
        let group = adw::PreferencesGroup::builder().title(title).build();
        for token in group_tokens {
            let value = tokens.get(token.key).unwrap_or_default();
            group.add(&token_rows::row(
                token,
                &value,
                Binding::theme(token.key, changed.clone()),
            ));
        }
        page.add(&group);
    }
}

/// Name, where the design is saved, and Open / Save As.
fn file_group(host: &gtk::Box) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Desktop Design")
        .description(
            "One file holds the theme and every part's design. Changes save as you make them.",
        )
        .build();
    let (name, path, note) =
        theme::with(|c| (c.design.name.clone(), c.path.clone(), c.note.clone()));
    let name_row = adw::EntryRow::builder().title("Name").text(&name).build();
    name_row.connect_changed(|e| {
        let text = e.text().to_string();
        theme::with(|c| c.design.name = text);
        theme::save_later();
    });
    group.add(&name_row);
    let saved = adw::ActionRow::builder()
        .title(match &path {
            Some(p) => format!(
                "Saved in {}",
                crate::presentation::tilde(&p.display().to_string())
            ),
            None => "Not saved to a file".to_owned(),
        })
        .subtitle(
            note.as_deref()
                .unwrap_or("Share a design by sharing this file."),
        )
        .build();
    saved.set_widget_name("theme-file");
    let open = gtk::Button::builder()
        .label("Open…")
        .tooltip_text("Open a saved desktop design (.hyedesign)")
        .valign(gtk::Align::Center)
        .build();
    let save_as = gtk::Button::builder()
        .label("Save As…")
        .tooltip_text("Save this design as a new file and keep editing that file")
        .valign(gtk::Align::Center)
        .build();
    saved.add_suffix(&open);
    saved.add_suffix(&save_as);
    group.add(&saved);
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Desktop designs"));
    filter.add_pattern("*.hyedesign");
    let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    {
        let (host, filters) = (host.downgrade(), filters.clone());
        open.connect_clicked(move |b| {
            let dialog = gtk::FileDialog::builder()
                .title("Open Desktop Design")
                .filters(&filters)
                .build();
            let window = b.root().and_downcast::<gtk::Window>();
            let (host, anchor) = (host.clone(), b.downgrade());
            dialog.open(window.as_ref(), gtk::gio::Cancellable::NONE, move |file| {
                let Some(path) = file.ok().and_then(|f| f.path()) else {
                    return;
                };
                match theme::load(&path) {
                    Ok(design) => {
                        theme::save_now();
                        theme::replace(design, Some(path));
                        if let Some(host) = host.upgrade() {
                            show(&host);
                        }
                    }
                    Err(e) => {
                        if let Some(a) = anchor.upgrade() {
                            super::toast(&a, &e);
                        }
                    }
                }
            });
        });
    }
    {
        let host = host.downgrade();
        save_as.connect_clicked(move |b| {
            let name = theme::with(|c| c.design.name.clone());
            let dialog = gtk::FileDialog::builder()
                .title("Save Desktop Design")
                .filters(&filters)
                .initial_name(format!("{}.hyedesign", file_stem(&name)))
                .initial_folder(&gtk::gio::File::for_path(designs_dir()))
                .build();
            let window = b.root().and_downcast::<gtk::Window>();
            let (host, anchor) = (host.clone(), b.downgrade());
            dialog.save(window.as_ref(), gtk::gio::Cancellable::NONE, move |file| {
                let Some(mut path) = file.ok().and_then(|f| f.path()) else {
                    return;
                };
                if path.extension().is_none() {
                    path.set_extension("hyedesign");
                }
                let design = theme::with(|c| c.design.clone());
                match theme::save(&design, &path) {
                    Ok(()) => {
                        theme::replace(design, Some(path));
                        if let Some(host) = host.upgrade() {
                            show(&host);
                        }
                    }
                    Err(e) => {
                        if let Some(a) = anchor.upgrade() {
                            super::toast(&a, &e);
                        }
                    }
                }
            });
        });
    }
    group
}

/// Programs that keep running, with a rough resident size in MB used when
/// the program isn't running to measure (not calibrated on real machines yet).
const ESTIMATES: [(&str, u64); 5] = [
    ("quickshell", 80),
    ("waybar", 35),
    ("swaync", 45),
    ("awww-daemon", 25),
    ("hypridle", 5),
];

/// (part title, design part key, binary) for what keeps running in this design.
fn resident() -> Vec<(&'static str, &'static str, String)> {
    vec![
        (
            "Bar",
            "bar",
            super::bar_page::program_tool().binary.to_owned(),
        ),
        ("Notifications", "notifications", "swaync".into()),
        (
            "Wallpaper",
            "wallpaper",
            format!(
                "{}-daemon",
                super::wallpaper_page::client().unwrap_or("awww")
            ),
        ),
        ("Idle", "idle", "hypridle".into()),
    ]
}

/// Where a memory figure comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    /// Measured from the running program just now.
    Running,
    /// The last measurement stored in the design file.
    Last,
    /// The rough table.
    Estimate,
}

/// The design file keys for a part's last measured memory and the program measured.
const MEASURED_MB: &str = "measured_mb";
const MEASURED_WITH: &str = "measured_with";

/// Store `mb` as `part`'s last measured memory of `binary` (saved shortly when it changed).
pub(crate) fn remember(part: &str, binary: &str, mb: u64) {
    let changed = theme::with(|c| {
        let options = &mut c.design.part(part).options;
        let same = options.get(MEASURED_MB).and_then(serde_json::Value::as_u64) == Some(mb)
            && options
                .get(MEASURED_WITH)
                .and_then(serde_json::Value::as_str)
                == Some(binary);
        if !same {
            options.insert(MEASURED_MB.into(), mb.into());
            options.insert(MEASURED_WITH.into(), binary.into());
        }
        !same
    });
    if changed {
        theme::save_later();
    }
}

/// `part`'s last stored measurement of `binary` in `design`, if any.
fn last_measured(design: &Design, part: &str, binary: &str) -> Option<u64> {
    let options = &design.parts.get(part)?.options;
    (options.get(MEASURED_WITH)?.as_str()? == binary).then_some(())?;
    options.get(MEASURED_MB)?.as_u64()
}

/// Whether `part` holds a choice of the user's, not only a stored measurement.
pub(crate) fn chosen(part: &theme::Part) -> bool {
    part.design.is_some()
        || part.program.is_some()
        || !part.overrides.is_empty()
        || part
            .options
            .keys()
            .any(|k| k != MEASURED_MB && k != MEASURED_WITH)
}

/// Memory of `binary` in MB: measured now (and stored for `part`), the last
/// measurement in the design, or the estimate.
fn memory(part: &str, binary: &str) -> (u64, Source) {
    if let Some(kb) = super::run::running_rss_kb(binary) {
        let mb = (kb + 512) / 1024;
        remember(part, binary, mb);
        return (mb, Source::Running);
    }
    if let Some(mb) = theme::with(|c| last_measured(&c.design, part, binary)) {
        return (mb, Source::Last);
    }
    (
        ESTIMATES
            .iter()
            .find(|e| e.0 == binary || (binary == "swww-daemon" && e.0 == "awww-daemon"))
            .map_or(20, |e| e.1),
        Source::Estimate,
    )
}

/// What starts the applied desktop parts with Hyprland: (part, command).
/// A config made from scratch starts none of them until these are added.
pub(crate) fn startup_commands() -> Vec<(&'static str, String)> {
    let chosen = |part: &str| theme::with(|c| c.design.parts.get(part).is_some_and(chosen));
    let mut out = vec![];
    if chosen("bar") {
        if let Some(c) = super::bar_page::start_command() {
            out.push(("bar", c));
        }
    }
    if let Some(c) = super::custom_page::start_command() {
        out.push(("custom surfaces", c));
    }
    if chosen("notifications") && super::tools::installed(&super::tools::SWAYNC) {
        out.push(("notifications", "swaync".into()));
    }
    if applicable().contains(&"Wallpaper") {
        if let Some(client) = super::wallpaper_page::client() {
            out.push(("wallpaper", format!("{client}-daemon")));
        }
    }
    let idle = super::run::config_path("hypr/hypridle.conf").is_some_and(|p| p.exists());
    if idle && super::tools::installed(&super::tools::HYPRIDLE) {
        out.push(("idle", "hypridle".into()));
    }
    out
}

/// The parts Apply Whole Desktop writes: chosen in this design and installed.
pub(crate) fn applicable() -> Vec<&'static str> {
    let chosen = theme::with(|c| {
        c.design
            .parts
            .iter()
            .filter(|(_, p)| chosen(p))
            .map(|(k, _)| k.clone())
            .collect::<Vec<_>>()
    });
    let has = |p: &str| chosen.iter().any(|c| c == p);
    let mut parts = Vec::new();
    if has("bar") && super::tools::installed(&super::bar_page::program_tool()) {
        parts.push("Bar");
    }
    if has("launcher") && super::tools::installed(&super::tools::ROFI) {
        parts.push("Launcher");
    }
    if has("notifications") && super::tools::installed(&super::tools::SWAYNC) {
        parts.push("Notifications");
    }
    if has("power") && super::tools::installed(&super::tools::WLEAVE) {
        parts.push("Power Menu");
    }
    let wallpaper = super::wallpaper_page::Options::read();
    if super::wallpaper_page::client().is_some()
        && (!wallpaper.image.is_empty() || !wallpaper.outputs.is_empty())
    {
        parts.push("Wallpaper");
    }
    parts
}

pub(crate) type Undo = Box<dyn Fn() -> Result<(), String>>;

/// Apply `parts`; returns what was applied, the errors, and one Undo for all.
pub(crate) fn apply_parts(parts: &[&str]) -> (Vec<&'static str>, Vec<String>, Vec<Undo>) {
    let (mut done, mut errors, mut undos) = (Vec::new(), Vec::new(), Vec::new());
    for part in parts {
        let result: Result<Option<Undo>, String> = match *part {
            "Bar" => super::bar_page::apply_now().map(Some),
            "Launcher" => super::launcher_page::apply_now().map(Some),
            "Notifications" => super::notifications_page::apply_now().map(Some),
            "Power Menu" => super::power_page::apply_now().map(Some),
            "Wallpaper" => super::wallpaper_page::set_now(&super::wallpaper_page::Options::read())
                .map(|()| None),
            _ => continue,
        };
        let name: &'static str = match *part {
            "Bar" => "Bar",
            "Launcher" => "Launcher",
            "Notifications" => "Notifications",
            "Power Menu" => "Power Menu",
            _ => "Wallpaper",
        };
        match result {
            Ok(undo) => {
                done.push(name);
                undos.extend(undo);
            }
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }
    (done, errors, undos)
}

/// Memory per running part, and Apply Whole Desktop.
fn whole_group() -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Whole Desktop")
        .description("What keeps running in this design, and applying every part at once. The launcher, power menu and lock screen only run while open.")
        .build();
    let mut total = 0;
    let mut all_measured = true;
    for (title, part, binary) in resident() {
        let (mb, source) = memory(part, &binary);
        total += mb;
        all_measured &= source != Source::Estimate;
        let row = adw::ActionRow::builder()
            .title(title)
            .subtitle(&binary)
            .build();
        let label = gtk::Label::new(Some(&match source {
            Source::Running => format!("{mb} MB"),
            Source::Last => format!("last measured {mb} MB"),
            Source::Estimate => format!("about {mb} MB"),
        }));
        label.set_tooltip_text(Some(match source {
            Source::Running => "Measured from the running program",
            Source::Last => "Not running now: the last measurement, kept in the design file",
            Source::Estimate => "A rough estimate: the program hasn't run here to measure",
        }));
        label.add_css_class(if source == Source::Running {
            "numeric"
        } else {
            "dim-label"
        });
        row.add_suffix(&label);
        group.add(&row);
    }
    let total_row = adw::ActionRow::builder()
        .title("Total")
        .subtitle("Programs that stay running; the editor itself is not one of them")
        .build();
    total_row.set_widget_name("theme-memory-total");
    total_row.add_suffix(&gtk::Label::new(Some(&if all_measured {
        format!("{total} MB")
    } else {
        format!("about {total} MB")
    })));
    group.add(&total_row);

    let apply_row = adw::ActionRow::builder()
        .title("Apply Whole Desktop")
        .subtitle("Write every part you chose a design for (programs that are installed), each backed up first. Lock &amp; Idle save on their own page.")
        .build();
    let apply = gtk::Button::builder()
        .label("Apply All…")
        .valign(gtk::Align::Center)
        .build();
    apply.set_widget_name("theme-apply-all");
    apply.add_css_class("suggested-action");
    apply_row.add_suffix(&apply);
    group.add(&apply_row);
    apply.connect_clicked(|b| {
        let parts = applicable();
        if parts.is_empty() {
            super::toast(b, "Nothing to apply yet: pick a design on a part's page first (with its program installed)");
            return;
        }
        let dialog = adw::AlertDialog::new(
            Some("Apply the Whole Desktop?"),
            Some(&format!(
                "This writes and restarts: {}. Each file is backed up first, and Undo puts them all back.",
                parts.join(", ")
            )),
        );
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("apply", "Apply");
        dialog.set_response_appearance("apply", adw::ResponseAppearance::Suggested);
        dialog.set_close_response("cancel");
        let anchor = b.downgrade();
        dialog.connect_response(None, move |_, response| {
            if response != "apply" {
                return;
            }
            let Some(b) = anchor.upgrade() else { return };
            let (done, errors, undos) = apply_parts(&parts);
            let mut text = if done.is_empty() {
                "Nothing was applied".to_owned()
            } else {
                format!("Applied: {}", done.join(", "))
            };
            if !errors.is_empty() {
                text.push_str(&format!(". Not applied: {}", errors.join("; ")));
            }
            if let Some(t) = super::toast(&b, &text) {
                if !undos.is_empty() {
                    t.set_button_label(Some("Undo"));
                    let anchor = b.downgrade();
                    t.connect_button_clicked(move |_| {
                        let failed: Vec<String> = undos.iter().rev().filter_map(|u| u().err()).collect();
                        let text = if failed.is_empty() {
                            "Your previous desktop files are back".to_owned()
                        } else {
                            failed.join("; ")
                        };
                        if let Some(a) = anchor.upgrade() {
                            super::toast(&a, &text);
                        }
                    });
                }
            }
        });
        dialog.present(b.root().as_ref());
    });
    group
}

/// Where saved designs are listed: the folder of the default design file.
pub(crate) fn designs_dir() -> std::path::PathBuf {
    theme::default_path()
        .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

/// The `.hyedesign` files in `dir` with their names, sorted by name.
pub(crate) fn saved_designs(dir: &std::path::Path) -> Vec<(String, std::path::PathBuf)> {
    let mut found: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "hyedesign"))
        .filter_map(|p| theme::load(&p).ok().map(|d| (d.name, p)))
        .collect();
    found.sort();
    found
}

/// Saved designs to switch between (the current one is saved first).
fn saved_group(host: &gtk::Box) -> Option<adw::PreferencesGroup> {
    let current = theme::with(|c| c.path.clone());
    let designs = saved_designs(&designs_dir());
    if designs.len() < 2 {
        return None;
    }
    let group = adw::PreferencesGroup::builder()
        .title("Saved Designs")
        .description(
            "Switch to another design to compare. Your changes to this one are already saved.",
        )
        .build();
    for (name, path) in designs {
        let row = adw::ActionRow::builder()
            .title(&name)
            .subtitle(path.file_name().and_then(|n| n.to_str()).unwrap_or(""))
            .build();
        if current.as_deref() == Some(path.as_path()) {
            let mark = gtk::Label::new(Some("Current"));
            mark.add_css_class("dim-label");
            row.add_suffix(&mark);
        } else {
            let open = gtk::Button::builder()
                .label("Switch")
                .valign(gtk::Align::Center)
                .build();
            let host = host.downgrade();
            open.connect_clicked(move |b| match theme::load(&path) {
                Ok(design) => {
                    theme::save_now();
                    theme::replace(design, Some(path.clone()));
                    if let Some(host) = host.upgrade() {
                        gtk::glib::idle_add_local_once(move || show(&host));
                    }
                }
                Err(e) => {
                    super::toast(b, &e);
                }
            });
            row.add_suffix(&open);
        }
        group.add(&row);
    }
    Some(group)
}

/// A file name from a design name: letters, digits, `-` and `_`.
fn file_stem(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let stem = stem.trim_matches('-').to_owned();
    if stem.is_empty() {
        "desktop".into()
    } else {
        stem
    }
}

/// Built-in palettes as swatch cards; picking one sets the colour tokens.
fn palette_group(host: &gtk::Box) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Palette")
        .description("A starting point for the colours. Picking one replaces the theme's colours; shape and text stay.")
        .build();
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(6)
        .row_spacing(8)
        .column_spacing(8)
        .build();
    let current = theme::with(|c| c.design.theme.clone());
    let mut lead: Option<gtk::ToggleButton> = None;
    for palette in &theme::PALETTES {
        let swatch = gtk::DrawingArea::builder()
            .content_width(96)
            .content_height(40)
            .build();
        let colours = palette.colours;
        swatch.set_draw_func(move |_, cr, w, h| {
            let (w, h) = (w as f64, h as f64);
            fill(cr, colours[0]);
            cr.rectangle(0., 0., w, h);
            let _ = cr.fill();
            rounded(cr, 6., 6., w * 0.6, h - 12., 4.);
            fill(cr, colours[1]);
            let _ = cr.fill();
            for (i, c) in [colours[4], colours[6], colours[7]].iter().enumerate() {
                cr.arc(
                    w * 0.72 + i as f64 * 9.,
                    h / 2.,
                    4.,
                    0.,
                    std::f64::consts::TAU,
                );
                fill(cr, c);
                let _ = cr.fill();
            }
            cr.rectangle(12., h / 2. - 2., w * 0.35, 4.);
            fill(cr, colours[2]);
            let _ = cr.fill();
        });
        let label = gtk::Label::new(Some(palette.title));
        let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
        content.append(&swatch);
        content.append(&label);
        let button = gtk::ToggleButton::builder()
            .child(&content)
            .tooltip_text(if palette.dark {
                "Dark palette"
            } else {
                "Light palette"
            })
            .active(palette.matches(&current))
            .build();
        button.add_css_class("flat");
        button.set_widget_name(&format!("palette-{}", palette.id));
        button.set_group(lead.as_ref());
        lead.get_or_insert_with(|| button.clone());
        let (host, id) = (host.downgrade(), palette.id);
        button.connect_clicked(move |b| {
            if !b.is_active() {
                return;
            }
            let Some(p) = theme::palette(id) else { return };
            let already = theme::with(|c| p.matches(&c.design.theme));
            if already {
                return;
            }
            theme::with(|c| p.paint(&mut c.design.theme));
            theme::save_later();
            if let Some(host) = host.upgrade() {
                // Rebuilt after the click handler returns.
                gtk::glib::idle_add_local_once(move || show(&host));
            }
        });
        flow.append(&button);
    }
    group.add(&flow);
    group
}

fn rgba(color: &str) -> (f64, f64, f64, f64) {
    gtk::gdk::RGBA::parse(color).map_or((0.5, 0.5, 0.5, 1.), |c| {
        (
            c.red() as f64,
            c.green() as f64,
            c.blue() as f64,
            c.alpha() as f64,
        )
    })
}
fn fill(cr: &Context, color: &str) {
    let (r, g, b, a) = rgba(color);
    cr.set_source_rgba(r, g, b, a);
}
fn fill_alpha(cr: &Context, color: &str, alpha: f64) {
    let (r, g, b, _) = rgba(color);
    cr.set_source_rgba(r, g, b, alpha);
}

pub(crate) fn rounded(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.).min(h / 2.).max(0.);
    use std::f64::consts::PI;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2., 0.);
    cr.arc(x + w - r, y + h - r, r, 0., PI / 2.);
    cr.arc(x + r, y + h - r, r, PI / 2., PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}

fn font(cr: &Context, t: &Tokens, size: f64) {
    cr.select_font_face(
        &t.font,
        gtk::cairo::FontSlant::Normal,
        if t.font_weight >= 600 {
            gtk::cairo::FontWeight::Bold
        } else {
            gtk::cairo::FontWeight::Normal
        },
    );
    cr.set_font_size(size);
}

fn text(cr: &Context, x: f64, y: f64, s: &str) {
    cr.move_to(x, y);
    let _ = cr.show_text(s);
}

fn advance(cr: &Context, s: &str) -> f64 {
    cr.text_extents(s).map(|e| e.x_advance()).unwrap_or(0.)
}

/// The whole desktop in `design`: wallpaper, two tiled windows (Hyprland's
/// look from the theme), the bar, a notification and the open launcher.
pub(crate) fn draw(cr: &Context, width: f64, height: f64, design: &Design) {
    let t = &design.theme;
    let s = (width / 1280.).clamp(0.3, 1.5);
    let (br, bg, bb, _) = rgba(&t.background);
    let (ar, ag, ab, _) = rgba(&t.accent);
    let wall = gtk::cairo::LinearGradient::new(0., 0., width, height);
    wall.add_color_stop_rgb(
        0.,
        br * 0.7 + ar * 0.3,
        bg * 0.7 + ag * 0.3,
        bb * 0.7 + ab * 0.3,
    );
    wall.add_color_stop_rgb(
        1.,
        br * 0.9 + ar * 0.1,
        bg * 0.9 + ag * 0.1,
        bb * 0.9 + ab * 0.1,
    );
    let _ = cr.set_source(&wall);
    cr.rectangle(0., 0., width, height);
    let _ = cr.fill();
    // The chosen wallpaper, when there is one.
    let image = design
        .parts
        .get("wallpaper")
        .and_then(|p| p.options.get("image"))
        .and_then(|v| v.as_str())
        .filter(|p| !p.is_empty());
    if let Some(pic) = image.and_then(|p| {
        super::wallpaper_page::cover_pixbuf(std::path::Path::new(p), width as i32, height as i32)
    }) {
        use gtk::prelude::GdkCairoContextExt;
        cr.set_source_pixbuf(&pic, 0., 0.);
        let _ = cr.paint();
    }

    // Bar along the top.
    let bar = design.resolve("bar");
    let gap = bar.gap as f64 * s;
    let thick = (bar.font_size as f64 * 2.4).max(20.) * s;
    let (bx, by, bw) = (gap, gap, width - 2. * gap);
    rounded(cr, bx, by, bw, thick, bar.radius as f64 * s);
    fill_alpha(cr, &bar.background, bar.opacity);
    let _ = cr.fill();
    let size = bar.font_size as f64 * s;
    font(cr, &bar, size);
    let baseline = by + thick / 2. + size * 0.35;
    let mut x = bx + bar.padding as f64 * s;
    for n in 1..=5 {
        let label = n.to_string();
        let w = advance(cr, &label) + size;
        if n == 1 {
            rounded(
                cr,
                x,
                by + thick * 0.15,
                w,
                thick * 0.7,
                bar.radius as f64 * s * 0.7,
            );
            fill(cr, &bar.accent);
            let _ = cr.fill();
            fill(cr, &bar.accent_text);
        } else {
            fill(cr, &bar.muted);
        }
        text(cr, x + size / 2., baseline, &label);
        x += w + 2. * s;
    }
    fill(cr, &bar.text);
    let clock = "09:41";
    text(cr, bx + (bw - advance(cr, clock)) / 2., baseline, clock);
    let status = "Vol 45%   Wi-Fi   87%";
    fill(cr, &bar.text);
    text(
        cr,
        bx + bw - advance(cr, status) - bar.padding as f64 * s,
        baseline,
        status,
    );

    // Two tiled windows with Hyprland's borders, gaps and rounding.
    let wgap = t.gap as f64 * s;
    let top = by + thick + wgap;
    let area_h = height - top - wgap;
    let left_w = (width - 3. * wgap) * 0.55;
    let windows = [
        (wgap, left_w, true),
        (2. * wgap + left_w, width - 3. * wgap - left_w, false),
    ];
    for (x, w, active) in windows {
        rounded(cr, x, top, w, area_h, t.radius as f64 * s);
        fill(cr, &t.surface);
        let _ = cr.fill_preserve();
        fill(cr, if active { &t.accent } else { &t.border });
        cr.set_line_width((t.border_width as f64 * s).max(0.5));
        let _ = cr.stroke();
        font(cr, t, t.font_size as f64 * s);
        fill(cr, &t.muted);
        for line in 0..4 {
            let y = top + (24. + line as f64 * 20.) * s;
            if y > top + area_h - 8. * s {
                break;
            }
            cr.rectangle(x + 16. * s, y, w * (0.7 - line as f64 * 0.12), 6. * s);
            let _ = cr.fill();
        }
    }

    // A notification card, top right under the bar.
    let note = design.resolve("notifications");
    let (nw, nh) = (300. * s, 76. * s);
    let (nx, ny) = (
        width - nw - note.gap as f64 * s * 2.,
        top + note.gap as f64 * s,
    );
    rounded(cr, nx, ny, nw, nh, note.radius as f64 * s);
    fill_alpha(cr, &note.surface, note.opacity.max(0.6));
    let _ = cr.fill_preserve();
    fill(cr, &note.border);
    cr.set_line_width((note.border_width as f64 * s).max(0.5));
    let _ = cr.stroke();
    let pad = note.padding as f64 * s;
    cr.arc(
        nx + pad + 14. * s,
        ny + nh / 2.,
        14. * s,
        0.,
        std::f64::consts::TAU,
    );
    fill(cr, &note.accent);
    let _ = cr.fill();
    let size = note.font_size as f64 * s;
    font(cr, &note, size);
    fill(cr, &note.text);
    text(
        cr,
        nx + pad + 36. * s,
        ny + nh / 2. - size * 0.3,
        "Download finished",
    );
    fill(cr, &note.muted);
    text(
        cr,
        nx + pad + 36. * s,
        ny + nh / 2. + size * 1.1,
        "photos.zip · 24 MB",
    );

    // The launcher, open in the middle.
    let launch = design.resolve("launcher");
    let (lw, lh) = (440. * s, 230. * s);
    let (lx, ly) = ((width - lw) / 2., top + (area_h - lh) / 2.);
    rounded(cr, lx, ly, lw, lh, launch.radius as f64 * s);
    fill_alpha(cr, &launch.background, launch.opacity.max(0.6));
    let _ = cr.fill_preserve();
    fill(cr, &launch.border);
    cr.set_line_width((launch.border_width as f64 * s).max(0.5));
    let _ = cr.stroke();
    let pad = launch.padding as f64 * s;
    let size = launch.font_size as f64 * s;
    let field = size * 2.2;
    rounded(
        cr,
        lx + pad,
        ly + pad,
        lw - 2. * pad,
        field,
        launch.radius as f64 * s * 0.6,
    );
    fill(cr, &launch.surface);
    let _ = cr.fill();
    font(cr, &launch, size);
    fill(cr, &launch.text);
    text(
        cr,
        lx + 2. * pad,
        ly + pad + field / 2. + size * 0.35,
        "fir",
    );
    fill(cr, &launch.accent);
    let cursor = lx + 2. * pad + advance(cr, "fir") + 2.;
    cr.rectangle(cursor, ly + pad + field * 0.25, 1.5, field * 0.5);
    let _ = cr.fill();
    let items = ["Firefox", "Files", "Fire Calculator", "Font Viewer"];
    let row = size * 2.;
    for (i, item) in items.iter().enumerate() {
        let y = ly + 2. * pad + field + i as f64 * row;
        if y + row > ly + lh - pad / 2. {
            break;
        }
        if i == 0 {
            rounded(
                cr,
                lx + pad,
                y,
                lw - 2. * pad,
                row,
                launch.radius as f64 * s * 0.6,
            );
            fill(cr, &launch.accent);
            let _ = cr.fill();
            fill(cr, &launch.accent_text);
        } else {
            fill(cr, &launch.text);
        }
        text(cr, lx + 2. * pad, y + row / 2. + size * 0.35, item);
    }

    cr.select_font_face(
        "sans-serif",
        gtk::cairo::FontSlant::Normal,
        gtk::cairo::FontWeight::Normal,
    );
    cr.set_font_size(11.);
    cr.set_source_rgba(1., 1., 1., 0.7);
    text(cr, 8., height - 8., "Preview");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_preview_draws_every_palette_and_part_override() {
        let surface =
            gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 640, 360).unwrap();
        let cr = Context::new(&surface).unwrap();
        for p in &theme::PALETTES {
            let mut d = Design::default();
            p.paint(&mut d.theme);
            d.set_override("launcher", "radius", serde_json::json!(0));
            draw(&cr, 640., 360., &d);
        }
        // Tiny sizes don't panic.
        draw(&cr, 10., 10., &Design::default());
    }
    #[test]
    fn saved_designs_are_listed_by_name() {
        let dir = std::env::temp_dir().join(format!("hye-saved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for name in ["Work", "Evening"] {
            let d = Design {
                name: name.into(),
                ..Design::default()
            };
            theme::save(&d, &dir.join(format!("{}.hyedesign", file_stem(name)))).unwrap();
        }
        std::fs::write(dir.join("broken.hyedesign"), "{").unwrap();
        std::fs::write(dir.join("other.txt"), "x").unwrap();
        let names: Vec<String> = saved_designs(&dir).into_iter().map(|d| d.0).collect();
        assert_eq!(names, ["Evening", "Work"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn memory_falls_back_to_the_last_measurement_then_the_estimate() {
        theme::replace(Design::default(), None);
        assert_eq!(
            memory("bar", "hye-not-running-anywhere"),
            (20, Source::Estimate)
        );
        assert_eq!(
            memory("wallpaper", "swww-daemon"),
            (25, Source::Estimate),
            "the old name uses the same estimate"
        );
        remember("bar", "hye-not-running-anywhere", 61);
        assert_eq!(
            memory("bar", "hye-not-running-anywhere"),
            (61, Source::Last)
        );
        assert_eq!(
            memory("bar", "hye-other-program"),
            (20, Source::Estimate),
            "a measurement of another program doesn't count"
        );
        let part = theme::with(|c| c.design.parts["bar"].clone());
        assert_eq!(part.options[MEASURED_MB], 61);
        assert!(!chosen(&part), "a measurement alone is no design choice");
        assert!(
            Design::parse(&theme::with(|c| c.design.text()))
                .unwrap()
                .parts["bar"]
                .options[MEASURED_WITH]
                == "hye-not-running-anywhere",
            "the measurement is kept in the design file"
        );
        assert!(apply_parts(&["Nonsense"]).0.is_empty());
        theme::forget();
    }
    #[test]
    fn file_names_come_from_design_names() {
        assert_eq!(file_stem("My Desktop"), "My-Desktop");
        assert_eq!(file_stem("  /// "), "desktop");
        assert_eq!(file_stem("a_b-c"), "a_b-c");
    }
}
