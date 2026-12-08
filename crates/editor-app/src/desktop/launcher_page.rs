//! The Launcher section: rofi themes from the shared theme. Design cards, a
//! drawn preview, the launcher's own overrides, Try (opens rofi with the
//! trial theme) and Apply (writes the theme and selects it in config.rasi).
use super::{rofi, run, theme, toast, token_rows, tools};
use adw::prelude::*;
use std::{path::PathBuf, rc::Rc};

/// Tokens the launcher's Look rows show.
const LOOK: [&str; 13] = [
    "background",
    "opacity",
    "surface",
    "text",
    "muted",
    "accent",
    "accent_text",
    "border",
    "radius",
    "border_width",
    "padding",
    "font",
    "font_size",
];

fn design_id() -> String {
    theme::with(|c| {
        c.design
            .parts
            .get("launcher")
            .and_then(|p| p.design.clone())
    })
    .unwrap_or_else(|| "centred".into())
}

fn rasi() -> String {
    rofi::rasi(&design_id(), &theme::resolved("launcher"))
}

fn rofi_dir() -> PathBuf {
    run::config_path("rofi").unwrap_or_else(|| PathBuf::from("rofi"))
}

/// The file Apply writes and `config.rasi` selects.
pub(crate) fn theme_path() -> PathBuf {
    rofi_dir().join("hyprland-editor.rasi")
}

fn origin(path: &std::path::Path) -> Option<hyprland_editor_core::source::SourceIdentity> {
    hyprland_editor_core::storage::read_source(path)
        .ok()
        .map(|c| c.identity)
}

type Undo = Box<dyn Fn() -> Result<(), String>>;

/// Write the theme and point config.rasi at it, both backed up first.
pub(crate) fn apply_files(
    theme_file: &std::path::Path,
    config: &std::path::Path,
) -> Result<Undo, String> {
    let written = run::write_config(theme_file, origin(theme_file).as_ref(), &rasi())?;
    // A new config.rasi names the app list in plain words (rofi shows its
    // mode name, "drun", otherwise); an existing one is only re-pointed.
    let current = std::fs::read_to_string(config).unwrap_or_else(|_| rofi::NEW_CONFIG.to_string());
    let selected = rofi::select_theme(&current, &theme_file.display().to_string());
    let undo_theme = {
        let (path, backup, identity) = (
            theme_file.to_owned(),
            written.backup.clone(),
            written.identity.clone(),
        );
        move || match &backup {
            Some(b) => crate::replace::Target::new(&identity).undo(b),
            None => std::fs::remove_file(&path).map_err(|e| e.to_string()),
        }
    };
    let config_written = match run::write_config(config, origin(config).as_ref(), &selected) {
        Ok(w) => w,
        Err(e) => {
            let _ = undo_theme();
            return Err(e);
        }
    };
    let (path, backup, identity) = (
        config.to_owned(),
        config_written.backup,
        config_written.identity,
    );
    Ok(Box::new(move || {
        match &backup {
            Some(b) => crate::replace::Target::new(&identity).undo(b)?,
            None => std::fs::remove_file(&path).map_err(|e| e.to_string())?,
        }
        undo_theme()
    }))
}

/// Apply the launcher now (Apply Whole Desktop).
pub(crate) fn apply_now() -> Result<Undo, String> {
    apply_files(&theme_path(), &rofi_dir().join("config.rasi"))
}

/// Fill `host` with the Launcher page.
pub(crate) fn show(host: &gtk::Box) {
    while let Some(child) = host.first_child() {
        host.remove(&child);
    }
    let page = adw::PreferencesPage::new();
    page.set_widget_name("desktop-launcher");
    page.set_vexpand(true);
    host.append(&page);
    let section = super::section("launcher").expect("launcher section");
    page.add(&super::tools_group(section));
    let installed = tools::installed(&tools::ROFI);

    let area = gtk::DrawingArea::builder()
        .content_height(260)
        .hexpand(true)
        .build();
    area.set_widget_name("launcher-preview");
    area.set_draw_func(|_, cr, w, h| {
        rofi::draw(
            cr,
            w as f64,
            h as f64,
            &design_id(),
            &theme::resolved("launcher"),
        );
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

    // Design cards.
    let designs = adw::PreferencesGroup::builder()
        .title("Design")
        .description(
            "rofi layouts in your desktop theme. The launcher's own changes below apply on top.",
        )
        .build();
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(4)
        .row_spacing(8)
        .column_spacing(8)
        .build();
    let current = design_id();
    let mut lead: Option<gtk::ToggleButton> = None;
    for design in &rofi::DESIGNS {
        let thumb = gtk::DrawingArea::builder()
            .content_width(160)
            .content_height(90)
            .build();
        let id = design.id;
        thumb.set_draw_func(move |_, cr, w, h| {
            rofi::draw(cr, w as f64, h as f64, id, &theme::resolved("launcher"));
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
        button.set_widget_name(&format!("launcher-design-{id}"));
        button.set_group(lead.as_ref());
        lead.get_or_insert_with(|| button.clone());
        let changed = changed.clone();
        button.connect_clicked(move |b| {
            if b.is_active() && design_id() != id {
                theme::with(|c| {
                    let part = c.design.part("launcher");
                    part.design = Some(id.into());
                    part.program = Some("rofi".into());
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
        .description("Drawn here, whether or not rofi is installed.")
        .build();
    preview.add(&gtk::Frame::builder().child(&area).build());
    page.add(&preview);

    // Try / Apply.
    let actions = adw::PreferencesGroup::new();
    let row = adw::ActionRow::builder()
        .title(if installed {
            "Try it"
        } else {
            "Install rofi to try or apply this launcher"
        })
        .subtitle(format!(
            "Apply writes {} and selects it in {} (both backed up first).",
            crate::presentation::tilde(&theme_path().display().to_string()),
            crate::presentation::tilde(&rofi_dir().join("config.rasi").display().to_string())
        ))
        .build();
    let try_button = gtk::Button::builder()
        .label("Try")
        .tooltip_text("Open rofi with this design (Escape closes it)")
        .valign(gtk::Align::Center)
        .sensitive(installed)
        .build();
    try_button.set_widget_name("launcher-try");
    let apply = gtk::Button::builder()
        .label("Apply")
        .valign(gtk::Align::Center)
        .sensitive(installed)
        .build();
    apply.set_widget_name("launcher-apply");
    apply.add_css_class("suggested-action");
    row.add_suffix(&try_button);
    row.add_suffix(&apply);
    actions.add(&row);
    page.add(&actions);
    try_button.connect_clicked(|b| {
        let started = run::trial_dir("rofi").and_then(|dir| {
            let path = dir.join("theme.rasi");
            std::fs::write(&path, rasi()).map_err(|e| e.to_string())?;
            let args = [
                "-show".into(),
                "drun".into(),
                // As the written config.rasi names it (rofi shows "drun").
                "-display-drun".into(),
                "Apps".into(),
                "-theme".into(),
                path.display().to_string(),
            ];
            run::start_trial("rofi", &args)
        });
        if let Err(e) = started {
            toast(b, &e);
        }
    });
    apply.connect_clicked(
        |b| match apply_files(&theme_path(), &rofi_dir().join("config.rasi")) {
            Ok(undo) => {
                if let Some(t) = toast(b, "Launcher applied: rofi opens with it from now on") {
                    t.set_button_label(Some("Undo"));
                    let anchor = b.downgrade();
                    t.connect_button_clicked(move |_| {
                        let text = match undo() {
                            Ok(()) => "Your previous rofi files are back".to_owned(),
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
        },
    );

    // The launcher's own look.
    let look = adw::PreferencesGroup::builder()
        .title("Look")
        .description("From the shared theme. A change here applies to the launcher only; reset it to follow the theme again.")
        .build();
    let tokens = theme::resolved("launcher");
    for key in LOOK {
        if let Some(token) = theme::token_info(key) {
            let value = tokens.get(key).unwrap_or_default();
            look.add(&token_rows::row(
                token,
                &value,
                token_rows::Binding::part("launcher", key, changed.clone()),
            ));
        }
    }
    page.add(&look);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn apply_writes_the_theme_selects_it_and_undo_restores_both() {
        let dir = std::env::temp_dir().join(format!("hye-rofi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (theme_file, config) = (dir.join("hyprland-editor.rasi"), dir.join("config.rasi"));
        std::fs::write(&config, "configuration {\n  show-icons: true;\n}\n").unwrap();
        let undo = apply_files(&theme_file, &config).unwrap();
        assert!(std::fs::read_to_string(&theme_file)
            .unwrap()
            .contains("listview"));
        let selected = std::fs::read_to_string(&config).unwrap();
        assert!(
            selected.contains("show-icons") && selected.contains("@theme"),
            "{selected}"
        );
        undo().unwrap();
        assert!(!theme_file.exists());
        assert!(!std::fs::read_to_string(&config).unwrap().contains("@theme"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
