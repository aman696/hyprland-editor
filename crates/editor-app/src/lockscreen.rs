//! The Lock Screen page: hyprlock.conf as grouped rows (general, background,
//! password field, labels, images). Edits stay in memory until Save, which
//! writes the file after a backup; Test Lock Screen runs hyprlock.
use super::{
    hyprlock::{bool_value, color, color_text, default_path, Doc, EXAMPLE},
    notice,
};
use adw::prelude::*;
use hyprland_editor_core::{source::SourceIdentity, storage};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

/// The lock screen being edited.
pub(super) struct Session {
    path: PathBuf,
    pub(super) doc: Doc,
    /// The file as read, for the unchanged-since-read check; `None` before it exists.
    origin: Option<SourceIdentity>,
    dirty: bool,
}
pub(super) type Shared = Rc<RefCell<Option<Session>>>;

#[derive(Clone)]
enum Place {
    Global,
    Widget(&'static str, usize),
}

#[derive(Clone, Copy)]
enum Kind {
    Bool,
    Int(f64, f64),
    Float(f64, f64),
    Color,
    Text,
    Align(&'static [&'static str]),
}

const H: &[&str] = &["left", "center", "right"];
const V: &[&str] = &["top", "center", "bottom"];

/// (key, title, kind, hyprlock's default).
type Field = (&'static str, &'static str, Kind, &'static str);
const GENERAL: &[(&str, &str, Kind, &str)] = &[
    ("general:hide_cursor", "Hide Cursor", Kind::Bool, "false"),
    (
        "general:ignore_empty_input",
        "Ignore Empty Input",
        Kind::Bool,
        "false",
    ),
    (
        "general:fail_timeout",
        "Failure Message Time (ms)",
        Kind::Int(0., 60000.),
        "2000",
    ),
    (
        "auth:fingerprint:enabled",
        "Fingerprint Unlock",
        Kind::Bool,
        "false",
    ),
    ("animations:enabled", "Animations", Kind::Bool, "true"),
];
const BACKGROUND: &[Field] = &[
    ("path", "Image", Kind::Text, ""),
    ("color", "Color", Kind::Color, "0xFF111111"),
    ("blur_passes", "Blur Passes", Kind::Int(0., 10.), "0"),
    ("blur_size", "Blur Size", Kind::Int(0., 100.), "8"),
    ("brightness", "Brightness", Kind::Float(0., 2.), "0.8172"),
    ("contrast", "Contrast", Kind::Float(0., 2.), "0.8917"),
    ("vibrancy", "Vibrancy", Kind::Float(0., 1.), "0.1686"),
    ("noise", "Noise", Kind::Float(0., 1.), "0.0117"),
];
const INPUT: &[Field] = &[
    ("size", "Size", Kind::Text, "400,90"),
    ("position", "Position", Kind::Text, "0,0"),
    ("halign", "Horizontal Alignment", Kind::Align(H), "center"),
    ("valign", "Vertical Alignment", Kind::Align(V), "center"),
    (
        "outline_thickness",
        "Outline Thickness",
        Kind::Int(0., 50.),
        "4",
    ),
    (
        "rounding",
        "Rounding (-1 = round)",
        Kind::Int(-1., 200.),
        "-1",
    ),
    ("outer_color", "Outline Color", Kind::Color, "0xFF111111"),
    ("inner_color", "Fill Color", Kind::Color, "0xFFDDDDDD"),
    ("font_color", "Text Color", Kind::Color, "0xFF000000"),
    ("check_color", "Checking Color", Kind::Color, "0xFF22CC88"),
    ("fail_color", "Failure Color", Kind::Color, "0xFFCC2222"),
    ("font_family", "Font", Kind::Text, "Sans"),
    (
        "placeholder_text",
        "Placeholder",
        Kind::Text,
        "<i>Input Password</i>",
    ),
    ("fail_text", "Failure Text", Kind::Text, "<i>$FAIL</i>"),
    ("fade_on_empty", "Fade When Empty", Kind::Bool, "true"),
    ("hide_input", "Hide Typed Dots", Kind::Bool, "false"),
    ("dots_size", "Dot Size", Kind::Float(0.01, 0.8), "0.25"),
    ("dots_spacing", "Dot Spacing", Kind::Float(-1., 1.), "0.2"),
    ("dots_center", "Center Dots", Kind::Bool, "true"),
];
const LABEL: &[Field] = &[
    ("text", "Text", Kind::Text, "Sample Text"),
    ("font_size", "Font Size", Kind::Int(1., 500.), "16"),
    ("font_family", "Font", Kind::Text, "Sans"),
    ("color", "Color", Kind::Color, "0xFFFFFFFF"),
    ("position", "Position", Kind::Text, "0,0"),
    ("halign", "Horizontal Alignment", Kind::Align(H), "center"),
    ("valign", "Vertical Alignment", Kind::Align(V), "center"),
];
const IMAGE: &[Field] = &[
    ("path", "Image", Kind::Text, ""),
    ("size", "Size", Kind::Int(1., 2000.), "150"),
    (
        "rounding",
        "Rounding (-1 = circle)",
        Kind::Int(-1., 1000.),
        "-1",
    ),
    ("border_size", "Border Size", Kind::Int(0., 100.), "4"),
    ("border_color", "Border Color", Kind::Color, "0xFFDDDDDD"),
    ("position", "Position", Kind::Text, "0,0"),
    ("halign", "Horizontal Alignment", Kind::Align(H), "center"),
    ("valign", "Vertical Alignment", Kind::Align(V), "center"),
];

fn read(path: &std::path::Path) -> Result<(Doc, SourceIdentity), String> {
    let captured = storage::read_source(path)?;
    Ok((Doc::parse(&captured.content)?, captured.identity))
}

/// The value shown for `key` at `place`, falling back to hyprlock's default.
fn current(doc: &Doc, place: &Place, key: &str, default: &str) -> String {
    match place {
        Place::Global => doc.value(key),
        Place::Widget(kind, i) => doc.widget_value(kind, *i, key),
    }
    .unwrap_or_else(|| default.to_owned())
}

fn write(doc: &mut Doc, place: &Place, key: &str, value: &str) {
    match place {
        Place::Global => doc.set_value(key, value),
        Place::Widget(kind, i) => doc.set_widget_value(kind, *i, key, value),
    }
}

/// One option as a row with a typed control; values the control cannot show
/// (variables, gradients, percentages in numbers) become editable text.
fn field(session: &Shared, changed: &Rc<dyn Fn()>, place: Place, f: &Field) -> gtk::Widget {
    let (key, title, kind, default) = *f;
    let value = session
        .borrow()
        .as_ref()
        .map(|s| current(&s.doc, &place, key, default))
        .unwrap_or_default();
    let set: Rc<dyn Fn(String)> = {
        let (session, changed, place) = (session.clone(), changed.clone(), place.clone());
        Rc::new(move |v: String| {
            if let Some(s) = session.borrow_mut().as_mut() {
                write(&mut s.doc, &place, key, &v);
                s.dirty = true;
            }
            changed();
        })
    };
    let text_row = |value: &str| -> gtk::Widget {
        let r = adw::EntryRow::builder()
            .title(title)
            .text(value)
            .show_apply_button(true)
            .build();
        let set = set.clone();
        r.connect_apply(move |r| set(r.text().to_string()));
        r.upcast()
    };
    match kind {
        Kind::Bool => match bool_value(&value) {
            Some(on) => {
                let r = adw::SwitchRow::builder().title(title).active(on).build();
                r.connect_active_notify(move |r| set(r.is_active().to_string()));
                r.upcast()
            }
            None => text_row(&value),
        },
        Kind::Int(low, high) | Kind::Float(low, high) => {
            let float = matches!(kind, Kind::Float(..));
            match value.trim().parse::<f64>() {
                Ok(v) => {
                    let r = adw::SpinRow::with_range(low, high, if float { 0.01 } else { 1. });
                    r.set_title(title);
                    r.set_digits(if float { 3 } else { 0 });
                    r.set_update_policy(gtk::SpinButtonUpdatePolicy::Always);
                    r.set_value(v);
                    r.connect_value_notify(move |r| {
                        set(if float {
                            format!("{:.3}", r.value())
                                .trim_end_matches('0')
                                .trim_end_matches('.')
                                .to_owned()
                        } else {
                            (r.value() as i64).to_string()
                        })
                    });
                    r.upcast()
                }
                Err(_) => text_row(&value),
            }
        }
        Kind::Color => match color(&value) {
            Some(argb) => {
                let r = adw::ActionRow::builder().title(title).build();
                let button = super::controls::color_button(argb);
                button.set_valign(gtk::Align::Center);
                r.add_suffix(&button);
                button
                    .connect_rgba_notify(move |b| set(color_text(super::controls::color_value(b))));
                r.upcast()
            }
            None => text_row(&value),
        },
        Kind::Align(options) => match options.iter().position(|o| *o == value.trim()) {
            Some(i) => {
                let labels: Vec<String> = options
                    .iter()
                    .map(|o| super::presentation::title_words(o))
                    .collect();
                let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                let r = adw::ComboRow::builder()
                    .title(title)
                    .model(&gtk::StringList::new(&labels))
                    .selected(i as u32)
                    .build();
                r.connect_selected_notify(move |r| {
                    if let Some(o) = options.get(r.selected() as usize) {
                        set((*o).to_owned());
                    }
                });
                r.upcast()
            }
            None => text_row(&value),
        },
        Kind::Text => text_row(&value),
    }
}

fn group(title: &str, description: &str) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::builder().title(title).build();
    if !description.is_empty() {
        g.set_description(Some(description));
    }
    g
}

/// A label's text without Pango markup or variables' noise, for its row title.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in text.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    let out = out.trim();
    if out.is_empty() {
        "Label".into()
    } else {
        out.chars().take(60).collect()
    }
}

/// Fill `host` with the page for the current session.
pub(super) fn show(host: &gtk::Box, session: &Shared, window: &adw::ApplicationWindow) {
    while let Some(child) = host.first_child() {
        host.remove(&child);
    }
    if session.borrow().is_none() {
        let Some(path) = default_path() else {
            host.append(&adw::StatusPage::builder().title("No home folder").build());
            return;
        };
        if path.exists() {
            match read(&path) {
                Ok((doc, identity)) => {
                    *session.borrow_mut() = Some(Session {
                        path,
                        doc,
                        origin: Some(identity),
                        dirty: false,
                    })
                }
                Err(e) => {
                    let page = adw::StatusPage::builder()
                        .icon_name("dialog-warning-symbolic")
                        .title("Cannot read hyprlock.conf")
                        .description(gtk::glib::markup_escape_text(&e).as_str())
                        .build();
                    host.append(&page);
                    return;
                }
            }
        } else {
            // One scrolling page: the "no config yet" notice, then the idle
            // settings (their own file, editable without a lock screen).
            let icon = gtk::Image::from_icon_name("system-lock-screen-symbolic");
            icon.set_pixel_size(64);
            icon.add_css_class("dim-label");
            let title = gtk::Label::new(Some("No Lock Screen Config Yet"));
            title.add_css_class("title-2");
            let description = gtk::Label::builder()
                .label(format!(
                    "Hyprland's lock screen is hyprlock, configured in {}. Start from hyprlock's own example and adjust it here.",
                    crate::presentation::tilde(&path.display().to_string())
                ))
                .wrap(true)
                .justify(gtk::Justification::Center)
                .build();
            let start = gtk::Button::with_label("Start From the Example");
            start.set_halign(gtk::Align::Center);
            start.add_css_class("suggested-action");
            start.add_css_class("pill");
            start.set_widget_name("lock-start-example");
            let notice = gtk::Box::new(gtk::Orientation::Vertical, 12);
            notice.set_margin_top(24);
            notice.set_margin_bottom(12);
            notice.append(&icon);
            notice.append(&title);
            notice.append(&description);
            notice.append(&start);
            let (h, s, w) = (host.downgrade(), session.clone(), window.downgrade());
            start.connect_clicked(move |_| {
                *s.borrow_mut() = Some(Session {
                    path: path.clone(),
                    doc: Doc::parse(EXAMPLE).expect("hyprlock's example parses"),
                    origin: None,
                    dirty: true,
                });
                if let (Some(h), Some(w)) = (h.upgrade(), w.upgrade()) {
                    show(&h, &s, &w);
                }
            });
            let page = adw::PreferencesPage::new();
            page.set_vexpand(true);
            let top = adw::PreferencesGroup::new();
            top.add(&notice);
            page.add(&top);
            page.add(&super::desktop::idle::group());
            host.append(&page);
            return;
        }
    }
    let page = adw::PreferencesPage::new();
    if let Some(section) = super::desktop::section("lockscreen") {
        page.add(&super::desktop::tools_group(section));
    }
    page.set_vexpand(true);
    host.append(&page);

    // File and actions.
    let top = group("", "");
    let path = session
        .borrow()
        .as_ref()
        .map(|s| s.path.clone())
        .unwrap_or_default();
    let file = adw::ActionRow::builder()
        .title("hyprlock.conf")
        .subtitle(gtk::glib::markup_escape_text(&path.display().to_string()).as_str())
        .build();
    let save = gtk::Button::with_label("Save");
    save.add_css_class("suggested-action");
    save.set_valign(gtk::Align::Center);
    let discard = gtk::Button::with_label("Discard");
    discard.set_valign(gtk::Align::Center);
    discard.add_css_class("flat");
    let test = gtk::Button::with_label("Test Lock Screen…");
    test.set_valign(gtk::Align::Center);
    file.add_suffix(&discard);
    file.add_suffix(&test);
    file.add_suffix(&save);
    top.add(&file);
    page.add(&top);
    let refresh: Rc<dyn Fn()> = {
        let (session, save, discard, test, file) = (
            session.clone(),
            save.downgrade(),
            discard.downgrade(),
            test.downgrade(),
            file.downgrade(),
        );
        Rc::new(move || {
            let dirty = session.borrow().as_ref().is_some_and(|s| s.dirty);
            if let (Some(save), Some(discard), Some(test), Some(file)) = (
                save.upgrade(),
                discard.upgrade(),
                test.upgrade(),
                file.upgrade(),
            ) {
                save.set_sensitive(dirty);
                discard.set_visible(dirty);
                test.set_sensitive(!dirty);
                file.set_title(if dirty {
                    "hyprlock.conf (unsaved changes)"
                } else {
                    "hyprlock.conf"
                });
            }
        })
    };
    refresh();

    page.add(&design_group(host, session, window));
    page.add(&super::desktop::idle::group());

    let general = group("General", "");
    for f in GENERAL {
        general.add(&field(session, &refresh, Place::Global, f));
    }
    page.add(&general);

    let rebuild: Rc<dyn Fn()> = {
        let (h, s, w) = (host.downgrade(), session.clone(), window.downgrade());
        Rc::new(move || {
            if let (Some(h), Some(w)) = (h.upgrade(), w.upgrade()) {
                show(&h, &s, &w);
            }
        })
    };
    let count = |kind: &str| session.borrow().as_ref().map_or(0, |s| s.doc.widgets(kind));

    // Single widgets: the first background and password field.
    for (kind, title, fields, defaults) in [
        (
            "background",
            "Background",
            BACKGROUND,
            &[("path", "screenshot"), ("blur_passes", "3")][..],
        ),
        (
            "input-field",
            "Password Field",
            INPUT,
            &[("size", "20%, 5%"), ("position", "0, -20")][..],
        ),
    ] {
        let g = group(
            title,
            if kind == "background" {
                "Image: a file path, or \"screenshot\" for a picture of your desktop."
            } else {
                "Size and position take pixels or percentages, e.g. 20%, 5%."
            },
        );
        if count(kind) == 0 {
            let add = adw::ActionRow::builder()
                .title(format!("Add {title}"))
                .activatable(true)
                .build();
            add.add_suffix(&gtk::Image::from_icon_name("list-add-symbolic"));
            let (s, r, changed) = (session.clone(), rebuild.clone(), refresh.clone());
            add.connect_activated(move |_| {
                if let Some(s) = s.borrow_mut().as_mut() {
                    s.doc.add_widget(kind, defaults);
                    s.dirty = true;
                }
                changed();
                r();
            });
            g.add(&add);
        } else {
            for f in fields {
                g.add(&field(session, &refresh, Place::Widget(kind, 0), f));
            }
            if count(kind) > 1 {
                g.set_description(Some(
                    "Only the first block is shown here; the others are kept as they are.",
                ));
            }
        }
        page.add(&g);
    }

    // Repeated widgets: every label and image, each in an expander.
    for (kind, title, fields, defaults) in [
        (
            "label",
            "Labels",
            LABEL,
            &[
                ("text", "$TIME"),
                ("font_size", "64"),
                ("position", "0, 120"),
            ][..],
        ),
        (
            "image",
            "Images",
            IMAGE,
            &[("path", "~/.face"), ("position", "0, 220")][..],
        ),
    ] {
        let g = group(
            title,
            if kind == "label" {
                "Text supports Pango markup and variables like $TIME, $USER and cmd[update:1000] commands."
            } else {
                ""
            },
        );
        let add = gtk::Button::builder()
            .icon_name("list-add-symbolic")
            .tooltip_text(format!("Add {}", &title[..title.len() - 1]))
            .valign(gtk::Align::Center)
            .build();
        add.add_css_class("flat");
        g.set_header_suffix(Some(&add));
        {
            let (s, r, changed) = (session.clone(), rebuild.clone(), refresh.clone());
            add.connect_clicked(move |_| {
                if let Some(s) = s.borrow_mut().as_mut() {
                    s.doc.add_widget(kind, defaults);
                    s.dirty = true;
                }
                changed();
                r();
            });
        }
        for i in 0..count(kind) {
            let name = session
                .borrow()
                .as_ref()
                .and_then(|s| {
                    s.doc
                        .widget_value(kind, i, if kind == "label" { "text" } else { "path" })
                })
                .unwrap_or_default();
            let e = adw::ExpanderRow::builder()
                .title(gtk::glib::markup_escape_text(&plain(&name)).as_str())
                .subtitle(format!("{} {}", &title[..title.len() - 1], i + 1))
                .build();
            for f in fields {
                e.add_row(&field(session, &refresh, Place::Widget(kind, i), f));
            }
            let remove = adw::ActionRow::builder()
                .title("Remove")
                .activatable(true)
                .build();
            remove.add_css_class("error");
            let (s, r, changed) = (session.clone(), rebuild.clone(), refresh.clone());
            remove.connect_activated(move |_| {
                if let Some(s) = s.borrow_mut().as_mut() {
                    s.doc.remove_widget(kind, i);
                    s.dirty = true;
                }
                changed();
                r();
            });
            e.add_row(&remove);
            g.add(&e);
        }
        page.add(&g);
    }

    // Save, discard, test.
    {
        let (s, w, changed) = (session.clone(), window.downgrade(), refresh.clone());
        save.connect_clicked(move |_| {
            let Some(w) = w.upgrade() else { return };
            match save_session(&s) {
                Ok(message) => {
                    if let Some(t) = w.content().and_downcast::<adw::ToastOverlay>() {
                        t.add_toast(adw::Toast::new(&message));
                    }
                }
                Err(e) => notice(&w, "Cannot save the lock screen", &e),
            }
            changed();
        });
    }
    {
        let (s, r) = (session.clone(), rebuild.clone());
        discard.connect_clicked(move |_| {
            s.borrow_mut().take();
            r();
        });
    }
    {
        let w = window.downgrade();
        test.connect_clicked(move |_| {
            let Some(w) = w.upgrade() else { return };
            let confirm = adw::MessageDialog::new(
                Some(&w),
                Some("Lock the screen now?"),
                Some("hyprlock starts with the saved config. Unlock with your password as usual."),
            );
            confirm.add_response("cancel", "Cancel");
            confirm.add_response("lock", "Lock Now");
            confirm.set_response_appearance("lock", adw::ResponseAppearance::Suggested);
            confirm.set_close_response("cancel");
            let parent = w.downgrade();
            confirm.connect_response(Some("lock"), move |_, _| {
                if let Err(e) = std::process::Command::new("hyprlock").spawn() {
                    if let Some(p) = parent.upgrade() {
                        notice(
                            &p,
                            "Cannot start hyprlock",
                            &format!("{e}. Is hyprlock installed?"),
                        );
                    }
                }
            });
            confirm.present();
        });
    }
}

/// Write the session to disk: over the file after a backup, or a new file.
/// Designs from the shared theme, and "Match Theme" for the config as it is.
fn design_group(
    host: &gtk::Box,
    session: &Shared,
    window: &adw::ApplicationWindow,
) -> adw::PreferencesGroup {
    use super::desktop::{lock_design, theme};
    let group = group(
        "Design",
        "Start from a design in your desktop theme (Desktop › Theme), or keep your layout and take only the theme's colours and font. Nothing is written until you save.",
    );
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(3)
        .row_spacing(8)
        .column_spacing(8)
        .build();
    let rebuild = {
        let (h, s, w) = (host.downgrade(), session.clone(), window.downgrade());
        move || {
            let (h, s, w) = (h.clone(), s.clone(), w.clone());
            // Rebuilt after the click handler returns.
            gtk::glib::idle_add_local_once(move || {
                if let (Some(h), Some(w)) = (h.upgrade(), w.upgrade()) {
                    show(&h, &s, &w);
                }
            });
        }
    };
    for design in &lock_design::DESIGNS {
        let thumb = gtk::DrawingArea::builder()
            .content_width(160)
            .content_height(90)
            .build();
        let id = design.id;
        thumb.set_draw_func(move |_, cr, w, h| {
            lock_design::draw(cr, w as f64, h as f64, id, &theme::resolved("lock"));
        });
        let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
        content.append(&thumb);
        content.append(&gtk::Label::new(Some(design.title)));
        let button = gtk::Button::builder()
            .child(&content)
            .tooltip_text(design.summary)
            .build();
        button.add_css_class("flat");
        button.set_widget_name(&format!("lock-design-{id}"));
        let (session, rebuild) = (session.clone(), rebuild.clone());
        button.connect_clicked(move |_| {
            let text = lock_design::conf(id, &theme::resolved("lock"));
            if let (Some(s), Ok(doc)) = (session.borrow_mut().as_mut(), Doc::parse(&text)) {
                s.doc = doc;
                s.dirty = true;
            }
            theme::with(|c| c.design.part("lock").design = Some(id.into()));
            theme::save_later();
            rebuild();
        });
        flow.append(&button);
    }
    group.add(&flow);
    let row = adw::ActionRow::builder()
        .title("Match the Desktop Theme")
        .subtitle("Recolour the background, password field and labels, and use the theme's font; positions and texts stay")
        .build();
    let apply = gtk::Button::builder()
        .label("Match Theme")
        .valign(gtk::Align::Center)
        .build();
    apply.set_widget_name("lock-match-theme");
    row.add_suffix(&apply);
    group.add(&row);
    let session = session.clone();
    apply.connect_clicked(move |_| {
        if let Some(s) = session.borrow_mut().as_mut() {
            lock_design::match_theme(&mut s.doc, &theme::resolved("lock"));
            s.dirty = true;
        }
        rebuild();
    });
    group
}

fn save_session(session: &Shared) -> Result<String, String> {
    let mut guard = session.borrow_mut();
    let s = guard.as_mut().ok_or("Nothing to save")?;
    let text = s.doc.text();
    let written = super::desktop::run::write_config(&s.path, s.origin.as_ref(), &text)?;
    let message = match written.backup {
        Some(backup) => format!(
            "Lock screen saved; the previous file is at {}",
            crate::presentation::tilde(&backup.display().to_string())
        ),
        None => format!(
            "Lock screen created at {}",
            crate::presentation::tilde(&s.path.display().to_string())
        ),
    };
    s.origin = Some(written.identity);
    s.dirty = false;
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saving_creates_then_replaces_with_a_backup() {
        let dir = std::env::temp_dir().join(format!("hye-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("hypr").join("hyprlock.conf");
        let session: Shared = Rc::new(RefCell::new(Some(Session {
            path: path.clone(),
            doc: Doc::parse(EXAMPLE).unwrap(),
            origin: None,
            dirty: true,
        })));
        assert!(save_session(&session).unwrap().contains("created"));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            Doc::parse(EXAMPLE).unwrap().text()
        );
        {
            let mut g = session.borrow_mut();
            let s = g.as_mut().unwrap();
            write(
                &mut s.doc,
                &Place::Widget("background", 0),
                "blur_passes",
                "1",
            );
            s.dirty = true;
        }
        assert!(save_session(&session).unwrap().contains("previous file"));
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("blur_passes = 1"));
        let backups = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|x| x == "bak")
            })
            .count();
        assert_eq!(backups, 1);
        assert_eq!(plain("<b>$TIME</b>"), "$TIME");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
