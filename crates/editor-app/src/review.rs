//! Headless review material for CI: real-window screenshots (`--ui-tour <dir>`) and
//! animation preview frames for every scenario (`--preview-frames <dir>`).
use crate::{preview, studio, theme};
use adw::prelude::*;
use gtk::glib;
use hyprland_editor_core::{animation::Draft, BASELINE};
use std::{path::PathBuf, time::Duration};

fn walk(root: &gtk::Widget, found: &mut dyn FnMut(&gtk::Widget) -> bool) -> bool {
    if found(root) {
        return true;
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        if walk(&c, found) {
            return true;
        }
        child = c.next_sibling();
    }
    false
}
fn find(root: &impl IsA<gtk::Widget>, pred: impl Fn(&gtk::Widget) -> bool) -> Option<gtk::Widget> {
    let mut hit = None;
    walk(root.upcast_ref(), &mut |w| {
        if pred(w) {
            hit = Some(w.clone());
            true
        } else {
            false
        }
    });
    hit
}

fn capture(widget: &impl IsA<gtk::Widget>, path: PathBuf) {
    let w = widget.upcast_ref::<gtk::Widget>();
    let paintable = gtk::WidgetPaintable::new(Some(w));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, w.width() as f64, w.height() as f64);
    let (Some(node), Some(native)) = (snapshot.to_node(), w.native()) else {
        eprintln!("capture failed: {}", path.display());
        return;
    };
    let Some(renderer) = native.renderer() else {
        return;
    };
    match renderer.render_texture(&node, None).save_to_png(&path) {
        Ok(()) => println!("saved {}", path.display()),
        Err(e) => eprintln!("capture failed: {}: {e}", path.display()),
    }
}

async fn settle(ms: u64) {
    glib::timeout_future(Duration::from_millis(ms)).await;
}

fn studio_window() -> Option<gtk::Window> {
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| w.title().as_deref() == Some("Animation Studio"))
}

fn select_node(win: &gtk::Window, node: &str) {
    if let Some(row) = find(win, |w| {
        w.is::<gtk::ListBoxRow>() && w.widget_name() == node
    }) {
        let row = row.downcast::<gtk::ListBoxRow>().unwrap();
        if let Some(list) = row.parent().and_downcast::<gtk::ListBox>() {
            list.select_row(Some(&row));
        }
    }
}

fn click_label(win: &impl IsA<gtk::Widget>, label: &str) {
    if let Some(b) = find(win, |w| {
        w.downcast_ref::<gtk::Button>()
            .is_some_and(|b| b.label().as_deref() == Some(label))
    }) {
        b.downcast::<gtk::Button>().unwrap().emit_clicked();
    }
}

pub fn tour(dir: PathBuf) {
    std::fs::create_dir_all(&dir).expect("create screenshot directory");
    let app = adw::Application::builder()
        .application_id("io.github.aman696.HyprlandEditor.Review")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_startup(|_| theme::install());
    app.connect_activate(move |app| {
        let win = super::build(app);
        win.set_default_size(1280, 820);
        let dir = dir.clone();
        let app = app.clone();
        glib::spawn_future_local(async move {
            settle(900).await;
            capture(&win, dir.join("01-home.png"));

            if let Some(search) = find(&win, |w| w.widget_name() == "settings-search") {
                search
                    .downcast::<gtk::SearchEntry>()
                    .unwrap()
                    .set_text("rounding");
            }
            settle(400).await;
            if let Some(list) = find(&win, |w| {
                w.is::<gtk::ListView>() && w.has_css_class("navigation-sidebar")
            }) {
                let list = list.downcast::<gtk::ListView>().unwrap();
                if let Some(sel) = list.model().and_downcast::<gtk::SingleSelection>() {
                    sel.set_selected(gtk::INVALID_LIST_POSITION);
                    sel.set_selected(0);
                }
            }
            settle(500).await;
            capture(&win, dir.join("02-setting-editor.png"));

            WidgetExt::activate_action(&win, "win.animation-studio", None).ok();
            settle(1200).await;
            let Some(studio) = studio_window() else {
                eprintln!("Animation Studio did not open");
                app.quit();
                return;
            };
            studio.set_default_size(1380, 880);
            settle(1000).await;
            capture(&studio, dir.join("03-studio-windows.png"));
            select_node(&studio, "workspaces");
            settle(900).await;
            capture(&studio, dir.join("04-studio-workspaces.png"));
            click_label(&studio, "Bouncy");
            select_node(&studio, "windowsIn");
            settle(900).await;
            capture(&studio, dir.join("05-studio-bouncy-profile.png"));
            select_node(&studio, "borderangle");
            settle(700).await;
            capture(&studio, dir.join("06-studio-borderangle.png"));
            studio.close();
            settle(300).await;
            win.set_default_size(380, 760);
            settle(800).await;
            capture(&win, dir.join("07-narrow-window.png"));
            app.quit();
        });
    });
    app.run_with_args(&["hyprland-editor"]);
}

/// Render the simulated preview of every scenario for a few profiles, one PNG per frame.
pub fn frames(dir: PathBuf) {
    let (w, h) = (480, 270);
    let profiles: [(&str, Draft); 3] = [
        ("default", Draft::default()),
        ("smooth", studio::profile("Smooth")),
        ("bouncy", studio::profile("Bouncy")),
    ];
    for scenario in preview::Scenario::ALL {
        for (name, draft) in &profiles {
            let Some(anims) = studio::scenario_anims(draft, BASELINE, scenario) else {
                continue;
            };
            let cycle = preview::timeline(scenario, &anims).cycle().min(6000.);
            let out = dir.join(format!("{}-{name}", scenario.slug()));
            std::fs::create_dir_all(&out).expect("create frame directory");
            let mut t = 0.;
            let mut index = 0;
            while t < cycle {
                let mut surface =
                    gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, w, h).unwrap();
                {
                    let cr = gtk::cairo::Context::new(&surface).unwrap();
                    preview::draw(
                        &cr,
                        w as f64,
                        h as f64,
                        &preview::Frame {
                            scenario,
                            anims: &anims,
                            t,
                        },
                    );
                }
                surface.flush();
                let stride = surface.stride() as usize;
                let data = surface.data().unwrap().to_vec();
                let texture = gtk::gdk::MemoryTexture::new(
                    w,
                    h,
                    gtk::gdk::MemoryFormat::B8g8r8a8Premultiplied,
                    &glib::Bytes::from_owned(data),
                    stride,
                );
                texture
                    .save_to_png(out.join(format!("f{index:04}.png")))
                    .expect("save frame");
                index += 1;
                t += 40.;
            }
            println!("{}: {index} frames", out.display());
        }
    }
}
