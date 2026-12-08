//! The Wallpaper section: an image and its transition, set with awww (swww's
//! new name; the old `swww` binary works the same). Options checked against
//! awww 0.12.1's CLI. The choice is kept in the design file; the daemon
//! restores the last image itself, so starting `awww-daemon` with Hyprland is
//! all that's needed after that.
use super::{run, theme, toast, tools};
use adw::prelude::*;
use serde_json::{json, Value};
use std::{cell::RefCell, rc::Rc};

const PART: &str = "wallpaper";
pub(crate) const TRANSITIONS: [&str; 14] = [
    "simple", "fade", "left", "right", "top", "bottom", "wipe", "wave", "grow", "center", "outer",
    "any", "random", "none",
];
pub(crate) const RESIZE: [(&str, &str); 4] = [
    ("crop", "Fill (crop the edges)"),
    ("fit", "Fit (bars where it doesn't fill)"),
    ("stretch", "Stretch"),
    ("no", "Original size, centred"),
];

/// The wallpaper options: image path, transition, duration, resize, fill colour.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Options {
    /// The image on every monitor without its own.
    pub image: String,
    /// Monitor name → its own image.
    pub outputs: std::collections::BTreeMap<String, String>,
    pub transition: String,
    pub duration: f64,
    pub resize: String,
    pub fill: String,
}

impl Options {
    pub(crate) fn read() -> Options {
        let o = theme::with(|c| {
            c.design
                .parts
                .get(PART)
                .map(|p| p.options.clone())
                .unwrap_or_default()
        });
        let s = |k: &str, d: &str| o.get(k).and_then(Value::as_str).unwrap_or(d).to_owned();
        Options {
            image: s("image", ""),
            outputs: o
                .get("outputs")
                .and_then(Value::as_object)
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                        .collect()
                })
                .unwrap_or_default(),
            transition: s("transition", "fade"),
            duration: o.get("duration").and_then(Value::as_f64).unwrap_or(1.5),
            resize: s("resize", "crop"),
            fill: s("fill", "#000000"),
        }
    }
    /// The image shown for `scope` (a monitor, or `None` for all of them).
    pub fn image_for(&self, scope: Option<&str>) -> &str {
        scope
            .and_then(|m| self.outputs.get(m))
            .map_or(self.image.as_str(), String::as_str)
    }
    /// Set the image for `scope`; an empty path removes a monitor's own image.
    fn set_image(scope: Option<&str>, path: &str) {
        match scope {
            None => Options::write("image", json!(path)),
            Some(monitor) => theme::with(|c| {
                let options = &mut c.design.part(PART).options;
                let outputs = options.entry("outputs").or_insert_with(|| json!({}));
                if !outputs.is_object() {
                    *outputs = json!({});
                }
                if let Some(map) = outputs.as_object_mut() {
                    if path.is_empty() {
                        map.remove(monitor);
                    } else {
                        map.insert(monitor.into(), json!(path));
                    }
                }
            }),
        }
        theme::save_later();
    }
    fn write(key: &str, value: Value) {
        theme::with(|c| {
            let part = c.design.part(PART);
            part.options.insert(key.into(), value);
        });
        theme::save_later();
    }
}

/// The client binary: awww, else the older swww.
pub(crate) fn client() -> Option<&'static str> {
    [tools::AWWW, tools::SWWW]
        .into_iter()
        .find(tools::installed)
        .map(|t| t.binary)
}

/// `<client> img …` arguments for `image` on `output` (every monitor when `None`).
pub(crate) fn img_args(o: &Options, image: &str, output: Option<&str>) -> Vec<String> {
    let fill = theme::hex(&o.fill).map_or_else(|| "000000".into(), |(h, _)| h[1..].to_owned());
    let mut args: Vec<String> = vec!["img".into(), image.to_owned()];
    if let Some(output) = output {
        args.push("--outputs".into());
        args.push(output.to_owned());
    }
    args.extend([
        "--transition-type".into(),
        o.transition.clone(),
        "--transition-duration".into(),
        format!("{}", o.duration),
        "--resize".into(),
        o.resize.clone(),
        "--fill-color".into(),
        format!("{fill}ff"),
    ]);
    args
}

/// Every `img` call for `o`: the shared image first, then each monitor's own.
pub(crate) fn img_calls(o: &Options) -> Vec<Vec<String>> {
    let mut calls = Vec::new();
    if !o.image.is_empty() {
        calls.push(img_args(o, &o.image, None));
    }
    for (monitor, image) in &o.outputs {
        calls.push(img_args(o, image, Some(monitor)));
    }
    calls
}

/// Set the wallpaper now, starting the daemon first if it isn't running.
pub(crate) fn set_now(o: &Options) -> Result<(), String> {
    let client = client().ok_or("Install awww to set the wallpaper")?;
    let calls = img_calls(o);
    if calls.is_empty() {
        return Err("Choose an image first".into());
    }
    let daemon = format!("{client}-daemon");
    if !run::is_running(&daemon) {
        run::spawn_program(&daemon, &[])?;
    }
    // A daemon that has just started may take seconds to open its socket
    // (longer on a busy computer): wait until `query` answers, in the
    // background, then send the images.
    std::thread::spawn(move || {
        let quiet = |args: &[String]| {
            std::process::Command::new(client)
                .args(args)
                .env_remove("GDK_BACKEND")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        };
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !quiet(&["query".into()]) {
            if std::time::Instant::now() > until {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        for args in calls {
            quiet(&args);
        }
    });
    Ok(())
}

/// The theme's nine colours from a matugen 4 `--json hex` result, for its
/// dark or light scheme: background, surface, text, muted, accent, text on
/// accent, urgent, success, border.
pub(crate) fn matugen_colours(json: &Value, dark: bool) -> Option<[String; 9]> {
    let scheme = if dark { "dark" } else { "light" };
    let get = |role: &str| -> Option<String> {
        json.get("colors")?
            .get(role)?
            .get(scheme)?
            .get("color")?
            .as_str()
            .map(str::to_owned)
    };
    Some([
        get("surface")?,
        get("surface_container_high")?,
        get("on_surface")?,
        get("on_surface_variant")?,
        get("primary")?,
        get("on_primary")?,
        get("error")?,
        get("tertiary")?,
        get("outline_variant")?,
    ])
}

/// Run matugen on `image` (first source colour, nothing written).
fn matugen(image: &str) -> Result<Value, String> {
    let out = std::process::Command::new("matugen")
        .args([
            "image",
            image,
            "--json",
            "hex",
            "--dry-run",
            "--source-color-index",
            "0",
        ])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("Cannot run matugen: {e}"))?;
    if !out.status.success() {
        return Err("matugen could not read the image".into());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("matugen gave no colours: {e}"))
}

fn draw(
    cr: &gtk::cairo::Context,
    w: f64,
    h: f64,
    o: &Options,
    image: Option<&gtk::gdk_pixbuf::Pixbuf>,
) {
    use gtk::prelude::GdkCairoContextExt;
    let fill = gtk::gdk::RGBA::parse(&o.fill).unwrap_or(gtk::gdk::RGBA::BLACK);
    cr.set_source_rgb(fill.red() as f64, fill.green() as f64, fill.blue() as f64);
    cr.rectangle(0., 0., w, h);
    let _ = cr.fill();
    let Some(img) = image else {
        centred_text(cr, w, h, "Choose an image below to see it here");
        return;
    };
    let (iw, ih) = (img.width() as f64, img.height() as f64);
    let (sx, sy) = match o.resize.as_str() {
        "stretch" => (w / iw, h / ih),
        "fit" => {
            let s = (w / iw).min(h / ih);
            (s, s)
        }
        "no" => (w / 1920., w / 1920.),
        _ => {
            let s = (w / iw).max(h / ih);
            (s, s)
        }
    };
    let _ = cr.save();
    cr.rectangle(0., 0., w, h);
    cr.clip();
    cr.translate((w - iw * sx) / 2., (h - ih * sy) / 2.);
    cr.scale(sx, sy);
    cr.set_source_pixbuf(img, 0., 0.);
    let _ = cr.paint();
    let _ = cr.restore();
}

/// Fill `host` with the Wallpaper page.
pub(crate) fn show(host: &gtk::Box) {
    while let Some(child) = host.first_child() {
        host.remove(&child);
    }
    let page = adw::PreferencesPage::new();
    page.set_widget_name("desktop-wallpaper");
    page.set_vexpand(true);
    host.append(&page);
    let section = super::section(PART).expect("wallpaper section");
    page.add(&super::tools_group(section));
    let options = Options::read();
    // Which monitor the image row edits: None is every monitor.
    let monitors: Vec<String> = hyprland_editor_discovery::current_session_monitors()
        .map(|s| s.monitors.into_iter().map(|m| m.name).collect())
        .unwrap_or_default();
    let scope: Rc<RefCell<Option<String>>> = Rc::default();
    // The image is decoded once at the preview's size, not at full resolution.
    let image: std::rc::Rc<std::cell::RefCell<Option<gtk::gdk_pixbuf::Pixbuf>>> =
        Default::default();
    let load = {
        let image = image.clone();
        move |path: &str| {
            *image.borrow_mut() = (!path.is_empty())
                .then(|| gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, 960, 540, true).ok())
                .flatten();
        }
    };
    load(options.image_for(None));
    let area = gtk::DrawingArea::builder()
        .content_height(260)
        .hexpand(true)
        .build();
    area.set_widget_name("wallpaper-preview");
    {
        let image = image.clone();
        area.set_draw_func(move |_, cr, w, h| {
            draw(
                cr,
                w as f64,
                h as f64,
                &Options::read(),
                image.borrow().as_ref(),
            );
        });
    }
    let preview = adw::PreferencesGroup::builder().title("Preview").build();
    preview.add(&gtk::Frame::builder().child(&area).build());
    page.add(&preview);

    let group = adw::PreferencesGroup::builder().title("Wallpaper").build();
    let monitor_row = adw::ComboRow::builder()
        .title("Monitor")
        .subtitle(if monitors.is_empty() {
            "Hyprland isn't running here, so only one image for every monitor"
        } else {
            "A monitor without its own image shows the one for all monitors"
        })
        .build();
    let mut names = vec!["All Monitors".to_owned()];
    names.extend(monitors.iter().cloned());
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    monitor_row.set_model(Some(&gtk::StringList::new(&refs)));
    monitor_row.set_sensitive(!monitors.is_empty());
    monitor_row.set_widget_name("wallpaper-monitor");
    group.add(&monitor_row);
    let file = adw::ActionRow::builder()
        .title("Image")
        .subtitle(if options.image.is_empty() {
            "None chosen"
        } else {
            options.image.as_str()
        })
        .build();
    file.set_widget_name("wallpaper-image");
    let choose = gtk::Button::builder()
        .label("Choose…")
        .valign(gtk::Align::Center)
        .build();
    file.add_suffix(&choose);
    let clear = gtk::Button::builder()
        .icon_name("edit-undo-symbolic")
        .tooltip_text("Use the image for all monitors on this one")
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    clear.add_css_class("flat");
    file.add_suffix(&clear);
    group.add(&file);
    // Show the chosen scope's image in the row and the preview.
    let refresh: Rc<dyn Fn()> = {
        let (file, area, clear, scope, load) = (
            file.downgrade(),
            area.downgrade(),
            clear.downgrade(),
            scope.clone(),
            load.clone(),
        );
        Rc::new(move || {
            let o = Options::read();
            let scope = scope.borrow().clone();
            let own = scope.as_ref().is_some_and(|m| o.outputs.contains_key(m));
            let shown = o.image_for(scope.as_deref()).to_owned();
            load(&shown);
            if let Some(f) = file.upgrade() {
                f.set_subtitle(&match (shown.is_empty(), &scope, own) {
                    (true, _, _) => "None chosen".to_owned(),
                    (false, Some(_), false) => format!("{shown} (the one for all monitors)"),
                    _ => shown.clone(),
                });
            }
            if let Some(c) = clear.upgrade() {
                c.set_visible(own);
            }
            if let Some(a) = area.upgrade() {
                a.queue_draw();
            }
        })
    };
    refresh();
    {
        let (scope, refresh, monitors) = (scope.clone(), refresh.clone(), monitors.clone());
        monitor_row.connect_selected_notify(move |r| {
            *scope.borrow_mut() = (r.selected() as usize)
                .checked_sub(1)
                .and_then(|i| monitors.get(i).cloned());
            refresh();
        });
    }
    {
        let (scope, refresh) = (scope.clone(), refresh.clone());
        clear.connect_clicked(move |_| {
            Options::set_image(scope.borrow().as_deref(), "");
            refresh();
        });
    }
    {
        let (scope, refresh) = (scope.clone(), refresh.clone());
        choose.connect_clicked(move |b| {
            let filter = gtk::FileFilter::new();
            filter.set_name(Some("Images"));
            filter.add_pixbuf_formats();
            let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            let dialog = gtk::FileDialog::builder()
                .title("Choose a Wallpaper")
                .filters(&filters)
                .build();
            let (scope, refresh) = (scope.clone(), refresh.clone());
            dialog.open(
                b.root().and_downcast::<gtk::Window>().as_ref(),
                gtk::gio::Cancellable::NONE,
                move |picked| {
                    let Some(path) = picked.ok().and_then(|f| f.path()) else {
                        return;
                    };
                    Options::set_image(scope.borrow().as_deref(), &path.display().to_string());
                    refresh();
                },
            );
        });
    }
    let redraw = {
        let area = area.downgrade();
        move || {
            if let Some(a) = area.upgrade() {
                a.queue_draw();
            }
        }
    };
    let resize = adw::ComboRow::builder()
        .title("Size")
        .model(&gtk::StringList::new(&RESIZE.map(|r| r.1)))
        .selected(
            RESIZE
                .iter()
                .position(|r| r.0 == options.resize)
                .unwrap_or(0) as u32,
        )
        .build();
    {
        let redraw = redraw.clone();
        resize.connect_selected_notify(move |r| {
            if let Some((id, _)) = RESIZE.get(r.selected() as usize) {
                Options::write("resize", json!(id));
                redraw();
            }
        });
    }
    group.add(&resize);
    let transition = adw::ComboRow::builder()
        .title("Transition")
        .model(&gtk::StringList::new(&TRANSITIONS))
        .selected(
            TRANSITIONS
                .iter()
                .position(|t| *t == options.transition)
                .unwrap_or(1) as u32,
        )
        .build();
    transition.connect_selected_notify(|r| {
        if let Some(t) = TRANSITIONS.get(r.selected() as usize) {
            Options::write("transition", json!(t));
        }
    });
    group.add(&transition);
    let duration = adw::SpinRow::with_range(0., 10., 0.1);
    duration.set_title("Transition Time (s)");
    duration.set_digits(1);
    duration.set_value(options.duration);
    duration.connect_value_notify(|r| {
        Options::write("duration", json!((r.value() * 10.).round() / 10.))
    });
    group.add(&duration);
    let fill = adw::ActionRow::builder()
        .title("Fill Colour")
        .subtitle("Shown where the image doesn't cover the screen")
        .build();
    let dialog = gtk::ColorDialog::new();
    dialog.set_with_alpha(false);
    let fill_button = gtk::ColorDialogButton::new(Some(dialog));
    if let Ok(c) = gtk::gdk::RGBA::parse(&options.fill) {
        fill_button.set_rgba(&c);
    }
    fill_button.set_valign(gtk::Align::Center);
    fill_button.connect_rgba_notify(move |b| {
        let c = b.rgba();
        let byte = |v: f32| (v * 255.).round() as u8;
        Options::write(
            "fill",
            json!(format!(
                "#{:02x}{:02x}{:02x}",
                byte(c.red()),
                byte(c.green()),
                byte(c.blue())
            )),
        );
        redraw();
    });
    fill.add_suffix(&fill_button);
    group.add(&fill);
    page.add(&group);

    let actions = adw::PreferencesGroup::new();
    let installed = client().is_some();
    let row = adw::ActionRow::builder()
        .title(if installed {
            "Set it on your desktop"
        } else {
            "Install awww to set this wallpaper"
        })
        .subtitle("The wallpaper daemon keeps it after a restart. To start the daemon with Hyprland, add: exec-once = awww-daemon")
        .build();
    let set = gtk::Button::builder()
        .label("Set Wallpaper")
        .valign(gtk::Align::Center)
        .sensitive(installed)
        .build();
    set.set_widget_name("wallpaper-set");
    set.add_css_class("suggested-action");
    row.add_suffix(&set);
    actions.add(&row);
    page.add(&actions);
    // Colours from the wallpaper (matugen): into the shared theme.
    let matugen_installed = tools::installed(&tools::MATUGEN);
    let colours = adw::ActionRow::builder()
        .title("Theme From Wallpaper")
        .subtitle(if matugen_installed {
            "Replace the desktop theme's colours with ones taken from this image (matugen)"
        } else {
            "Install matugen to take the desktop theme's colours from the wallpaper"
        })
        .build();
    let take = gtk::Button::builder()
        .label("Use Colours")
        .valign(gtk::Align::Center)
        .sensitive(matugen_installed)
        .build();
    take.set_widget_name("wallpaper-colours");
    colours.add_suffix(&take);
    actions.add(&colours);
    {
        let scope = scope.clone();
        take.connect_clicked(move |b| {
            let image = Options::read()
                .image_for(scope.borrow().as_deref())
                .to_owned();
            if image.is_empty() {
                toast(b, "Choose an image first");
                return;
            }
            // Keep the theme light or dark as it is now.
            let dark = theme::with(|c| {
                gtk::gdk::RGBA::parse(&c.design.theme.background).map_or(true, |c| {
                    0.2126 * c.red() + 0.7152 * c.green() + 0.0722 * c.blue() < 0.5
                })
            });
            let anchor = b.downgrade();
            b.set_sensitive(false);
            gtk::glib::spawn_future_local(async move {
                let result = gtk::gio::spawn_blocking(move || matugen(&image))
                    .await
                    .unwrap_or_else(|_| Err("matugen failed".into()));
                let text = match result.map(|json| matugen_colours(&json, dark)) {
                    Ok(Some(c)) => {
                        theme::with(|cur| {
                            let t = &mut cur.design.theme;
                            for (field, value) in [
                                &mut t.background,
                                &mut t.surface,
                                &mut t.text,
                                &mut t.muted,
                                &mut t.accent,
                                &mut t.accent_text,
                                &mut t.urgent,
                                &mut t.success,
                                &mut t.border,
                            ]
                            .into_iter()
                            .zip(c)
                            {
                                *field = value;
                            }
                        });
                        theme::save_later();
                        "The desktop theme's colours now come from the wallpaper".to_owned()
                    }
                    Ok(None) => "matugen's output had no colour scheme".to_owned(),
                    Err(e) => e,
                };
                if let Some(b) = anchor.upgrade() {
                    b.set_sensitive(true);
                    toast(&b, &text);
                }
            });
        });
    }
    set.connect_clicked(|b| {
        let text = match set_now(&Options::read()) {
            Ok(()) => "Wallpaper set".to_owned(),
            Err(e) => e,
        };
        toast(b, &text);
    });
}

/// `path` scaled to cover `w` × `h` and cropped to it (centred), or `None`
/// when it cannot be read. The last few results are kept, so previews that
/// redraw often decode each picture once per size.
pub(crate) fn cover_pixbuf(
    path: &std::path::Path,
    w: i32,
    h: i32,
) -> Option<gtk::gdk_pixbuf::Pixbuf> {
    type Cached = (
        std::path::PathBuf,
        i32,
        i32,
        Option<gtk::gdk_pixbuf::Pixbuf>,
    );
    thread_local! {
        static CACHE: std::cell::RefCell<Vec<Cached>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    if w < 1 || h < 1 {
        return None;
    }
    if let Some(hit) = CACHE.with(|c| {
        c.borrow()
            .iter()
            .find(|(p, cw, ch, _)| p == path && *cw == w && *ch == h)
            .map(|e| e.3.clone())
    }) {
        return hit;
    }
    let made = (|| {
        let full = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, w * 2, h * 2, true).ok()?;
        let f =
            (f64::from(w) / f64::from(full.width())).max(f64::from(h) / f64::from(full.height()));
        let (sw, sh) = (
            ((f64::from(full.width()) * f).ceil() as i32).max(w),
            ((f64::from(full.height()) * f).ceil() as i32).max(h),
        );
        let scaled = full.scale_simple(sw, sh, gtk::gdk_pixbuf::InterpType::Bilinear)?;
        Some(scaled.new_subpixbuf((sw - w) / 2, (sh - h) / 2, w, h))
    })();
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        c.push((path.to_path_buf(), w, h, made.clone()));
        if c.len() > 16 {
            c.remove(0);
        }
    });
    made
}

/// `text` centred in a `w` × `h` area, as an empty preview's caption.
pub(crate) fn centred_text(cr: &gtk::cairo::Context, w: f64, h: f64, text: &str) {
    cr.set_source_rgba(1., 1., 1., 0.6);
    cr.set_font_size(15.);
    if let Ok(ext) = cr.text_extents(text) {
        cr.move_to(
            (w - ext.width()) / 2. - ext.x_bearing(),
            (h - ext.height()) / 2. - ext.y_bearing(),
        );
        let _ = cr.show_text(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monitors_get_their_own_img_call_after_the_shared_one() {
        let mut o = Options {
            image: "/all.png".into(),
            outputs: Default::default(),
            transition: "fade".into(),
            duration: 1.,
            resize: "crop".into(),
            fill: "#000000".into(),
        };
        o.outputs.insert("DP-1".into(), "/left.png".into());
        let calls = img_calls(&o);
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0][1], "/all.png");
        assert!(!calls[0].contains(&"--outputs".to_owned()));
        assert_eq!(calls[1][..4], ["img", "/left.png", "--outputs", "DP-1"]);
        assert_eq!(o.image_for(Some("DP-1")), "/left.png");
        assert_eq!(o.image_for(Some("HDMI-A-1")), "/all.png");
    }
    #[test]
    fn matugen_schemes_become_theme_colours() {
        let role =
            |d: &str, l: &str| serde_json::json!({"dark": {"color": d}, "light": {"color": l}});
        let mut colors = serde_json::Map::new();
        for r in [
            "surface",
            "surface_container_high",
            "on_surface",
            "on_surface_variant",
            "primary",
            "on_primary",
            "error",
            "tertiary",
            "outline_variant",
        ] {
            colors.insert(r.into(), role("#111111", "#eeeeee"));
        }
        colors.insert("primary".into(), role("#b6c4ff", "#4d5c92"));
        let json = serde_json::json!({ "colors": colors });
        assert_eq!(matugen_colours(&json, true).unwrap()[4], "#b6c4ff");
        assert_eq!(matugen_colours(&json, false).unwrap()[4], "#4d5c92");
        assert!(matugen_colours(&serde_json::json!({}), true).is_none());
    }
    #[test]
    fn img_arguments_follow_awwws_cli() {
        let o = Options {
            image: "/w/a b.png".into(),
            outputs: Default::default(),
            transition: "wave".into(),
            duration: 1.5,
            resize: "fit".into(),
            fill: "#102030".into(),
        };
        assert_eq!(
            img_args(&o, &o.image, None),
            [
                "img",
                "/w/a b.png",
                "--transition-type",
                "wave",
                "--transition-duration",
                "1.5",
                "--resize",
                "fit",
                "--fill-color",
                "102030ff"
            ]
        );
    }
    #[test]
    fn the_preview_draws_with_and_without_an_image() {
        let surface =
            gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 320, 180).unwrap();
        let cr = gtk::cairo::Context::new(&surface).unwrap();
        let pixbuf =
            gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 64, 32)
                .unwrap();
        for resize in RESIZE {
            let o = Options {
                image: String::new(),
                outputs: Default::default(),
                transition: "fade".into(),
                duration: 1.,
                resize: resize.0.into(),
                fill: "#000000".into(),
            };
            draw(&cr, 320., 180., &o, Some(&pixbuf));
            draw(&cr, 320., 180., &o, None);
        }
    }
}
