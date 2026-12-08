//! The Power Menu section: wleave from the shared theme. Design cards, which
//! buttons to show, a drawn preview, the menu's own overrides, Try (opens
//! wleave with the trial files) and Apply (writes `~/.config/wleave`).
use super::{idle, run, theme, toast, token_rows, tools, wleave};
use adw::prelude::*;
use serde_json::{json, Value};
use std::{path::PathBuf, rc::Rc};

const PART: &str = "power";
const LOOK: [&str; 11] = [
    "background",
    "opacity",
    "surface",
    "text",
    "accent",
    "accent_text",
    "urgent",
    "border",
    "radius",
    "font",
    "font_size",
];

fn design_id() -> String {
    theme::with(|c| c.design.parts.get(PART).and_then(|p| p.design.clone()))
        .unwrap_or_else(|| "grid".into())
}

/// The buttons shown: the design file's list, or all but hibernate.
fn buttons() -> Vec<String> {
    let stored = theme::with(|c| {
        c.design
            .parts
            .get(PART)
            .and_then(|p| p.options.get("buttons").cloned())
    });
    match stored.as_ref().and_then(Value::as_array) {
        Some(list) => list
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        None => wleave::BUTTONS
            .iter()
            .map(|b| b.0.to_owned())
            .filter(|b| b != "hibernate")
            .collect(),
    }
}

/// wleave's installed icons: next to its binary as found in `PATH`
/// (`../share/wleave/icons`), then next to the resolved binary, then
/// /usr/share. The unresolved path comes first: on NixOS it is a profile
/// (`/run/current-system/sw`) that still works after wleave is updated,
/// while the resolved one names a store path that is removed later.
fn icon_dir() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let binary = std::env::split_paths(&path)
        .map(|d| d.join("wleave"))
        .find(|p| p.is_file())?;
    let near = |b: &std::path::Path| Some(b.parent()?.parent()?.join("share/wleave/icons"));
    [
        near(&binary),
        std::fs::canonicalize(&binary).ok().and_then(|r| near(&r)),
        Some(PathBuf::from("/usr/share/wleave/icons")),
    ]
    .into_iter()
    .flatten()
    .find(|d| d.is_dir())
}

fn files() -> (String, String) {
    let list = buttons();
    let refs: Vec<&str> = list.iter().map(String::as_str).collect();
    let id = design_id();
    (
        wleave::layout(&id, &refs, idle::lua_config(), icon_dir().as_deref()),
        wleave::css(&id, &theme::resolved(PART)),
    )
}

fn dir() -> PathBuf {
    run::config_path("wleave").unwrap_or_else(|| PathBuf::from("wleave"))
}

/// Apply the power menu now (Apply Whole Desktop).
pub(crate) fn apply_now() -> Result<super::bar_page::Undo, String> {
    let (layout, css) = files();
    super::notifications_page::apply_pair(&dir(), [("layout.json", &layout), ("style.css", &css)])
}

/// Fill `host` with the Power Menu page.
pub(crate) fn show(host: &gtk::Box) {
    while let Some(child) = host.first_child() {
        host.remove(&child);
    }
    let page = adw::PreferencesPage::new();
    page.set_widget_name("desktop-power");
    page.set_vexpand(true);
    host.append(&page);
    let section = super::section(PART).expect("power section");
    page.add(&super::tools_group(section));
    let installed = tools::installed(&tools::WLEAVE);

    let area = gtk::DrawingArea::builder()
        .content_height(220)
        .hexpand(true)
        .build();
    area.set_widget_name("power-preview");
    area.set_draw_func(|_, cr, w, h| {
        wleave::draw(
            cr,
            w as f64,
            h as f64,
            &design_id(),
            buttons().len(),
            &theme::resolved(PART),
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

    let designs = adw::PreferencesGroup::builder().title("Design").build();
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
    for design in &wleave::DESIGNS {
        let thumb = gtk::DrawingArea::builder()
            .content_width(160)
            .content_height(90)
            .build();
        let id = design.id;
        thumb.set_draw_func(move |_, cr, w, h| {
            wleave::draw(
                cr,
                w as f64,
                h as f64,
                id,
                buttons().len(),
                &theme::resolved(PART),
            );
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
        button.set_widget_name(&format!("power-design-{id}"));
        button.set_group(lead.as_ref());
        lead.get_or_insert_with(|| button.clone());
        let changed = changed.clone();
        button.connect_clicked(move |b| {
            if b.is_active() && design_id() != id {
                theme::with(|c| {
                    let part = c.design.part(PART);
                    part.design = Some(id.into());
                    part.program = Some("wleave".into());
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
        .description("Drawn here, whether or not wleave is installed.")
        .build();
    preview.add(&gtk::Frame::builder().child(&area).build());
    page.add(&preview);

    let shown = adw::PreferencesGroup::builder()
        .title("Buttons")
        .description("Log Out ends Hyprland; the others go through loginctl and systemctl.")
        .build();
    let chosen = buttons();
    for (label, text, _) in wleave::BUTTONS {
        let row = adw::SwitchRow::builder()
            .title(text)
            .active(chosen.iter().any(|c| c == label))
            .build();
        row.set_widget_name(&format!("power-button-{label}"));
        let changed = changed.clone();
        row.connect_active_notify(move |r| {
            let mut list = buttons();
            list.retain(|b| b != label);
            if r.is_active() {
                list.push(label.to_owned());
            }
            // Keep wleave's own order.
            let ordered: Vec<Value> = wleave::BUTTONS
                .iter()
                .filter(|b| list.iter().any(|l| l == b.0))
                .map(|b| json!(b.0))
                .collect();
            theme::with(|c| {
                c.design
                    .part(PART)
                    .options
                    .insert("buttons".into(), Value::Array(ordered))
            });
            changed();
        });
        shown.add(&row);
    }
    page.add(&shown);

    let actions = adw::PreferencesGroup::new();
    let row = adw::ActionRow::builder()
        .title(if installed {
            "Try it"
        } else {
            "Install wleave to try or apply this power menu"
        })
        .subtitle(format!(
            "Apply writes layout.json and style.css in {} (backed up first). Open it with a key, e.g. bind = SUPER, Escape, exec, wleave",
            crate::presentation::tilde(&dir().display().to_string())
        ))
        .build();
    let try_button = gtk::Button::builder()
        .label("Try")
        .tooltip_text("Open wleave with this design (Escape closes it)")
        .valign(gtk::Align::Center)
        .sensitive(installed)
        .build();
    try_button.set_widget_name("power-try");
    let apply = gtk::Button::builder()
        .label("Apply")
        .valign(gtk::Align::Center)
        .sensitive(installed)
        .build();
    apply.set_widget_name("power-apply");
    apply.add_css_class("suggested-action");
    row.add_suffix(&try_button);
    row.add_suffix(&apply);
    actions.add(&row);
    page.add(&actions);
    try_button.connect_clicked(|b| {
        let started = run::trial_dir("wleave").and_then(|trial| {
            let (layout, css) = files();
            let (l, c) = (trial.join("layout.json"), trial.join("style.css"));
            std::fs::write(&l, layout).map_err(|e| e.to_string())?;
            std::fs::write(&c, css).map_err(|e| e.to_string())?;
            let args = [
                "-l".into(),
                l.display().to_string(),
                "-C".into(),
                c.display().to_string(),
            ];
            run::start_trial("wleave", &args)
        });
        if let Err(e) = started {
            toast(b, &e);
        }
    });
    apply.connect_clicked(|b| {
        let (layout, css) = files();
        match super::notifications_page::apply_pair(
            &dir(),
            [("layout.json", &layout), ("style.css", &css)],
        ) {
            Ok(undo) => {
                if let Some(t) = toast(b, "Power menu applied") {
                    t.set_button_label(Some("Undo"));
                    let anchor = b.downgrade();
                    t.connect_button_clicked(move |_| {
                        let text = match undo() {
                            Ok(()) => "Your previous wleave files are back".to_owned(),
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

    let look = adw::PreferencesGroup::builder()
        .title("Look")
        .description("From the shared theme. A change here applies to the power menu only.")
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
