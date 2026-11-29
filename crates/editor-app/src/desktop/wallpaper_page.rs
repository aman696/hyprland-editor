//! The Wallpaper section: an image and its transition, set with awww (swww's
//! new name; the old `swww` binary works the same). Options checked against
//! awww 0.12.1's CLI. The choice is kept in the design file; the daemon
//! restores the last image itself, so starting `awww-daemon` with Hyprland is
//! all that's needed after that.
use super::{run, theme, toast, tools};
use adw::prelude::*;
use serde_json::{json, Value};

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
    pub image: String,
    pub transition: String,
    pub duration: f64,
    pub resize: String,
    pub fill: String,
}

impl Options {
    fn read() -> Options {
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
            transition: s("transition", "fade"),
            duration: o.get("duration").and_then(Value::as_f64).unwrap_or(1.5),
            resize: s("resize", "crop"),
            fill: s("fill", "#000000"),
        }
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
fn client() -> Option<&'static str> {
    [tools::AWWW, tools::SWWW]
        .into_iter()
        .find(tools::installed)
        .map(|t| t.binary)
}

/// `<client> img …` arguments for `o`.
pub(crate) fn img_args(o: &Options) -> Vec<String> {
    let fill = theme::hex(&o.fill).map_or_else(|| "000000".into(), |(h, _)| h[1..].to_owned());
    vec![
        "img".into(),
        o.image.clone(),
        "--transition-type".into(),
        o.transition.clone(),
        "--transition-duration".into(),
        format!("{}", o.duration),
        "--resize".into(),
        o.resize.clone(),
        "--fill-color".into(),
        format!("{fill}ff"),
    ]
}

/// Set the wallpaper now, starting the daemon first if it isn't running.
fn set_now(o: &Options) -> Result<(), String> {
    let client = client().ok_or("Install awww to set the wallpaper")?;
    if o.image.is_empty() {
        return Err("Choose an image first".into());
    }
    let daemon = format!("{client}-daemon");
    if !run::is_running(&daemon) {
        run::spawn_once(&daemon, &[])?;
        // The daemon needs a moment to create its socket.
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    let args = img_args(o);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    run::spawn_once(client, &args)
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
        cr.set_source_rgba(1., 1., 1., 0.6);
        cr.set_font_size(13.);
        cr.move_to(12., h / 2.);
        let _ = cr.show_text("Choose an image");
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
    load(&options.image);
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
    group.add(&file);
    {
        let (file, area) = (file.downgrade(), area.downgrade());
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
            let (file, area, load) = (file.clone(), area.clone(), load.clone());
            dialog.open(
                b.root().and_downcast::<gtk::Window>().as_ref(),
                gtk::gio::Cancellable::NONE,
                move |picked| {
                    let Some(path) = picked.ok().and_then(|f| f.path()) else {
                        return;
                    };
                    let path = path.display().to_string();
                    Options::write("image", json!(path));
                    load(&path);
                    if let Some(f) = file.upgrade() {
                        f.set_subtitle(&path);
                    }
                    if let Some(a) = area.upgrade() {
                        a.queue_draw();
                    }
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
    set.connect_clicked(|b| {
        let text = match set_now(&Options::read()) {
            Ok(()) => "Wallpaper set".to_owned(),
            Err(e) => e,
        };
        toast(b, &text);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn img_arguments_follow_awwws_cli() {
        let o = Options {
            image: "/w/a b.png".into(),
            transition: "wave".into(),
            duration: 1.5,
            resize: "fit".into(),
            fill: "#102030".into(),
        };
        assert_eq!(
            img_args(&o),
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
