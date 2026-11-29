//! The Bar section: a Waybar designer with a drawn preview, Try (a temporary
//! Waybar that follows the form) and Apply (writes `~/.config/waybar`).
use super::{run, tools, waybar};
use adw::prelude::*;
use hyprland_editor_core::source::SourceIdentity;
use serde_json::json;
use std::{cell::RefCell, path::PathBuf, rc::Rc};
use waybar::{Bar, Style};

/// A file this page reads and writes, and what it held when read.
#[derive(Clone)]
struct File {
    path: PathBuf,
    origin: Option<SourceIdentity>,
}

pub(crate) struct Session {
    bar: Bar,
    style: Style,
    config: File,
    css: File,
    /// Shown above the form: what was read, and what Apply will replace.
    notes: Vec<String>,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    SESSION.with(|s| s.borrow_mut().as_mut().map(f))
}

#[cfg(test)]
pub(crate) fn config_text() -> Option<String> {
    with(|s| s.bar.text())
}
#[cfg(test)]
pub(crate) fn forget() {
    SESSION.with(|s| s.borrow_mut().take());
}

/// Read the user's Waybar files (or start from a default bar).
fn load() -> Session {
    let dir = run::config_path("waybar").unwrap_or_else(|| PathBuf::from("waybar"));
    let mut notes = Vec::new();
    let config_path = ["config.jsonc", "config"]
        .iter()
        .map(|n| dir.join(n))
        .find(|p| p.exists())
        .unwrap_or_else(|| dir.join("config.jsonc"));
    let (bar, config_origin) = match hyprland_editor_core::storage::read_source(&config_path) {
        Ok(captured) => match Bar::parse(&captured.content) {
            Ok(bar) => {
                notes.push(format!("Editing {}.", config_path.display()));
                (bar, Some(captured.identity))
            }
            Err(e) => {
                notes.push(format!(
                    "{} could not be read ({e}); starting from a default bar. Apply backs your file up first.",
                    config_path.display()
                ));
                (Bar::default(), Some(captured.identity))
            }
        },
        Err(_) => {
            notes.push(format!(
                "No Waybar config yet; Apply creates {}.",
                config_path.display()
            ));
            (Bar::default(), None)
        }
    };
    let css_path = dir.join("style.css");
    let (style, css_origin) = match hyprland_editor_core::storage::read_source(&css_path) {
        Ok(captured) => match Style::from_css(&captured.content) {
            Some(style) => (style, Some(captured.identity)),
            None => {
                notes.push(
                    "Your style.css was not written here; Apply replaces it (after a backup) with one made from the Look settings.".into(),
                );
                (Style::default(), Some(captured.identity))
            }
        },
        Err(_) => (Style::default(), None),
    };
    Session {
        bar,
        style,
        config: File {
            path: config_path,
            origin: config_origin,
        },
        css: File {
            path: css_path,
            origin: css_origin,
        },
        notes,
    }
}

/// Write the trial files and point a running trial at them (Waybar reloads on SIGUSR2).
fn write_trial(s: &Session) -> Result<(PathBuf, PathBuf), String> {
    let dir = run::trial_dir("waybar")?;
    let (config, css) = (dir.join("config.jsonc"), dir.join("style.css"));
    std::fs::write(&config, s.bar.text()).map_err(|e| e.to_string())?;
    std::fs::write(&css, s.style.css()).map_err(|e| e.to_string())?;
    Ok((config, css))
}

fn toast(widget: &impl IsA<gtk::Widget>, text: &str) -> Option<adw::Toast> {
    let overlay = widget
        .ancestor(adw::ToastOverlay::static_type())
        .and_downcast::<adw::ToastOverlay>()?;
    let toast = adw::Toast::new(text);
    overlay.add_toast(toast.clone());
    Some(toast)
}

/// Fill `host` with the Bar page.
pub(crate) fn show(host: &gtk::Box) {
    while let Some(child) = host.first_child() {
        host.remove(&child);
    }
    SESSION.with(|s| {
        if s.borrow().is_none() {
            *s.borrow_mut() = Some(load());
        }
    });
    let page = adw::PreferencesPage::new();
    page.set_widget_name("desktop-bar");
    page.set_vexpand(true);
    host.append(&page);
    let section = super::section("bar").expect("bar section");
    page.add(&super::tools_group(section));
    let installed = tools::installed(&tools::WAYBAR);

    // Preview, redrawn on every change; a running trial follows too.
    let area = gtk::DrawingArea::builder()
        .content_height(220)
        .hexpand(true)
        .build();
    area.set_widget_name("bar-preview");
    area.set_draw_func(|_, cr, w, h| {
        with(|s| waybar::draw(cr, w as f64, h as f64, &s.bar, &s.style));
    });
    let frame = gtk::Frame::builder().child(&area).build();
    let preview = adw::PreferencesGroup::builder()
        .title("Preview")
        .description("Drawn here, whether or not Waybar is installed.")
        .build();
    preview.add(&frame);
    page.add(&preview);
    let pending = Rc::new(std::cell::Cell::new(false));
    let changed: Rc<dyn Fn()> = {
        let area = area.downgrade();
        Rc::new(move || {
            if let Some(area) = area.upgrade() {
                area.queue_draw();
            }
            if !run::trial_running("waybar") || pending.replace(true) {
                return;
            }
            let pending = pending.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
                pending.set(false);
                if with(|s| write_trial(s).is_ok()) == Some(true) {
                    run::signal_trial("waybar", libc::SIGUSR2);
                }
            });
        })
    };

    // Try / Stop / Apply.
    let actions = adw::PreferencesGroup::new();
    let notes = with(|s| s.notes.join(" ")).unwrap_or_default();
    let row = adw::ActionRow::builder()
        .title(if installed {
            "Try it on your desktop"
        } else {
            "Install Waybar to try or apply this bar"
        })
        .subtitle(notes.as_str())
        .build();
    let try_button = gtk::ToggleButton::builder()
        .label("Try")
        .tooltip_text("Run a temporary Waybar with this design (yours is paused until you stop)")
        .valign(gtk::Align::Center)
        .active(run::trial_running("waybar"))
        .sensitive(installed)
        .build();
    try_button.set_widget_name("bar-try");
    let apply = gtk::Button::builder()
        .label("Apply")
        .tooltip_text("Write ~/.config/waybar (backed up first) and restart Waybar")
        .valign(gtk::Align::Center)
        .sensitive(installed)
        .build();
    apply.set_widget_name("bar-apply");
    apply.add_css_class("suggested-action");
    let reload = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text("Discard these edits and read your Waybar files again")
        .valign(gtk::Align::Center)
        .build();
    reload.add_css_class("flat");
    row.add_suffix(&reload);
    row.add_suffix(&try_button);
    row.add_suffix(&apply);
    actions.add(&row);
    page.add(&actions);
    try_button.connect_toggled(|b| {
        if !b.is_active() {
            run::stop_trial("waybar");
            return;
        }
        let started = with(|s| write_trial(s))
            .unwrap_or(Err("No bar".into()))
            .and_then(|(c, s)| {
                let args = [
                    "-c".into(),
                    c.display().to_string(),
                    "-s".into(),
                    s.display().to_string(),
                ];
                run::start_trial("waybar", &args)
            });
        if let Err(e) = started {
            toast(b, &e);
            b.set_active(false);
        }
    });
    {
        let host = host.downgrade();
        reload.connect_clicked(move |_| {
            SESSION.with(|s| *s.borrow_mut() = Some(load()));
            if let Some(host) = host.upgrade() {
                show(&host);
            }
        });
    }
    {
        let (host, try_button) = (host.downgrade(), try_button.downgrade());
        apply.connect_clicked(move |b| {
            let result = with(apply_files).unwrap_or(Err("No bar".into()));
            match result {
                Ok(undo) => {
                    if let Some(t) = try_button.upgrade() {
                        t.set_active(false);
                    }
                    let restarted = run::restart("waybar");
                    let text = match &restarted {
                        Ok(()) => "Bar applied and Waybar restarted".to_owned(),
                        Err(e) => format!("Bar applied; {e}"),
                    };
                    if let Some(toast) = toast(b, &text) {
                        toast.set_button_label(Some("Undo"));
                        let anchor = b.downgrade();
                        toast.connect_button_clicked(move |_| {
                            let message = match undo() {
                                Ok(()) => {
                                    let _ = run::restart("waybar");
                                    SESSION.with(|s| *s.borrow_mut() = Some(load()));
                                    "Your previous Waybar files are back".to_owned()
                                }
                                Err(e) => e,
                            };
                            if let Some(a) = anchor.upgrade() {
                                toast_later(a.upcast_ref(), message);
                            }
                        });
                    }
                    if let Some(host) = host.upgrade() {
                        show(&host);
                    }
                }
                Err(e) => {
                    toast(b, &e);
                }
            }
        });
    }

    page.add(&bar_group(&changed));
    page.add(&look_group(&changed));
    layout_groups(&page, &changed);
    page.add(&module_group(&changed));
}

fn toast_later(anchor: &gtk::Widget, message: String) {
    let overlay = anchor
        .ancestor(adw::ToastOverlay::static_type())
        .and_downcast::<adw::ToastOverlay>();
    if let Some(overlay) = overlay {
        overlay.add_toast(adw::Toast::new(&message));
    }
}

/// Write both files (backups first) and return how to put the old ones back.
type Undo = Box<dyn Fn() -> Result<(), String>>;
fn apply_files(s: &mut Session) -> Result<Undo, String> {
    let config = run::write_config(&s.config.path, s.config.origin.as_ref(), &s.bar.text())?;
    let css = match run::write_config(&s.css.path, s.css.origin.as_ref(), &s.style.css()) {
        Ok(css) => css,
        Err(e) => {
            if let Some(backup) = &config.backup {
                let _ = crate::replace::Target::new(&config.identity).undo(backup);
            }
            return Err(e);
        }
    };
    let undo_steps: Vec<(File, Option<PathBuf>, SourceIdentity)> = vec![
        (
            s.config.clone(),
            config.backup.clone(),
            config.identity.clone(),
        ),
        (s.css.clone(), css.backup.clone(), css.identity.clone()),
    ];
    s.config.origin = Some(config.identity);
    s.css.origin = Some(css.identity);
    s.notes = vec![format!("Editing {}.", s.config.path.display())];
    Ok(Box::new(move || {
        for (file, backup, identity) in &undo_steps {
            match backup {
                Some(backup) => crate::replace::Target::new(identity).undo(backup)?,
                // A file this app created: removing it restores "no file".
                None => std::fs::remove_file(&file.path).map_err(|e| e.to_string())?,
            }
        }
        Ok(())
    }))
}

fn spin(title: &str, value: f64, max: f64, set: impl Fn(f64) + 'static) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(0., max, 1.);
    row.set_title(title);
    row.set_value(value);
    row.set_update_policy(gtk::SpinButtonUpdatePolicy::Always);
    row.connect_value_notify(move |r| set(r.value()));
    row
}

fn combo(
    title: &str,
    options: &[&'static str],
    current: &str,
    set: impl Fn(&str) + 'static,
) -> adw::ComboRow {
    let model = gtk::StringList::new(options);
    let row = adw::ComboRow::builder().title(title).model(&model).build();
    row.set_selected(options.iter().position(|o| *o == current).unwrap_or(0) as u32);
    let options = options.to_vec();
    row.connect_selected_notify(move |r| {
        if let Some(o) = options.get(r.selected() as usize) {
            set(o);
        }
    });
    row
}

fn bar_group(changed: &Rc<dyn Fn()>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title("Bar").build();
    let bar = with(|s| s.bar.clone()).unwrap_or_default();
    let edit = |key: &'static str, changed: Rc<dyn Fn()>| {
        move |v: f64| {
            with(|s| s.bar.set(key, json!(v as i64)));
            changed();
        }
    };
    let position = bar.str("position", "top");
    let c = changed.clone();
    group.add(&combo(
        "Position",
        &["top", "bottom", "left", "right"],
        &position,
        move |p| {
            with(|s| s.bar.set("position", json!(p)));
            c();
        },
    ));
    let c = changed.clone();
    let layer = combo(
        "Layer",
        &["top", "bottom"],
        &bar.str("layer", "top"),
        move |l| {
            with(|s| s.bar.set("layer", json!(l)));
            c();
        },
    );
    layer.set_subtitle("Bottom lets full-screen and floating windows cover the bar");
    group.add(&layer);
    let thickness = if bar.vertical() { "width" } else { "height" };
    group.add(&spin("Thickness", bar.int(thickness, 32) as f64, 200., {
        let changed = changed.clone();
        move |v| {
            with(|s| {
                let key = if s.bar.vertical() { "width" } else { "height" };
                s.bar.set(key, json!(v as i64));
            });
            changed();
        }
    }));
    group.add(&spin(
        "Space Between Modules",
        bar.int("spacing", 4) as f64,
        100.,
        edit("spacing", changed.clone()),
    ));
    let margins = adw::ExpanderRow::builder()
        .title("Margins")
        .subtitle("Distance from the screen edges")
        .build();
    for (key, title) in [
        ("margin-top", "Top"),
        ("margin-bottom", "Bottom"),
        ("margin-left", "Left"),
        ("margin-right", "Right"),
    ] {
        margins.add_row(&spin(
            title,
            bar.int(key, 0) as f64,
            500.,
            edit(key, changed.clone()),
        ));
    }
    group.add(&margins);
    group
}

fn color_row(title: &str, value: &str, set: impl Fn(String) + 'static) -> adw::ActionRow {
    let row = adw::ActionRow::builder().title(title).build();
    let button = gtk::ColorDialogButton::new(Some(gtk::ColorDialog::new()));
    if let Some(c) = waybar::parse_color(value) {
        button.set_rgba(&c);
    }
    button.set_valign(gtk::Align::Center);
    button.connect_rgba_notify(move |b| {
        let c = b.rgba();
        set(format!(
            "rgba({}, {}, {}, {:.2})",
            (c.red() * 255.).round(),
            (c.green() * 255.).round(),
            (c.blue() * 255.).round(),
            c.alpha()
        ));
    });
    row.add_suffix(&button);
    row.set_activatable_widget(Some(&button));
    row
}

fn look_group(changed: &Rc<dyn Fn()>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Look")
        .description("Written to style.css")
        .build();
    let style = with(|s| s.style.clone()).unwrap_or_default();
    let font = adw::EntryRow::builder()
        .title("Font")
        .text(&style.font)
        .build();
    {
        let c = changed.clone();
        font.connect_changed(move |e| {
            with(|s| s.style.font = e.text().to_string());
            c();
        });
    }
    group.add(&font);
    let c = changed.clone();
    group.add(&spin("Font Size", style.font_size as f64, 48., move |v| {
        with(|s| s.style.font_size = v as u32);
        c();
    }));
    type Pick = fn(&mut Style) -> &mut String;
    let colours: [(&str, &str, Pick); 3] = [
        ("Background", &style.background, |s| &mut s.background),
        ("Text", &style.foreground, |s| &mut s.foreground),
        ("Active Workspace", &style.accent, |s| &mut s.accent),
    ];
    for (title, value, pick) in colours {
        let c = changed.clone();
        group.add(&color_row(title, value, move |v| {
            with(|s| *pick(&mut s.style) = v);
            c();
        }));
    }
    let c = changed.clone();
    group.add(&spin("Rounding", style.rounding as f64, 50., move |v| {
        with(|s| s.style.rounding = v as u32);
        c();
    }));
    let c = changed.clone();
    group.add(&spin(
        "Module Padding",
        style.padding as f64,
        50.,
        move |v| {
            with(|s| s.style.padding = v as u32);
            c();
        },
    ));
    group
}

/// Left / Centre / Right groups. Each module row moves within and between zones.
fn layout_groups(page: &adw::PreferencesPage, changed: &Rc<dyn Fn()>) {
    let groups: Vec<adw::PreferencesGroup> = waybar::ZONES
        .iter()
        .map(|(zone, title)| {
            let g = adw::PreferencesGroup::builder()
                .title(format!("{title} Modules"))
                .build();
            g.set_widget_name(zone);
            g
        })
        .collect();
    if let Some(first) = groups.first() {
        first.set_description(Some(
            "Order and place the bar's modules. Arrows move a module along the bar.",
        ));
    }
    let rows: Rc<RefCell<Vec<(adw::PreferencesGroup, gtk::Widget)>>> = Rc::default();
    type Refresh = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let refresh: Refresh = Rc::default();
    let fill: Rc<dyn Fn()> = {
        let (groups, rows, refresh, changed) = (
            groups.clone(),
            rows.clone(),
            refresh.clone(),
            changed.clone(),
        );
        Rc::new(move || {
            for (g, w) in rows.borrow_mut().drain(..) {
                g.remove(&w);
            }
            let bar = with(|s| s.bar.clone()).unwrap_or_default();
            let again = refresh.borrow().clone();
            let again = move || {
                if let Some(f) = &again {
                    f();
                }
            };
            let again: Rc<dyn Fn()> = Rc::new(again);
            for (z, (zone, _)) in waybar::ZONES.iter().enumerate() {
                let group = &groups[z];
                let modules = bar.zone(zone);
                for (i, module) in modules.iter().enumerate() {
                    let row = adw::ActionRow::builder()
                        .title(waybar::label(module))
                        .subtitle(module.as_str())
                        .build();
                    let button =
                        |icon: &str, tip: &str, enabled: bool, act: Box<dyn Fn(&mut Bar)>| {
                            let b = gtk::Button::builder()
                                .icon_name(icon)
                                .tooltip_text(tip)
                                .valign(gtk::Align::Center)
                                .sensitive(enabled)
                                .build();
                            b.add_css_class("flat");
                            let (again, changed) = (again.clone(), changed.clone());
                            b.connect_clicked(move |_| {
                                with(|s| act(&mut s.bar));
                                changed();
                                again();
                            });
                            b
                        };
                    let (m, zone_name) = (module.clone(), *zone);
                    let len = modules.len();
                    // Earlier along the bar: up within the zone, or to the end of the previous zone.
                    let earlier: Box<dyn Fn(&mut Bar)> = {
                        let m = m.clone();
                        Box::new(move |bar| {
                            if i > 0 {
                                bar.place(&m, zone_name, i - 1);
                            } else if z > 0 {
                                let prev = waybar::ZONES[z - 1].0;
                                let end = bar.zone(prev).len();
                                bar.place(&m, prev, end);
                            }
                        })
                    };
                    let later: Box<dyn Fn(&mut Bar)> = {
                        let m = m.clone();
                        Box::new(move |bar| {
                            if i + 1 < len {
                                bar.place(&m, zone_name, i + 1);
                            } else if z + 1 < waybar::ZONES.len() {
                                bar.place(&m, waybar::ZONES[z + 1].0, 0);
                            }
                        })
                    };
                    row.add_suffix(&button(
                        "go-previous-symbolic",
                        "Move earlier along the bar",
                        i > 0 || z > 0,
                        earlier,
                    ));
                    row.add_suffix(&button(
                        "go-next-symbolic",
                        "Move later along the bar",
                        i + 1 < len || z + 1 < waybar::ZONES.len(),
                        later,
                    ));
                    let m2 = m.clone();
                    row.add_suffix(&button(
                        "list-remove-symbolic",
                        "Remove from the bar",
                        true,
                        Box::new(move |bar| bar.remove(&m2)),
                    ));
                    group.add(&row);
                    rows.borrow_mut().push((group.clone(), row.upcast()));
                }
                // Add a module to this zone.
                let present: Vec<String> = waybar::ZONES
                    .iter()
                    .flat_map(|(z, _)| bar.zone(z))
                    .collect();
                let missing: Vec<&(&str, &str, &str)> = waybar::MODULES
                    .iter()
                    .filter(|m| !present.iter().any(|p| p == m.0))
                    .collect();
                if !missing.is_empty() {
                    let names: Vec<String> = missing.iter().map(|m| m.1.to_owned()).collect();
                    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                    let model = gtk::StringList::new(&refs);
                    let add = adw::ComboRow::builder()
                        .title("Add Module")
                        .model(&model)
                        .build();
                    add.set_selected(gtk::INVALID_LIST_POSITION);
                    let ids: Vec<&'static str> = missing.iter().map(|m| m.0).collect();
                    let (again, changed) = (again.clone(), changed.clone());
                    let zone_name = *zone;
                    add.connect_selected_notify(move |r| {
                        let Some(id) = ids.get(r.selected() as usize) else {
                            return;
                        };
                        let id = *id;
                        with(|s| {
                            let end = s.bar.zone(zone_name).len();
                            s.bar.place(id, zone_name, end);
                        });
                        changed();
                        let again = again.clone();
                        // Rebuilding inside the combo's own signal would drop it mid-emission.
                        gtk::glib::idle_add_local_once(move || again());
                    });
                    group.add(&add);
                    rows.borrow_mut().push((group.clone(), add.upcast()));
                }
            }
        })
    };
    *refresh.borrow_mut() = Some(fill.clone());
    fill();
    for g in &groups {
        page.add(g);
    }
}

/// Formats of the modules most people change.
fn module_group(changed: &Rc<dyn Fn()>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Module Options")
        .description("Waybar format strings: {:%H:%M} is the time, {capacity} the battery level, {volume} the volume.")
        .build();
    let bar = with(|s| s.bar.clone()).unwrap_or_default();
    let fields = [
        ("clock", "format", "Clock Format", "{:%H:%M}"),
        (
            "clock",
            "format-alt",
            "Clock Format on Click",
            "{:%A, %d %B %Y}",
        ),
        ("battery", "format", "Battery Format", "{capacity}% {icon}"),
        (
            "network",
            "format-wifi",
            "Wi-Fi Format",
            "{essid} {signalStrength}%",
        ),
        ("pulseaudio", "format", "Audio Format", "{volume}% {icon}"),
        (
            "pulseaudio",
            "on-click",
            "Audio Click Command",
            "pavucontrol",
        ),
        ("hyprland/workspaces", "format", "Workspace Label", "{name}"),
    ];
    for (module, key, title, default) in fields {
        let entry = adw::EntryRow::builder()
            .title(title)
            .text(bar.option(module, key).as_deref().unwrap_or(default))
            .build();
        let c = changed.clone();
        entry.connect_changed(move |e| {
            with(|s| s.bar.set_option(module, key, &e.text()));
            c();
        });
        group.add(&entry);
    }
    group
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn apply_writes_both_files_and_undo_restores_them() {
        let dir = std::env::temp_dir().join(format!("hye-bar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.jsonc");
        std::fs::write(
            &config,
            "// mine\n{\"position\": \"bottom\", \"custom/x\": {}}\n",
        )
        .unwrap();
        let origin = hyprland_editor_core::storage::read_source(&config).unwrap();
        let mut session = Session {
            bar: Bar::parse(&origin.content).unwrap(),
            style: Style::default(),
            config: File {
                path: config.clone(),
                origin: Some(origin.identity),
            },
            css: File {
                path: dir.join("style.css"),
                origin: None,
            },
            notes: Vec::new(),
        };
        session.bar.set("height", json!(40));
        let undo = apply_files(&mut session).unwrap();
        let written = std::fs::read_to_string(&config).unwrap();
        assert!(written.contains("\"height\": 40") && written.contains("custom/x"));
        assert!(
            Style::from_css(&std::fs::read_to_string(dir.join("style.css")).unwrap()).is_some()
        );
        undo().unwrap();
        assert!(std::fs::read_to_string(&config)
            .unwrap()
            .starts_with("// mine"));
        assert!(!dir.join("style.css").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
