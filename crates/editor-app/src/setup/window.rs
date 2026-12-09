//! The Set Up Your Desktop window: one page per step, Back / Next, and a
//! last step that makes the result the user's desktop (old files backed up).
use super::{apps, build, conflicts, install, words as w};
use crate::desktop::{self, bar_page, idle, lock_design, run, theme, theme_page, tools};
use crate::scratch;
use adw::prelude::*;
use std::{cell::RefCell, path::PathBuf, rc::Rc};

/// The bar the setup uses unless one is picked.
const DEFAULT_BAR: &str = "floating";

/// Draws a card's picture at the given width and height.
type Paint = Box<dyn Fn(&gtk::cairo::Context, f64, f64)>;
/// The step builder, kept so pages can rebuild themselves.
type ShowCell = Rc<RefCell<Option<Rc<dyn Fn(usize)>>>>;

/// What the setup holds besides the design file (where look, bar and
/// wallpaper are kept as they are chosen).
#[derive(Clone, Debug)]
pub(crate) struct Setup {
    pub choices: apps::Choices,
    pub lock: String,
    pub lock_min: u64,
    pub off_min: u64,
    /// Turn off programs that do the same job (another bar, ...) on apply.
    pub turn_off: bool,
}

impl Setup {
    fn new() -> Setup {
        Setup {
            choices: apps::Choices::detect(&std::env::var_os("PATH").unwrap_or_default()),
            lock: lock_design::DESIGNS[0].id.into(),
            lock_min: 5,
            off_min: 10,
            turn_off: true,
        }
    }
}

/// What Make This My Desktop did: the backup (for Undo) and the parts that
/// could not be applied.
pub(crate) struct Finished {
    pub backup: PathBuf,
    pub problems: Vec<String>,
}

/// The first design of `part` (and its program) unless one is chosen
/// already, as picking its first card on that part's page does.
fn ensure_design(part: &str) {
    use crate::desktop::{rofi, swaync, wleave};
    let (first, program) = match part {
        "launcher" => (rofi::DESIGNS[0].id, "rofi"),
        "notifications" => (swaync::DESIGNS[0].id, "swaync"),
        "power" => (wleave::DESIGNS[0].id, "wleave"),
        _ => return,
    };
    theme::with(|c| {
        let p = c.design.part(part);
        if p.design.is_none() {
            p.design = Some(first.into());
        }
        if p.program.is_none() {
            p.program = Some(program.into());
        }
    });
}

/// Write `text` to `relative` under the config folder, backing up what is there.
fn write(relative: &str, text: &str) -> Result<(), String> {
    let path = run::config_path(relative).ok_or("No home folder")?;
    let origin = hyprland_editor_core::storage::read_source(&path)
        .ok()
        .map(|c| c.identity);
    run::write_config(&path, origin.as_ref(), text).map(drop)
}

/// Make the setup the user's desktop: apply the desktop parts, write the
/// lock and idle files, write the Hyprland config (Hyprland's default with
/// the choices) and make it the main config with the old files backed up.
pub(crate) fn finish(setup: &Setup) -> Result<Finished, String> {
    for part in ["launcher", "notifications", "power"] {
        ensure_design(part);
    }
    if theme::with(|c| c.design.parts.get("bar").and_then(|p| p.design.clone())).is_none() {
        bar_page::choose(DEFAULT_BAR);
    }
    theme::save_now();
    let (_, mut problems, _) = theme_page::apply_parts(&theme_page::applicable());
    let lua = idle::lua_config();
    let tokens = theme::resolved("lock");
    for (file, text) in [
        (
            "hypr/hyprlock.conf",
            lock_design::conf(&setup.lock, &tokens),
        ),
        (
            "hypr/hypridle.conf",
            idle::conf_with(lua, setup.lock_min, setup.off_min),
        ),
    ] {
        if let Err(e) = write(file, &text) {
            problems.push(e);
        }
    }
    let config = scratch::config_dir().ok_or("No home folder")?;
    let root = scratch::backups_root().ok_or("No home folder")?;
    let staging = scratch::staging(&config);
    let lua = staging.extension().is_some_and(|e| e == "lua");
    let start: Vec<String> = desktop::startup_commands()
        .into_iter()
        .map(|(_, command)| command)
        .collect();
    let text = build::config_text(
        &scratch::stock(lua),
        lua,
        &setup.choices,
        &build::Look::from_tokens(&theme::resolved("hyprland")),
        &start,
    );
    std::fs::create_dir_all(config.join("hypr")).map_err(|e| e.to_string())?;
    std::fs::write(&staging, text).map_err(|e| e.to_string())?;
    let stamp = gtk::glib::DateTime::now_local()
        .and_then(|now| now.format("%Y-%m-%d-%H%M"))
        .map_or_else(|_| "setup".into(), |s| s.to_string());
    let backup = scratch::make_mine(&config, &staging, &root, &stamp)?;
    Ok(Finished { backup, problems })
}

/// A page with a title and one line of help.
fn page(title: &str, help: &str) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let head = adw::PreferencesGroup::builder()
        .title(title)
        .description(help)
        .build();
    page.add(&head);
    page
}

/// Cards in a flow: each a drawing and a title; the active one is `current`.
fn cards(
    items: Vec<(String, String, Paint)>,
    current: &str,
    pick: impl Fn(&str) + 'static,
) -> gtk::FlowBox {
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .max_children_per_line(3)
        .min_children_per_line(1)
        .column_spacing(12)
        .row_spacing(12)
        .build();
    let pick = Rc::new(pick);
    let mut lead: Option<gtk::ToggleButton> = None;
    for (id, title, paint) in items {
        let area = gtk::DrawingArea::builder()
            .content_width(220)
            .content_height(130)
            .build();
        area.set_draw_func(move |_, cr, width, height| {
            paint(cr, f64::from(width), f64::from(height))
        });
        let label = gtk::Label::new(Some(&title));
        let inner = gtk::Box::new(gtk::Orientation::Vertical, 6);
        inner.append(&area);
        inner.append(&label);
        let button = gtk::ToggleButton::builder()
            .child(&inner)
            .active(id == current)
            .build();
        button.add_css_class("flat");
        button.set_widget_name(&format!("setup-card-{id}"));
        button.set_group(lead.as_ref());
        lead.get_or_insert_with(|| button.clone());
        let pick = pick.clone();
        button.connect_toggled(move |b| {
            if b.is_active() {
                pick(&id);
            }
        });
        flow.append(&button);
    }
    flow
}

fn group_with(child: &impl IsA<gtk::Widget>) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::new();
    g.add(child);
    g
}

fn look_page() -> adw::PreferencesPage {
    let page = page(w::LOOK, w::LOOK_HELP);
    let current = theme::with(|c| {
        theme::PALETTES
            .iter()
            .find(|p| p.matches(&c.design.theme))
            .map_or("", |p| p.id)
    });
    let items = theme::PALETTES
        .iter()
        .map(|p| {
            let mut design = theme::with(|c| c.design.clone());
            p.paint(&mut design.theme);
            let paint: Paint = Box::new(move |cr, wd, ht| theme_page::draw(cr, wd, ht, &design));
            (p.id.to_string(), p.title.to_string(), paint)
        })
        .collect();
    page.add(&group_with(&cards(items, current, |id| {
        if let Some(p) = theme::palette(id) {
            theme::with(|c| p.paint(&mut c.design.theme));
            theme::save_later();
        }
    })));
    page
}

fn apps_page(setup: &Rc<RefCell<Setup>>) -> adw::PreferencesPage {
    let page = page(w::APPS, w::APPS_HELP);
    let group = adw::PreferencesGroup::new();
    let path = std::env::var_os("PATH").unwrap_or_default();
    for (kind, title) in [
        (apps::Kind::Terminal, w::TERMINAL),
        (apps::Kind::Browser, w::BROWSER),
        (apps::Kind::Files, w::FILES),
    ] {
        let found = apps::installed(kind, &path);
        let current = {
            let s = setup.borrow();
            match kind {
                apps::Kind::Terminal => s.choices.terminal.clone(),
                apps::Kind::Browser => s.choices.browser.clone(),
                apps::Kind::Files => s.choices.files.clone(),
            }
        };
        let row = adw::ComboRow::builder().title(title).build();
        row.set_widget_name(&format!("setup-app-{kind:?}").to_lowercase());
        // Installed apps, the current choice if it is not one of them, and
        // "Other…" to type any app's command.
        let mut commands: Vec<String> = found.iter().map(|a| a.command.to_string()).collect();
        let mut names: Vec<String> = found.iter().map(|a| a.name.to_string()).collect();
        if !commands.contains(&current) {
            commands.push(current.clone());
            names.push(format!(
                "{} — {}",
                apps::name_of(&current),
                w::NOT_INSTALLED
            ));
        }
        names.push(w::OTHER_APP.into());
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        row.set_model(Some(&gtk::StringList::new(&names)));
        row.set_selected(commands.iter().position(|c| *c == current).unwrap_or(0) as u32);
        let other = adw::EntryRow::builder()
            .title(w::OTHER_COMMAND)
            .show_apply_button(true)
            .visible(false)
            .build();
        other.set_widget_name(&format!("setup-app-{kind:?}-other").to_lowercase());
        let choose = {
            let setup = setup.clone();
            move |command: String| {
                let mut s = setup.borrow_mut();
                match kind {
                    apps::Kind::Terminal => s.choices.terminal = command,
                    apps::Kind::Browser => s.choices.browser = command,
                    apps::Kind::Files => s.choices.files = command,
                }
            }
        };
        {
            let (choose, other) = (choose.clone(), other.downgrade());
            row.connect_selected_notify(move |r| {
                let picked = commands.get(r.selected() as usize).cloned();
                if let Some(other) = other.upgrade() {
                    other.set_visible(picked.is_none());
                }
                if let Some(command) = picked {
                    choose(command);
                }
            });
        }
        other.connect_apply(move |e| {
            let text = e.text().trim().to_string();
            if !text.is_empty() {
                choose(text);
            }
        });
        group.add(&row);
        group.add(&other);
    }
    page.add(&group);
    let keys = adw::PreferencesGroup::builder().title(w::SHORTCUTS).build();
    for (keys_text, does) in w::SHORTCUT_LIST {
        keys.add(
            &adw::ActionRow::builder()
                .title(*does)
                .subtitle(*keys_text)
                .build(),
        );
    }
    page.add(&keys);
    page
}

fn bar_page_widget() -> adw::PreferencesPage {
    let page = page(w::BAR, w::BAR_HELP);
    let current = theme::with(|c| c.design.parts.get("bar").and_then(|p| p.design.clone()))
        .unwrap_or_else(|| DEFAULT_BAR.into());
    let items = theme::presets("bar")
        .map(|p| {
            let id = p.id;
            let paint: Paint = Box::new(move |cr, wd, ht| bar_page::draw_preset(cr, wd, ht, id));
            (p.id.to_string(), p.title.to_string(), paint)
        })
        .collect();
    page.add(&group_with(&cards(items, &current, bar_page::choose)));
    page
}

/// Pictures in `~/Pictures` and `~/Pictures/Wallpapers`.
fn pictures() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return vec![];
    };
    let mut out = vec![];
    for dir in [home.join("Pictures"), home.join("Pictures/Wallpapers")] {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            let image = p.extension().and_then(|x| x.to_str()).is_some_and(|x| {
                ["png", "jpg", "jpeg", "webp"].contains(&x.to_lowercase().as_str())
            });
            if image {
                out.push(p);
            }
        }
    }
    out.sort();
    out.truncate(24);
    out
}

fn set_wallpaper(path: &str) {
    theme::with(|c| {
        c.design
            .part("wallpaper")
            .options
            .insert("image".into(), serde_json::Value::String(path.into()));
    });
    theme::save_later();
}

fn wallpaper_page() -> adw::PreferencesPage {
    let page = page(w::WALLPAPER, w::WALLPAPER_HELP);
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .max_children_per_line(4)
        .column_spacing(8)
        .row_spacing(8)
        .build();
    let mut lead: Option<gtk::ToggleButton> = None;
    let current = crate::desktop::wallpaper_page::Options::read().image;
    for p in pictures() {
        // A thumbnail decoded at 160 × 90 (cropped to fill), not the full picture.
        let Some(thumb) = crate::desktop::wallpaper_page::cover_pixbuf(&p, 160, 90) else {
            continue;
        };
        let picture = gtk::Picture::for_paintable(&gtk::gdk::Texture::for_pixbuf(&thumb));
        picture.set_size_request(160, 90);
        let text = p.display().to_string();
        let button = gtk::ToggleButton::builder()
            .child(&picture)
            .active(text == current)
            .tooltip_text(
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            )
            .build();
        button.add_css_class("flat");
        button.set_group(lead.as_ref());
        lead.get_or_insert_with(|| button.clone());
        button.connect_toggled(move |b| {
            if b.is_active() {
                set_wallpaper(&text);
            }
        });
        flow.append(&button);
    }
    if flow.first_child().is_some() {
        page.add(&group_with(&flow));
    } else {
        let empty = gtk::Label::builder()
            .label(w::NO_PICTURES)
            .wrap(true)
            .xalign(0.0)
            .build();
        empty.add_css_class("dim-label");
        empty.set_widget_name("setup-no-pictures");
        page.add(&group_with(&empty));
    }
    let choose = adw::ActionRow::builder()
        .title(w::CHOOSE_IMAGE)
        .activatable(true)
        .build();
    choose.set_widget_name("setup-choose-image");
    choose.connect_activated(|row| {
        let filter = gtk::FileFilter::new();
        filter.add_pixbuf_formats();
        let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder().filters(&filters).build();
        let row = row.clone();
        dialog.open(
            row.root().and_downcast::<gtk::Window>().as_ref(),
            gtk::gio::Cancellable::NONE,
            move |picked| {
                if let Some(path) = picked.ok().and_then(|f| f.path()) {
                    set_wallpaper(&path.display().to_string());
                    row.set_subtitle(&path.display().to_string());
                }
            },
        );
    });
    if !current.is_empty() {
        choose.set_subtitle(&current);
    }
    let g = adw::PreferencesGroup::new();
    g.add(&choose);
    page.add(&g);
    page
}

fn lock_page(setup: &Rc<RefCell<Setup>>) -> adw::PreferencesPage {
    let page = page(w::LOCK, w::LOCK_HELP);
    let tokens = theme::resolved("lock");
    let items = lock_design::DESIGNS
        .iter()
        .map(|d| {
            let (id, t) = (d.id, tokens.clone());
            let paint: Paint = Box::new(move |cr, wd, ht| lock_design::draw(cr, wd, ht, id, &t));
            (d.id.to_string(), d.title.to_string(), paint)
        })
        .collect();
    let current = setup.borrow().lock.clone();
    {
        let setup = setup.clone();
        page.add(&group_with(&cards(items, &current, move |id| {
            setup.borrow_mut().lock = id.into();
        })));
    }
    let times = adw::PreferencesGroup::new();
    for (title, minutes, which) in [
        (w::LOCK_AFTER, setup.borrow().lock_min, 0),
        (w::SCREEN_OFF_AFTER, setup.borrow().off_min, 1),
    ] {
        let row = adw::SpinRow::with_range(0., 240., 1.);
        row.set_title(title);
        row.set_value(minutes as f64);
        let setup = setup.clone();
        row.connect_value_notify(move |r| {
            let mut s = setup.borrow_mut();
            if which == 0 {
                s.lock_min = r.value() as u64;
            } else {
                s.off_min = r.value() as u64;
            }
        });
        times.add(&row);
    }
    page.add(&times);
    page
}

fn install_page(setup: &Rc<RefCell<Setup>>, refresh: Rc<dyn Fn()>) -> adw::PreferencesPage {
    let page = page(w::INSTALL, w::INSTALL_HELP);
    let missing = install::needed(&setup.borrow().choices);
    let list = adw::PreferencesGroup::new();
    list.set_widget_name("setup-missing");
    let (line, unpackaged) = install::command(&missing, tools::distro());
    for t in &missing {
        let row = adw::ActionRow::builder()
            .title(t.name)
            .subtitle(if unpackaged.iter().any(|u| u.id == t.id) {
                w::NO_PACKAGE
            } else {
                w::NOT_INSTALLED
            })
            .build();
        list.add(&row);
    }
    if missing.is_empty() {
        list.add(&adw::ActionRow::builder().title(w::ALL_INSTALLED).build());
    }
    page.add(&list);
    let actions = adw::PreferencesGroup::new();
    if let Some(line) = line {
        let row = adw::ActionRow::builder().title(w::INSTALL_ALL).build();
        if tools::distro() == tools::Distro::NixOs {
            row.set_subtitle(w::NIXOS_NOTE);
        }
        let go = gtk::Button::with_label(w::INSTALL_ALL);
        go.add_css_class("suggested-action");
        go.set_valign(gtk::Align::Center);
        match terminal_runner(&setup.borrow()) {
            Some(runner) => {
                let line = line.clone();
                go.connect_clicked(move |b| run_in_terminal(b, &runner, &line));
                row.add_suffix(&go);
            }
            None => {
                row.set_subtitle(&format!("{} {line}", w::COPY_COMMAND));
                row.set_subtitle_selectable(true);
            }
        }
        actions.add(&row);
    }
    let again = adw::ActionRow::builder()
        .title(w::CHECK_AGAIN)
        .activatable(true)
        .build();
    again.set_widget_name("setup-check-again");
    again.connect_activated(move |_| refresh());
    actions.add(&again);
    page.add(&actions);
    let found = conflicts::found();
    if !found.is_empty() {
        page.add(&conflicts_group(setup, &found));
    }
    page
}

/// The terminal that runs install and remove commands: the chosen one,
/// else any known terminal that is installed, else xterm.
fn terminal_runner(setup: &Setup) -> Option<String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    [setup.choices.terminal.as_str()]
        .into_iter()
        .chain(apps::known(apps::Kind::Terminal).iter().map(|a| a.command))
        .chain(["xterm"])
        .find(|t| tools::installed_in(t.split_whitespace().next().unwrap_or(t), &path))
        .map(str::to_string)
}

/// Run `line` in a terminal the user watches.
fn run_in_terminal(anchor: &impl IsA<gtk::Widget>, runner: &str, line: &str) {
    let argv = install::in_terminal(runner, line);
    let args: Vec<&str> = argv[1..].iter().map(String::as_str).collect();
    if let Err(e) = run::spawn_program(&argv[0], &args) {
        desktop::toast(anchor, &e);
    }
}

/// What a conflicting or leftover program does, in plain words.
fn role_text(role: conflicts::Role) -> &'static str {
    match role {
        conflicts::Role::Bar => w::ROLE_BAR,
        conflicts::Role::Notifications => w::ROLE_NOTIFICATIONS,
        conflicts::Role::Wallpaper => w::ROLE_WALLPAPER,
        conflicts::Role::Idle => w::ROLE_IDLE,
        conflicts::Role::Launcher => w::ROLE_LAUNCHER,
        conflicts::Role::PowerMenu => w::ROLE_POWER_MENU,
        conflicts::Role::Lock => w::ROLE_LOCK,
    }
}

/// After setup: desktop programs the new desktop does not use, each with a
/// tick box, and one button that removes the ticked ones (after showing the
/// command) in a terminal. Nothing is removed without that confirmation.
fn cleanup_group(runner: &str) -> Option<adw::PreferencesGroup> {
    let leftovers = conflicts::leftovers();
    if leftovers.is_empty() {
        return None;
    }
    let group = adw::PreferencesGroup::builder()
        .title(w::CLEANUP)
        .description(w::CLEANUP_HELP)
        .build();
    group.set_widget_name("setup-cleanup");
    let picks: Rc<RefCell<Vec<(tools::Tool, gtk::CheckButton)>>> = Rc::default();
    for c in &leftovers {
        let check = gtk::CheckButton::builder()
            .active(true)
            .valign(gtk::Align::Center)
            .build();
        let row = adw::ActionRow::builder()
            .title(c.tool.name)
            .subtitle(role_text(c.role))
            .activatable_widget(&check)
            .build();
        row.add_prefix(&check);
        group.add(&row);
        picks.borrow_mut().push((c.tool, check));
    }
    let button = gtk::Button::with_label(w::CLEANUP_BUTTON);
    button.add_css_class("destructive-action");
    button.set_widget_name("setup-cleanup-remove");
    button.set_valign(gtk::Align::Center);
    let runner = runner.to_string();
    button.connect_clicked(move |b| {
        let chosen: Vec<tools::Tool> = picks
            .borrow()
            .iter()
            .filter(|(_, c)| c.is_active())
            .map(|(t, _)| *t)
            .collect();
        let Some(line) = conflicts::remove_command(&chosen, tools::distro()).0 else {
            desktop::toast(b, w::CLEANUP_NONE);
            return;
        };
        let Some(win) = b.root().and_downcast::<gtk::Window>() else {
            return;
        };
        let names: Vec<&str> = chosen.iter().map(|t| t.name).collect();
        let dialog = adw::MessageDialog::new(
            Some(&win),
            Some(w::UNINSTALL_TITLE),
            Some(&format!(
                "{}\n\n{}\n\n{line}",
                names.join(", "),
                w::CLEANUP_BODY
            )),
        );
        dialog.add_response("cancel", w::CANCEL);
        dialog.add_response("remove", w::UNINSTALL_BUTTON);
        dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let (runner, anchor) = (runner.clone(), b.downgrade());
        dialog.connect_response(Some("remove"), move |_, _| {
            if let Some(anchor) = anchor.upgrade() {
                run_in_terminal(&anchor, &runner, &line);
            }
        });
        dialog.present();
    });
    let row = adw::ActionRow::builder().title(w::CLEANUP_ROW).build();
    row.add_suffix(&button);
    group.add(&row);
    Some(group)
}

/// Programs that do the same job as a part of the new desktop: turn them
/// off (the default) or uninstall them.
fn conflicts_group(
    setup: &Rc<RefCell<Setup>>,
    found: &[conflicts::Conflict],
) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title(w::CONFLICTS)
        .description(w::CONFLICTS_HELP)
        .build();
    group.set_widget_name("setup-conflicts");
    for c in found {
        let role = role_text(c.role);
        let subtitle = if c.running {
            format!("{role} · {}", w::RUNNING_NOW)
        } else {
            role.to_string()
        };
        group.add(
            &adw::ActionRow::builder()
                .title(c.tool.name)
                .subtitle(subtitle)
                .build(),
        );
    }
    let off = adw::SwitchRow::builder()
        .title(w::TURN_OFF)
        .subtitle(w::TURN_OFF_HELP)
        .active(setup.borrow().turn_off)
        .build();
    off.set_widget_name("setup-turn-off");
    {
        let setup = setup.clone();
        off.connect_active_notify(move |row| setup.borrow_mut().turn_off = row.is_active());
    }
    group.add(&off);
    let tools: Vec<_> = found.iter().map(|c| c.tool).collect();
    let distro = tools::distro();
    if let (Some(line), Some(runner)) = (
        conflicts::remove_command(&tools, distro).0,
        terminal_runner(&setup.borrow()),
    ) {
        let row = adw::ActionRow::builder()
            .title(w::UNINSTALL)
            .subtitle(if distro == tools::Distro::NixOs {
                w::UNINSTALL_NIXOS
            } else {
                w::UNINSTALL_HELP
            })
            .build();
        let button = gtk::Button::with_label(w::UNINSTALL_BUTTON);
        button.add_css_class("destructive-action");
        button.set_valign(gtk::Align::Center);
        button.set_widget_name("setup-uninstall");
        button.connect_clicked(move |b| {
            let Some(win) = b.root().and_downcast::<gtk::Window>() else {
                return;
            };
            let dialog = adw::MessageDialog::new(
                Some(&win),
                Some(w::UNINSTALL_TITLE),
                Some(&format!("{}\n\n{line}", w::UNINSTALL_BODY)),
            );
            dialog.add_response("cancel", w::CANCEL);
            dialog.add_response("remove", w::UNINSTALL_BUTTON);
            dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
            dialog.set_default_response(Some("cancel"));
            dialog.set_close_response("cancel");
            let (runner, line, anchor) = (runner.clone(), line.clone(), b.downgrade());
            dialog.connect_response(Some("remove"), move |_, _| {
                if let Some(anchor) = anchor.upgrade() {
                    run_in_terminal(&anchor, &runner, &line);
                }
            });
            dialog.present();
        });
        row.add_suffix(&button);
        group.add(&row);
    }
    group
}

/// An app's name, and that it is not installed when it is not.
fn app_line(command: &str) -> String {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let binary = command.split_whitespace().next().unwrap_or(command);
    if tools::installed_in(binary, &path) {
        apps::name_of(command)
    } else {
        format!("{} — {}", apps::name_of(command), w::NOT_INSTALLED)
    }
}

fn review_page(setup: &Rc<RefCell<Setup>>) -> adw::PreferencesPage {
    let page = page(w::REVIEW, w::REVIEW_HELP);
    let design = theme::with(|c| c.design.clone());
    let area = gtk::DrawingArea::builder()
        .content_width(560)
        .content_height(320)
        .build();
    area.set_draw_func(move |_, cr, wd, ht| {
        theme_page::draw(cr, f64::from(wd), f64::from(ht), &design)
    });
    page.add(&group_with(&area));
    // The chosen bar style, drawn as its card is.
    let bar_id = theme::with(|c| c.design.parts.get("bar").and_then(|p| p.design.clone()))
        .unwrap_or_else(|| DEFAULT_BAR.into());
    let bar_area = gtk::DrawingArea::builder()
        .content_width(560)
        .content_height(120)
        .build();
    bar_area.set_draw_func(move |_, cr, wd, ht| {
        bar_page::draw_preset(cr, f64::from(wd), f64::from(ht), &bar_id)
    });
    page.add(&group_with(&bar_area));
    let s = setup.borrow();
    let palette = theme::with(|c| {
        theme::PALETTES
            .iter()
            .find(|p| p.matches(&c.design.theme))
            .map_or("Your own colours", |p| p.title)
    });
    let bar = theme::with(|c| c.design.parts.get("bar").and_then(|p| p.design.clone()))
        .and_then(|id| theme::preset("bar", &id).map(|p| p.title))
        .or_else(|| theme::preset("bar", DEFAULT_BAR).map(|p| p.title))
        .unwrap_or_default();
    let wallpaper = crate::desktop::wallpaper_page::Options::read().image;
    let lock = lock_design::DESIGNS
        .iter()
        .find(|d| d.id == s.lock)
        .map_or("", |d| d.title);
    let summary = adw::PreferencesGroup::new();
    summary.set_widget_name("setup-summary");
    for (title, value) in [
        (w::LOOK_SHORT, palette.to_string()),
        (w::TERMINAL, app_line(&s.choices.terminal)),
        (w::BROWSER, app_line(&s.choices.browser)),
        (w::FILES, app_line(&s.choices.files)),
        (w::BAR_SHORT, bar.to_string()),
        (
            w::WALLPAPER_SHORT,
            std::path::Path::new(&wallpaper).file_name().map_or_else(
                || w::THEME_COLOUR.to_string(),
                |n| n.to_string_lossy().into_owned(),
            ),
        ),
        (
            w::LOCK,
            format!("{lock}, {} {} min", w::LOCK_AFTER_SHORT, s.lock_min),
        ),
    ] {
        summary.add(
            &adw::ActionRow::builder()
                .title(title)
                .subtitle(gtk::glib::markup_escape_text(&value))
                .build(),
        );
    }
    let turned_off: Vec<&str> = if s.turn_off {
        conflicts::found().iter().map(|c| c.tool.name).collect()
    } else {
        vec![]
    };
    if !turned_off.is_empty() {
        summary.add(
            &adw::ActionRow::builder()
                .title(w::TURNED_OFF)
                .subtitle(gtk::glib::markup_escape_text(&turned_off.join(", ")))
                .build(),
        );
    }
    page.add(&summary);
    page
}

fn done_page(
    result: &Finished,
    undo: Rc<dyn Fn()>,
    keep: Rc<dyn Fn()>,
    runner: Option<String>,
) -> adw::PreferencesPage {
    let page = page(w::DONE, w::DONE_HELP);
    if !result.problems.is_empty() {
        let g = adw::PreferencesGroup::builder()
            .title(w::SOME_PARTS)
            .build();
        for p in &result.problems {
            g.add(
                &adw::ActionRow::builder()
                    .title(gtk::glib::markup_escape_text(p))
                    .build(),
            );
        }
        page.add(&g);
    }
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    buttons.set_halign(gtk::Align::Center);
    let keep_b = gtk::Button::with_label(w::KEEP);
    keep_b.add_css_class("suggested-action");
    keep_b.add_css_class("pill");
    keep_b.connect_clicked(move |_| keep());
    let undo_b = gtk::Button::with_label(w::UNDO);
    undo_b.set_widget_name("setup-undo");
    undo_b.add_css_class("pill");
    undo_b.connect_clicked(move |_| undo());
    buttons.append(&keep_b);
    buttons.append(&undo_b);
    page.add(&group_with(&buttons));
    if let Some(group) = runner.as_deref().and_then(cleanup_group) {
        page.add(&group);
    }
    page
}

/// Open the setup window.
pub(crate) fn open(parent: &impl IsA<gtk::Window>) -> adw::Window {
    let setup = Rc::new(RefCell::new(Setup::new()));
    let owner = parent.upcast_ref::<gtk::Window>().downgrade();
    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::SlideLeftRight)
        .vexpand(true)
        .build();
    let window = adw::Window::builder()
        .transient_for(parent)
        .title(w::WINDOW)
        .default_width(860)
        .default_height(720)
        .build();
    let step = gtk::Label::new(None);
    let back = gtk::Button::with_label(w::BACK);
    let next = gtk::Button::with_label(w::NEXT);
    let make_button = gtk::Button::with_label(w::MAKE_MINE);
    make_button.set_widget_name("setup-make-mine");
    make_button.add_css_class("suggested-action");
    make_button.set_visible(false);
    back.set_widget_name("setup-back");
    next.set_widget_name("setup-next");
    next.add_css_class("suggested-action");
    let at = Rc::new(std::cell::Cell::new(0usize));
    const STEPS: usize = 7;
    const INSTALL_STEP: usize = 5;
    // Pages are built when shown, so each one reflects the earlier choices.
    let show: ShowCell = Rc::default();
    let make: Rc<dyn Fn(&gtk::Button)> = {
        let (setup, stack, window, back, next, step) = (
            setup.clone(),
            stack.downgrade(),
            window.downgrade(),
            back.downgrade(),
            make_button.downgrade(),
            step.downgrade(),
        );
        Rc::new(move |button: &gtk::Button| {
            let Some(win) = window.upgrade() else { return };
            let dialog =
                adw::MessageDialog::new(Some(&win), Some(w::CONFIRM_TITLE), Some(w::CONFIRM_BODY));
            dialog.add_response("cancel", w::CANCEL);
            dialog.add_response("yes", w::MAKE_MINE);
            dialog.set_response_appearance("yes", adw::ResponseAppearance::Suggested);
            dialog.set_close_response("cancel");
            let (setup, stack, window, back, next, step, button) = (
                setup.clone(),
                stack.clone(),
                window.clone(),
                back.clone(),
                next.clone(),
                step.clone(),
                button.downgrade(),
            );
            let owner = owner.clone();
            dialog.connect_response(Some("yes"), move |_, _| {
                let outcome = finish(&setup.borrow());
                let (Some(stack), Some(win)) = (stack.upgrade(), window.upgrade()) else {
                    return;
                };
                match outcome {
                    Ok(result) => {
                        crate::studio::reload_after_write(&win);
                        // Programs doing the same job would show a second bar
                        // or answer notifications: turn them off if asked.
                        let turned_off = if setup.borrow().turn_off {
                            conflicts::turn_off(&conflicts::found())
                        } else {
                            vec![]
                        };
                        // hypridle reads its config only when it starts, and
                        // Hyprland starts it only at login: start it now.
                        if tools::installed(&tools::HYPRIDLE) {
                            if let Err(e) = run::restart("hypridle") {
                                desktop::toast(&stack, &e);
                            }
                        }
                        // The main window shows the new config (its home
                        // page offers it as the config found in ~/.config).
                        if let Some(owner) = owner.upgrade() {
                            let _ = WidgetExt::activate_action(&owner, "win.import-found", None);
                        }
                        let backup = result.backup.clone();
                        let undo: Rc<dyn Fn()> = {
                            let win = win.downgrade();
                            Rc::new(move || {
                                let Some(config) = scratch::config_dir() else {
                                    return;
                                };
                                conflicts::turn_back_on(&turned_off);
                                let text = match scratch::restore(&config, &backup) {
                                    Ok(_) => {
                                        if let Some(win) = win.upgrade() {
                                            crate::studio::reload_after_write(&win);
                                        }
                                        w::UNDONE.to_string()
                                    }
                                    Err(e) => format!("{}: {e}", w::FAILED),
                                };
                                if let Some(win) = win.upgrade() {
                                    let d = adw::MessageDialog::new(Some(&win), Some(&text), None);
                                    d.add_response("ok", w::CLOSE);
                                    let wc = win.downgrade();
                                    d.connect_response(None, move |_, _| {
                                        if let Some(w) = wc.upgrade() {
                                            w.close();
                                        }
                                    });
                                    d.present();
                                }
                            })
                        };
                        let keep: Rc<dyn Fn()> = {
                            let win = win.downgrade();
                            Rc::new(move || {
                                if let Some(w) = win.upgrade() {
                                    w.close();
                                }
                            })
                        };
                        let runner = terminal_runner(&setup.borrow());
                        let done = done_page(&result, undo, keep, runner);
                        stack.add_named(&done, Some("done"));
                        stack.set_visible_child(&done);
                        for b in [&back, &next] {
                            if let Some(b) = b.upgrade() {
                                b.set_visible(false);
                            }
                        }
                        if let Some(s) = step.upgrade() {
                            s.set_text("");
                        }
                    }
                    Err(e) => {
                        if let Some(b) = button.upgrade() {
                            desktop::toast(&b, &format!("{}: {e}", w::FAILED));
                        }
                        let d = adw::MessageDialog::new(Some(&win), Some(w::FAILED), Some(&e));
                        d.add_response("ok", w::CLOSE);
                        d.present();
                    }
                }
            });
            dialog.present();
        })
    };
    {
        let (setup, stack_w, step_w, back_w, next_w, make_w, at, show_cell) = (
            setup.clone(),
            stack.downgrade(),
            step.downgrade(),
            back.downgrade(),
            next.downgrade(),
            make_button.downgrade(),
            at.clone(),
            show.clone(),
        );
        let f: Rc<dyn Fn(usize)> = Rc::new(move |n: usize| {
            let Some(stack) = stack_w.upgrade() else {
                return;
            };
            at.set(n);
            let refresh: Rc<dyn Fn()> = {
                let show_cell = show_cell.clone();
                Rc::new(move || {
                    let f = show_cell.borrow().clone();
                    if let Some(f) = f {
                        gtk::glib::idle_add_local_once(move || f(5));
                    }
                })
            };
            let page = match n {
                0 => look_page(),
                1 => apps_page(&setup),
                2 => bar_page_widget(),
                3 => wallpaper_page(),
                4 => lock_page(&setup),
                5 => install_page(&setup, refresh),
                _ => review_page(&setup),
            };
            page.set_widget_name(&format!("setup-step-{n}"));
            if let Some(old) = stack.child_by_name("step") {
                stack.remove(&old);
            }
            stack.add_named(&page, Some("step"));
            stack.set_visible_child(&page);
            if let Some(s) = step_w.upgrade() {
                s.set_text(
                    &w::STEP
                        .replace("{n}", &(n + 1).to_string())
                        .replace("{total}", &STEPS.to_string()),
                );
            }
            if let Some(b) = back_w.upgrade() {
                b.set_sensitive(n > 0);
            }
            if let Some(b) = next_w.upgrade() {
                b.set_visible(n + 1 < STEPS);
            }
            // The last step's button takes Next's place.
            if let Some(b) = make_w.upgrade() {
                b.set_visible(n + 1 == STEPS);
            }
        });
        *show.borrow_mut() = Some(f);
    }
    let go = |delta: isize| {
        let (show, at, setup) = (show.clone(), at.clone(), setup.clone());
        move |_: &gtk::Button| {
            let mut n = (at.get() as isize + delta).clamp(0, STEPS as isize - 1) as usize;
            // Nothing to install: the install step is passed over.
            if n == INSTALL_STEP
                && install::needed(&setup.borrow().choices).is_empty()
                && conflicts::found().is_empty()
            {
                n = (n as isize + delta).clamp(0, STEPS as isize - 1) as usize;
            }
            let f = show.borrow().clone();
            if let Some(f) = f {
                f(n);
            }
        }
    };
    back.connect_clicked(go(-1));
    next.connect_clicked(go(1));
    make_button.connect_clicked(move |b| make(b));
    let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    bottom.set_margin_top(8);
    bottom.set_margin_bottom(8);
    bottom.set_margin_start(12);
    bottom.set_margin_end(12);
    step.set_hexpand(true);
    step.set_xalign(0.);
    step.add_css_class("dim-label");
    bottom.append(&step);
    bottom.append(&back);
    bottom.append(&next);
    bottom.append(&make_button);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&stack));
    view.add_bottom_bar(&bottom);
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&view));
    window.set_content(Some(&toasts));
    let first = show.borrow().clone();
    if let Some(f) = first {
        f(0);
    }
    // The cell holds the page builder, which holds weak handles only; drop it
    // with the window so nothing outlives it.
    window.connect_destroy(move |_| {
        show.borrow_mut().take();
    });
    window.present();
    window
}

/// Next through every step with the defaults, then Make This My Desktop
/// under temporary folders: the new config is in place, an old file is in
/// the backup, and Undo brings it back (GUI smoke test).
#[cfg(test)]
pub(crate) fn test_window(parent: &adw::ApplicationWindow) {
    let settle = || {
        for _ in 0..10 {
            let c = gtk::glib::MainContext::default();
            while c.pending() {
                c.iteration(false);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let find = |root: &gtk::Widget, name: &str| {
        crate::test_support::descendants(root)
            .into_iter()
            .find(|w| w.widget_name() == name)
    };
    let dir = crate::test_support::TempDir::new("setup-window");
    let saved: Vec<_> = ["XDG_CONFIG_HOME", "XDG_DATA_HOME"]
        .iter()
        .map(|k| (*k, std::env::var_os(k)))
        .collect();
    std::env::set_var("XDG_CONFIG_HOME", dir.path().join("config"));
    std::env::set_var("XDG_DATA_HOME", dir.path().join("data"));
    let old = dir.path().join("config/hypr/old.conf");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::write(&old, "# old").unwrap();
    theme::forget();
    let window = open(parent);
    settle();
    let root = window.upcast_ref::<gtk::Widget>().clone();
    assert!(find(&root, "setup-step-0").is_some());
    crate::test_support::capture(&window, ".setup-1.png");
    assert!(find(&root, "setup-card-night").is_some(), "palette cards");
    let next = find(&root, "setup-next")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    // The install step shows only when something is missing.
    let skip_install =
        install::needed(&Setup::new().choices).is_empty() && conflicts::found().is_empty();
    for n in (1..7).filter(|n| !(skip_install && *n == 5)) {
        next.emit_clicked();
        settle();
        assert!(
            find(&root, &format!("setup-step-{n}")).is_some(),
            "step {n}"
        );
        if n == 5 && !conflicts::found().is_empty() {
            assert!(find(&root, "setup-conflicts").is_some(), "conflicts listed");
            assert!(find(&root, "setup-turn-off").is_some());
        }
        crate::test_support::capture(&window, &format!(".setup-{}.png", n + 1));
    }
    assert!(!next.is_visible(), "no Next on the last step");
    assert!(
        find(&root, "setup-make-mine").unwrap().is_visible(),
        "the last step's button is in the bottom bar"
    );
    assert!(find(&root, "setup-summary").is_some());
    let setup = Setup::new();
    let result = finish(&setup).expect("finished");
    // Launcher, notifications and power menu get their first design.
    for (part, program) in [
        ("launcher", "rofi"),
        ("notifications", "swaync"),
        ("power", "wleave"),
    ] {
        let (design, prog) = theme::with(|c| {
            let p = c.design.part(part);
            (p.design.clone(), p.program.clone())
        });
        assert!(design.is_some(), "{part} has a design");
        assert_eq!(prog.as_deref(), Some(program));
    }
    let config = dir.path().join("config/hypr");
    let main = std::fs::read_to_string(config.join("hyprland.conf")).unwrap();
    assert!(
        main.contains(&format!("$terminal = {}", setup.choices.terminal)),
        "{main}"
    );
    assert!(main.contains("Made by Set Up Your Desktop"));
    assert!(config.join("hyprlock.conf").exists() && config.join("hypridle.conf").exists());
    assert!(!old.exists() && result.backup.join("hypr/old.conf").exists());
    // The finished page: Keep It / Undo, and the optional clean-up list of
    // desktop programs the new desktop does not use.
    let nothing: Rc<dyn Fn()> = Rc::new(|| {});
    let done = done_page(&result, nothing.clone(), nothing, Some("xterm".into()));
    let stack = crate::test_support::descendants(&root)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::Stack>().ok())
        .expect("the setup's page stack");
    stack.set_transition_type(gtk::StackTransitionType::None);
    stack.add_named(&done, Some("done-test"));
    stack.set_visible_child(&done);
    settle();
    crate::test_support::capture(&window, ".setup-done.png");
    assert_eq!(
        find(&root, "setup-cleanup").is_some(),
        !conflicts::leftovers().is_empty(),
        "the clean-up list shows exactly when there is something to remove"
    );
    scratch::restore(&dir.path().join("config"), &result.backup).unwrap();
    assert!(old.exists() && !config.join("hyprland.conf").exists());
    window.destroy();
    theme::forget();
    for (k, v) in saved {
        match v {
            Some(v) => std::env::set_var(k, v),
            None => std::env::remove_var(k),
        }
    }
}
