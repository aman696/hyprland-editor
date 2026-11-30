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
            // The grouped settings pages.
            if let Some(stack) = find(&win, |w| w.is::<adw::ViewStack>()) {
                let stack = stack.downcast::<adw::ViewStack>().unwrap();
                for (name, file) in [
                    ("appearance", "01a-appearance.png"),
                    ("animations", "01d-animations.png"),
                    ("layout", "01b-layout.png"),
                    ("input", "01c-input.png"),
                    ("lockscreen", "01e-lockscreen.png"),
                    ("theme", "01f0-theme.png"),
                    ("bar", "01f-bar.png"),
                    ("launcher", "01g-launcher.png"),
                    ("notifications", "01h-notifications.png"),
                    ("wallpaper", "01i-wallpaper.png"),
                    ("power", "01j-power.png"),
                ] {
                    stack.set_visible_child_name(name);
                    settle(700).await;
                    capture(&win, dir.join(file));
                }
                // Custom designs: a bar fitted to the canvas, then at 100 %.
                stack.set_visible_child_name("custom");
                settle(700).await;
                capture(&win, dir.join("01k-custom.png"));
                if let Some(add) = find(&win, |w| w.widget_name() == "custom-add-bar") {
                    add.downcast::<adw::ActionRow>()
                        .unwrap()
                        .emit_by_name::<()>("activated", &[]);
                    settle(700).await;
                    capture(&win, dir.join("01k1-custom-bar.png"));
                    if let Some(zoom) = find(&win, |w| w.widget_name() == "custom-zoom-100") {
                        zoom.downcast::<gtk::ToggleButton>()
                            .unwrap()
                            .set_active(true);
                        settle(700).await;
                        capture(&win, dir.join("01k2-custom-bar-100.png"));
                    }
                }
                stack.set_visible_child_name("overview");
                settle(300).await;
            }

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
            // Every editor the home page opens, as a first-time user sees it.
            for (i, action) in [
                "bindings",
                "rules",
                "workspaces",
                "monitors",
                "devices",
                "gestures",
                "animations",
                "session",
            ]
            .into_iter()
            .enumerate()
            {
                let before: Vec<_> = gtk::Window::list_toplevels();
                WidgetExt::activate_action(&win, &format!("win.{action}"), None).ok();
                settle(900).await;
                let opened = gtk::Window::list_toplevels()
                    .into_iter()
                    .filter(|w| !before.contains(w))
                    .filter_map(|w| w.downcast::<gtk::Window>().ok())
                    .find(|w| w.is_visible());
                match opened {
                    Some(editor) => {
                        capture(
                            &editor,
                            dir.join(format!("{:02}-editor-{action}.png", 10 + i)),
                        );
                        editor.destroy();
                    }
                    None => eprintln!("{action}: no editor window opened"),
                }
                settle(200).await;
            }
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
                let surface =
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
                save_png(surface, &out.join(format!("f{index:04}.png")));
                index += 1;
                t += 40.;
            }
            println!("{}: {index} frames", out.display());
        }
    }
    settings_frames(&dir);
}

fn save_png(mut surface: gtk::cairo::ImageSurface, path: &std::path::Path) {
    surface.flush();
    let (w, h) = (surface.width(), surface.height());
    let stride = surface.stride() as usize;
    let data = surface.data().unwrap().to_vec();
    let texture = gtk::gdk::MemoryTexture::new(
        w,
        h,
        gtk::gdk::MemoryFormat::B8g8r8a8Premultiplied,
        &glib::Bytes::from_owned(data),
        stride,
    );
    texture.save_to_png(path).expect("save frame");
}

/// One before → after loop per previewed setting: defaults against an example
/// value, with the settings it depends on set in both.
fn settings_frames(dir: &std::path::Path) {
    use crate::settings_preview::{Look, COVERED};
    use hyprland_editor_core::Value;
    let gradient = |colors: &[u32], angle| Value::Gradient {
        colors: colors.to_vec(),
        angle,
    };
    type Example<'a> = (&'a str, Value, &'a [(&'a str, Value)]);
    let examples: [Example; 19] = [
        ("general:gaps_in", Value::CssGap([15; 4]), &[]),
        ("general:gaps_out", Value::CssGap([60; 4]), &[]),
        ("general:border_size", Value::Int(6), &[]),
        (
            "general:col.active_border",
            gradient(&[0xff33ccff, 0xff00ff99], 45.),
            &[("general:border_size", Value::Int(4))],
        ),
        (
            "general:col.inactive_border",
            gradient(&[0xffff5577], 0.),
            &[("general:border_size", Value::Int(4))],
        ),
        ("decoration:rounding", Value::Int(20), &[]),
        ("decoration:active_opacity", Value::Float(0.75), &[]),
        ("decoration:inactive_opacity", Value::Float(0.6), &[]),
        ("decoration:dim_inactive", Value::Bool(true), &[]),
        (
            "decoration:dim_strength",
            Value::Float(0.8),
            &[
                ("decoration:dim_inactive", Value::Bool(true)),
                ("decoration:dim_strength", Value::Float(0.2)),
            ],
        ),
        (
            "decoration:blur:enabled",
            Value::Bool(false),
            &[("decoration:inactive_opacity", Value::Float(0.7))],
        ),
        (
            "decoration:blur:size",
            Value::Int(16),
            &[
                ("decoration:inactive_opacity", Value::Float(0.7)),
                ("decoration:blur:size", Value::Int(2)),
            ],
        ),
        (
            "decoration:shadow:enabled",
            Value::Bool(false),
            &[("decoration:shadow:range", Value::Int(30))],
        ),
        ("decoration:shadow:range", Value::Int(40), &[]),
        (
            "decoration:shadow:color",
            Value::Color(0xff33ccff),
            &[("decoration:shadow:range", Value::Int(30))],
        ),
        ("general:layout", Value::String("master".into()), &[]),
        (
            "master:mfact",
            Value::Float(0.75),
            &[("general:layout", Value::String("master".into()))],
        ),
        ("dwindle:default_split_ratio", Value::Float(1.5), &[]),
        (
            "master:orientation",
            Value::String("center".into()),
            &[("general:layout", Value::String("master".into()))],
        ),
    ];
    let catalogue = hyprland_editor_core::catalogue();
    for (id, value, base) in examples {
        assert!(COVERED.contains(&id));
        let before: std::collections::BTreeMap<String, Value> = base
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        let mut after = before.clone();
        after.insert(id.into(), value);
        let (before, after) = (
            Look::of(&before, &catalogue, BASELINE),
            Look::of(&after, &catalogue, BASELINE),
        );
        let slug = id.replace([':', '.'], "-");
        settings_loop(&dir.join(format!("settings-{slug}")), &before, &after, id);
    }
    // A window rule making the fourth window float at 60% × 60%, 85% opaque.
    let base = Look::of(&Default::default(), &catalogue, BASELINE);
    let mut after = base.clone();
    after.target = crate::settings_preview::Target {
        float: 1.,
        size: [0.6, 0.6],
        opacity: 0.85,
        ..Default::default()
    };
    settings_loop(
        &dir.join("settings-window-rule-float"),
        &base,
        &after,
        "window rule float, size 60%, opacity 0.85",
    );
    // A window rule giving the fourth window its own decoration.
    let mut after = base.clone();
    after.target = crate::settings_preview::Target {
        border: Some(6.),
        rounding: Some(0.),
        color: Some([0.95, 0.35, 0.3, 1.]),
        no_shadow: true,
        dim_around: 1.,
        ..Default::default()
    };
    settings_loop(
        &dir.join("settings-window-rule-decoration"),
        &base,
        &after,
        "window rule border 6, red, square, dim around",
    );
}

fn settings_loop(
    out: &std::path::Path,
    before: &crate::settings_preview::Look,
    after: &crate::settings_preview::Look,
    label: &str,
) {
    use crate::settings_preview::{draw, phase, Look};
    let (w, h) = (480, 270);
    std::fs::create_dir_all(out).expect("create frame directory");
    for index in 0..100 {
        let surface = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, w, h).unwrap();
        {
            let cr = gtk::cairo::Context::new(&surface).unwrap();
            let (p, caption) = phase(index as f64 * 0.04);
            draw(
                &cr,
                w as f64,
                h as f64,
                &Look::mix(before, after, p),
                &format!("{label}: {caption}"),
            );
        }
        save_png(surface, &out.join(format!("f{index:04}.png")));
    }
    println!("{}: 100 frames", out.display());
}
