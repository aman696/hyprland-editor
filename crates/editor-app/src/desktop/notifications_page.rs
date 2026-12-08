//! The Notifications section: swaync popups from the shared theme. Design
//! cards, a drawn preview, the part's own overrides, Try (a temporary swaync
//! with the trial files, plus a test notification) and Apply.
use super::{run, swaync, theme, toast, token_rows, tools};
use adw::prelude::*;
use std::{path::PathBuf, rc::Rc};

const PART: &str = "notifications";
const LOOK: [&str; 14] = [
    "background",
    "opacity",
    "surface",
    "text",
    "muted",
    "accent",
    "accent_text",
    "urgent",
    "border",
    "radius",
    "border_width",
    "padding",
    "font",
    "font_size",
];

fn design_id() -> String {
    theme::with(|c| c.design.parts.get(PART).and_then(|p| p.design.clone()))
        .unwrap_or_else(|| "card".into())
}

fn dir() -> PathBuf {
    run::config_path("swaync").unwrap_or_else(|| PathBuf::from("swaync"))
}

fn origin(path: &std::path::Path) -> Option<hyprland_editor_core::source::SourceIdentity> {
    hyprland_editor_core::storage::read_source(path)
        .ok()
        .map(|c| c.identity)
}

/// The two files for the current design: (config.json, style.css).
fn files() -> (String, String) {
    let existing = std::fs::read_to_string(dir().join("config.json")).unwrap_or_default();
    let id = design_id();
    (
        swaync::config(&existing, &id),
        swaync::css(&id, &theme::resolved(PART)),
    )
}

fn test_notification() {
    let _ = run::spawn_once(
        "notify-send",
        &[
            "--app-name=Hyprland Editor",
            "Notification preview",
            "This is how notifications look with this design.",
        ],
    );
}

type Undo = Box<dyn Fn() -> Result<(), String>>;

/// Write two files into `dir` (backups first); on a failure the first is put back.
pub(crate) fn apply_pair(dir: &std::path::Path, files: [(&str, &str); 2]) -> Result<Undo, String> {
    let mut steps = Vec::new();
    for (name, text) in files {
        let path = dir.join(name);
        match run::write_config(&path, origin(&path).as_ref(), text) {
            Ok(w) => steps.push((path, w.backup, w.identity)),
            Err(e) => {
                for (path, backup, identity) in steps.iter().rev() {
                    let _ = match backup {
                        Some(b) => crate::replace::Target::new(identity).undo(b),
                        None => std::fs::remove_file(path).map_err(|e| e.to_string()),
                    };
                }
                return Err(e);
            }
        }
    }
    Ok(Box::new(move || {
        for (path, backup, identity) in &steps {
            match backup {
                Some(b) => crate::replace::Target::new(identity).undo(b)?,
                None => std::fs::remove_file(path).map_err(|e| e.to_string())?,
            }
        }
        Ok(())
    }))
}

/// Apply the notifications now (Apply Whole Desktop) and reload swaync.
pub(crate) fn apply_now() -> Result<Undo, String> {
    run::stop_trial("swaync");
    let (config, css) = files();
    let had_config = dir().join("config.json").exists();
    let undo = apply_pair(&dir(), [("config.json", &config), ("style.css", &css)])?;
    if had_config || !run::is_running("swaync") {
        reload();
    } else {
        // swaync chooses its config file when it starts and reloads that same
        // file, so one started before this config.json existed keeps the
        // system default: start it again to pick up the new file.
        run::restart("swaync")?;
    }
    Ok(Box::new(move || {
        undo()?;
        reload();
        Ok(())
    }))
}

fn reload() {
    let _ = run::spawn_once("swaync-client", &["-R"]);
    let _ = run::spawn_once("swaync-client", &["-rs"]);
}

fn write_trial() -> Result<Vec<String>, String> {
    let trial = run::trial_dir("swaync")?;
    let (config, css) = files();
    let (c, s) = (trial.join("config.json"), trial.join("style.css"));
    std::fs::write(&c, config).map_err(|e| e.to_string())?;
    std::fs::write(&s, css).map_err(|e| e.to_string())?;
    Ok(vec![
        "-c".into(),
        c.display().to_string(),
        "-s".into(),
        s.display().to_string(),
    ])
}

/// Fill `host` with the Notifications page.
pub(crate) fn show(host: &gtk::Box) {
    while let Some(child) = host.first_child() {
        host.remove(&child);
    }
    let page = adw::PreferencesPage::new();
    page.set_widget_name("desktop-notifications");
    page.set_vexpand(true);
    host.append(&page);
    let section = super::section(PART).expect("notifications section");
    page.add(&super::tools_group(section));
    let installed = tools::installed(&tools::SWAYNC);

    let area = gtk::DrawingArea::builder()
        .content_height(220)
        .hexpand(true)
        .build();
    area.set_widget_name("notifications-preview");
    area.set_draw_func(|_, cr, w, h| {
        swaync::draw(cr, w as f64, h as f64, &design_id(), &theme::resolved(PART));
    });
    let changed: Rc<dyn Fn()> = {
        let area = area.downgrade();
        Rc::new(move || {
            if let Some(a) = area.upgrade() {
                a.queue_draw();
            }
            theme::save_later();
            // A running trial follows: new files, then swaync reloads its CSS.
            if run::trial_running("swaync") && write_trial().is_ok() {
                let _ = run::spawn_once("swaync-client", &["-R"]);
                let _ = run::spawn_once("swaync-client", &["-rs"]);
            }
        })
    };

    let designs = adw::PreferencesGroup::builder()
        .title("Design")
        .description("Popup layouts in your desktop theme. The notifications' own changes below apply on top.")
        .build();
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(3)
        .row_spacing(8)
        .column_spacing(8)
        .build();
    let current = design_id();
    let mut lead: Option<gtk::ToggleButton> = None;
    for design in &swaync::DESIGNS {
        let thumb = gtk::DrawingArea::builder()
            .content_width(160)
            .content_height(90)
            .build();
        let id = design.id;
        thumb.set_draw_func(move |_, cr, w, h| {
            swaync::draw(cr, w as f64, h as f64, id, &theme::resolved(PART));
        });
        let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
        content.append(&thumb);
        content.append(&gtk::Label::new(Some(design.title)));
        let button = gtk::ToggleButton::builder()
            .child(&content)
            .tooltip_text(design.summary)
            .active(id == current)
            .build();
        button.add_css_class("flat");
        button.set_widget_name(&format!("notifications-design-{id}"));
        button.set_group(lead.as_ref());
        lead.get_or_insert_with(|| button.clone());
        let changed = changed.clone();
        button.connect_clicked(move |b| {
            if b.is_active() && design_id() != id {
                theme::with(|c| {
                    let part = c.design.part(PART);
                    part.design = Some(id.into());
                    part.program = Some("swaync".into());
                });
                changed();
            }
        });
        flow.append(&button);
    }
    designs.add(&flow);
    page.add(&designs);

    let preview = adw::PreferencesGroup::builder()
        .title("Preview")
        .description("Drawn here, whether or not swaync is installed.")
        .build();
    preview.add(&gtk::Frame::builder().child(&area).build());
    page.add(&preview);

    let actions = adw::PreferencesGroup::new();
    let row = adw::ActionRow::builder()
        .title(if installed {
            "Try it on your desktop"
        } else {
            "Install SwayNotificationCenter to try or apply these notifications"
        })
        .subtitle(format!(
            "Apply writes style.css and the popup position in {}/config.json (other settings stay; both backed up first).",
            crate::presentation::tilde(&dir().display().to_string())
        ))
        .build();
    let try_button = gtk::ToggleButton::builder()
        .label(super::bar_page::try_label(run::trial_running("swaync")))
        .tooltip_text("Run a temporary swaync with this design and show a test notification (yours is paused until you stop)")
        .valign(gtk::Align::Center)
        .active(run::trial_running("swaync"))
        .sensitive(installed)
        .build();
    try_button.set_widget_name("notifications-try");
    let test = gtk::Button::builder()
        .icon_name("mail-send-symbolic")
        .tooltip_text("Send a test notification")
        .valign(gtk::Align::Center)
        .build();
    test.add_css_class("flat");
    let apply = gtk::Button::builder()
        .label("Apply")
        .valign(gtk::Align::Center)
        .sensitive(installed)
        .build();
    apply.set_widget_name("notifications-apply");
    apply.add_css_class("suggested-action");
    row.add_suffix(&test);
    row.add_suffix(&try_button);
    row.add_suffix(&apply);
    actions.add(&row);
    page.add(&actions);
    test.connect_clicked(|_| test_notification());
    try_button.connect_toggled(|b| {
        b.set_label(super::bar_page::try_label(b.is_active()));
        if !b.is_active() {
            run::stop_trial("swaync");
            return;
        }
        match write_trial().and_then(|args| run::start_trial("swaync", &args)) {
            Ok(()) => {
                gtk::glib::timeout_add_local_once(
                    std::time::Duration::from_millis(800),
                    test_notification,
                );
            }
            Err(e) => {
                toast(b, &e);
                b.set_active(false);
            }
        }
    });
    {
        let try_button = try_button.downgrade();
        apply.connect_clicked(move |b| {
            if let Some(t) = try_button.upgrade() {
                t.set_active(false);
            }
            let (config, css) = files();
            match apply_pair(&dir(), [("config.json", &config), ("style.css", &css)]) {
                Ok(undo) => {
                    let _ = run::spawn_once("swaync-client", &["-R"]);
                    let _ = run::spawn_once("swaync-client", &["-rs"]);
                    if let Some(t) = toast(b, "Notifications applied and swaync reloaded") {
                        t.set_button_label(Some("Undo"));
                        let anchor = b.downgrade();
                        t.connect_button_clicked(move |_| {
                            let text = match undo() {
                                Ok(()) => {
                                    let _ = run::spawn_once("swaync-client", &["-R"]);
                                    let _ = run::spawn_once("swaync-client", &["-rs"]);
                                    "Your previous swaync files are back".to_owned()
                                }
                                Err(e) => e,
                            };
                            if let Some(a) = anchor.upgrade() {
                                toast(&a, &text);
                            }
                        });
                    }
                }
                Err(e) => {
                    toast(b, &e);
                }
            }
        });
    }

    let look = adw::PreferencesGroup::builder()
        .title("Look")
        .description("From the shared theme. A change here applies to notifications only; reset it to follow the theme again.")
        .build();
    let tokens = theme::resolved(PART);
    for key in LOOK {
        if let Some(token) = theme::token_info(key) {
            let value = tokens.get(key).unwrap_or_default();
            look.add(&token_rows::row(
                token,
                &value,
                token_rows::Binding::part(PART, key, changed.clone()),
            ));
        }
    }
    page.add(&look);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn apply_writes_both_files_and_undo_restores_them() {
        let dir = std::env::temp_dir().join(format!("hye-swaync-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.json"), "{\"timeout\": 3}\n").unwrap();
        let config = swaync::config("{\"timeout\": 3}", "card");
        let undo =
            apply_pair(&dir, [("config.json", &config), ("style.css", "/* x */\n")]).unwrap();
        assert!(std::fs::read_to_string(dir.join("config.json"))
            .unwrap()
            .contains("positionX"));
        assert!(dir.join("style.css").exists());
        undo().unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("config.json")).unwrap(),
            "{\"timeout\": 3}\n"
        );
        assert!(!dir.join("style.css").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
