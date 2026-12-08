//! The Bar section: one bar designer for two programs. Quickshell (the
//! default) gets a generated `shell.qml`; Waybar gets its JSON config and a
//! `style.css`. Both share the layout model, the design presets, the drawn
//! preview, Try (a temporary bar that follows the form) and Apply.
use super::{quickshell, run, theme, toast, token_rows, tools, waybar};
use adw::prelude::*;
use hyprland_editor_core::source::SourceIdentity;
use serde_json::{json, Value};
use std::{cell::RefCell, path::PathBuf, rc::Rc};
use waybar::{Bar, Style};

/// A file this page reads and writes, and what it held when read.
#[derive(Clone)]
struct File {
    path: PathBuf,
    origin: Option<SourceIdentity>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Program {
    Quickshell,
    Waybar,
}

impl Program {
    fn id(self) -> &'static str {
        match self {
            Program::Quickshell => "quickshell",
            Program::Waybar => "waybar",
        }
    }
    fn tool(self) -> tools::Tool {
        match self {
            Program::Quickshell => tools::QUICKSHELL,
            Program::Waybar => tools::WAYBAR,
        }
    }
    /// The design's choice; Quickshell unless it says Waybar.
    fn current() -> Program {
        match theme::with(|c| c.design.parts.get("bar").and_then(|p| p.program.clone())).as_deref()
        {
            Some("waybar") => Program::Waybar,
            _ => Program::Quickshell,
        }
    }
}

pub(crate) struct Session {
    program: Program,
    bar: Bar,
    config: File,
    css: File,
    qml: File,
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

/// Where Apply writes the Quickshell bar: its own config, so other Quickshell
/// configs the user runs are left alone.
fn quickshell_dir() -> PathBuf {
    run::config_path("quickshell/hyprland-editor")
        .unwrap_or_else(|| PathBuf::from("quickshell/hyprland-editor"))
}

/// The Quickshell bar's layout, kept in the design file.
fn stored_layout() -> Option<Bar> {
    theme::with(|c| {
        let layout = c
            .design
            .parts
            .get("bar")?
            .options
            .get("layout")?
            .as_object()?
            .clone();
        Some(Bar(layout, Vec::new()))
    })
}

/// A new bar in the Floating design.
fn default_bar() -> Bar {
    let mut bar = Bar::default();
    if let Some(p) = theme::preset("bar", "floating") {
        apply_layout(&mut bar, p);
    }
    bar
}

/// Read the files for the design's bar program (or start from a default bar).
fn load() -> Session {
    let program = Program::current();
    let dir = run::config_path("waybar").unwrap_or_else(|| PathBuf::from("waybar"));
    let mut notes = Vec::new();
    let config_path = ["config.jsonc", "config"]
        .iter()
        .map(|n| dir.join(n))
        .find(|p| p.exists())
        .unwrap_or_else(|| dir.join("config.jsonc"));
    let (waybar_bar, config_origin) = match hyprland_editor_core::storage::read_source(&config_path)
    {
        Ok(captured) => match Bar::parse(&captured.content) {
            Ok(bar) => {
                if program == Program::Waybar {
                    notes.push(format!("Editing {}.", config_path.display()));
                }
                (Some(bar), Some(captured.identity))
            }
            Err(e) => {
                if program == Program::Waybar {
                    notes.push(format!(
                        "{} could not be read ({e}); starting from a default bar. Apply backs your file up first.",
                        config_path.display()
                    ));
                }
                (None, Some(captured.identity))
            }
        },
        Err(_) => {
            if program == Program::Waybar {
                notes.push(format!(
                    "No Waybar config yet; Apply creates {}.",
                    crate::presentation::tilde(&config_path.display().to_string())
                ));
            }
            (None, None)
        }
    };
    let css_path = dir.join("style.css");
    let css_origin = match hyprland_editor_core::storage::read_source(&css_path) {
        Ok(captured) => {
            match Style::from_css(&captured.content) {
                // A bar styled before the shared theme keeps its look as bar overrides.
                Some(style) => adopt(&style),
                None if program == Program::Waybar => notes.push(
                    "Your style.css was not written here; Apply replaces it (after a backup) with one made from the theme and the Look settings.".into(),
                ),
                None => {}
            }
            Some(captured.identity)
        }
        Err(_) => None,
    };
    let qml_path = quickshell_dir().join("shell.qml");
    let qml_origin = hyprland_editor_core::storage::read_source(&qml_path)
        .ok()
        .map(|c| c.identity);
    let bar = match program {
        Program::Waybar => waybar_bar.unwrap_or_default(),
        Program::Quickshell => {
            notes.push(format!(
                "Apply writes {} and runs it with Quickshell; your other Quickshell configs are left alone.",
                crate::presentation::tilde(&qml_path.display().to_string())
            ));
            stored_layout().or(waybar_bar).unwrap_or_else(default_bar)
        }
    };
    Session {
        program,
        bar,
        config: File {
            path: config_path,
            origin: config_origin,
        },
        css: File {
            path: css_path,
            origin: css_origin,
        },
        qml: File {
            path: qml_path,
            origin: qml_origin,
        },
        notes,
    }
}

/// Take `style` as the bar's overrides, unless the design already has a bar.
fn adopt(style: &Style) {
    theme::with(|c| {
        if c.design
            .parts
            .get("bar")
            .is_some_and(super::theme_page::chosen)
        {
            return;
        }
        c.design.part("bar").program = Some("waybar".into());
        for (key, value) in style.tokens() {
            c.design.set_override("bar", key, value);
        }
    });
    theme::save_later();
}

/// The bar's chosen design.
fn design_id() -> String {
    theme::with(|c| c.design.parts.get("bar").and_then(|p| p.design.clone()))
        .unwrap_or_else(|| "floating".into())
}

/// The bar's style: the theme, the bar's design and its overrides.
fn style() -> Style {
    Style {
        design: design_id(),
        ..Style::from_tokens(&theme::resolved("bar"))
    }
}

fn qml(bar: &Bar) -> String {
    let title = theme::with(|c| serde_json::to_string(&c.design.name).unwrap_or_default());
    quickshell::shell_qml(bar, &theme::resolved("bar"), &design_id(), &title)
}

/// The applied bar: its `shell.qml`, plus the design's custom surfaces as
/// `Custom.qml` loaded from it, so both run in one Quickshell process.
fn applied_qml(bar: &Bar) -> (String, Option<String>) {
    let qml = qml(bar);
    match super::custom_page::component() {
        Some(custom) => (join_custom(&qml), Some(custom)),
        None => (qml, None),
    }
}

/// `qml` (a `ShellRoot` file) with the custom surfaces' component added
/// as its last child.
fn join_custom(qml: &str) -> String {
    match qml.trim_end().strip_suffix('}') {
        Some(body) => format!("{body}    {}\n}}\n", super::canvas::COMPONENT_LINE),
        None => qml.to_string(),
    }
}

/// The applied Quickshell bar's folder, when its `shell.qml` loads the
/// custom surfaces (so applying them restarts only that one process).
pub(crate) fn joined_dir() -> Option<PathBuf> {
    let dir = quickshell_dir();
    std::fs::read_to_string(dir.join("shell.qml"))
        .ok()?
        .contains(super::canvas::COMPONENT_LINE)
        .then_some(dir)
}

/// The command that starts the applied bar with Hyprland, if one is applied.
pub(crate) fn start_command() -> Option<String> {
    match Program::current() {
        Program::Quickshell => applied_quickshell().then(|| autostart_command(&quickshell_dir())),
        Program::Waybar => tools::installed(&tools::WAYBAR).then(|| "waybar".to_string()),
    }
}

/// Whether a Quickshell bar applied by this app is there (joined or not).
pub(crate) fn applied_quickshell() -> bool {
    quickshell_dir().join("shell.qml").exists()
}

/// Set a preset's layout options on `bar`.
fn apply_layout(bar: &mut Bar, preset: &theme::Preset) {
    let was_vertical = bar.vertical();
    if let Ok(Value::Object(layout)) = serde_json::from_str::<Value>(preset.layout) {
        for (k, v) in layout {
            bar.set(&k, v);
        }
    }
    if bar.vertical() != was_vertical {
        let (from, to) = if was_vertical {
            ("width", "height")
        } else {
            ("height", "width")
        };
        let thick = bar.int(from, 32).clamp(24, 48);
        bar.set(to, json!(thick));
    }
    if preset.id == "island" {
        let all: Vec<String> = waybar::ZONES
            .iter()
            .flat_map(|(z, _)| bar.zone(z))
            .collect();
        for (zone, _) in waybar::ZONES {
            bar.set_zone(zone, Vec::new());
        }
        bar.set_zone("modules-center", all);
    }
}

/// A Try toggle's label: Stop while the trial runs.
pub(crate) fn try_label(running: bool) -> &'static str {
    if running {
        "Stop"
    } else {
        "Try"
    }
}

/// Draw bar design `id` as its card shows it (the current bar with that
/// design's layout), at `w` × `h`.
pub(crate) fn draw_preset(cr: &gtk::cairo::Context, w: f64, h: f64, id: &str) {
    let Some(p) = theme::preset("bar", id) else {
        return;
    };
    let mut bar = with(|s| s.bar.clone()).unwrap_or_else(default_bar);
    apply_layout(&mut bar, p);
    let tokens = theme::with(|c| {
        let mut d = c.design.clone();
        d.part("bar").design = Some(id.into());
        d.resolve("bar")
    });
    let style = Style {
        design: id.into(),
        ..Style::from_tokens(&tokens)
    };
    waybar::draw(cr, w, h, &bar, &style);
}

/// Make the Quickshell bar design `id` the chosen bar (as clicking its card
/// does), for the guided setup.
pub(crate) fn choose(id: &str) {
    let Some(p) = theme::preset("bar", id) else {
        return;
    };
    theme::with(|c| {
        let part = c.design.part("bar");
        part.program = Some("quickshell".into());
        part.design = Some(id.into());
    });
    SESSION.with(|s| *s.borrow_mut() = Some(load()));
    with(|s| {
        apply_layout(&mut s.bar, p);
        store(s);
    });
}

/// Keep the Quickshell layout in the design file.
fn store(s: &Session) {
    if s.program == Program::Quickshell {
        let layout = Value::Object(s.bar.0.clone());
        theme::with(|c| {
            c.design.part("bar").options.insert("layout".into(), layout);
        });
        theme::save_later();
    }
}

/// Write the trial files. Waybar reloads on SIGUSR2; Quickshell watches its files.
fn write_trial(s: &Session) -> Result<Vec<String>, String> {
    let dir = run::trial_dir(s.program.id())?;
    match s.program {
        Program::Waybar => {
            let (config, css) = (dir.join("config.jsonc"), dir.join("style.css"));
            std::fs::write(&config, s.bar.text()).map_err(|e| e.to_string())?;
            std::fs::write(&css, style().css()).map_err(|e| e.to_string())?;
            Ok(vec![
                "-c".into(),
                config.display().to_string(),
                "-s".into(),
                css.display().to_string(),
            ])
        }
        Program::Quickshell => {
            std::fs::write(dir.join("shell.qml"), qml(&s.bar)).map_err(|e| e.to_string())?;
            Ok(vec!["-p".into(), dir.display().to_string()])
        }
    }
}

/// Design cards: each preset drawn small with this bar and theme.
fn design_group(host: &gtk::Box, changed: &Rc<dyn Fn()>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Design")
        .description("Picking a design sets the bar's position, margins and shape; everything stays editable below.")
        .build();
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(5)
        .row_spacing(8)
        .column_spacing(8)
        .build();
    let current = design_id();
    let mut lead: Option<gtk::ToggleButton> = None;
    for preset in theme::presets("bar") {
        let thumb = gtk::DrawingArea::builder()
            .content_width(150)
            .content_height(84)
            .build();
        let id = preset.id;
        thumb.set_draw_func(move |_, cr, w, h| {
            let Some(p) = theme::preset("bar", id) else {
                return;
            };
            let mut bar = with(|s| s.bar.clone()).unwrap_or_default();
            apply_layout(&mut bar, p);
            let tokens = theme::with(|c| {
                let mut d = c.design.clone();
                d.part("bar").design = Some(id.into());
                d.resolve("bar")
            });
            let style = Style {
                design: id.into(),
                ..Style::from_tokens(&tokens)
            };
            waybar::draw(cr, w as f64, h as f64, &bar, &style);
        });
        let title = gtk::Label::new(Some(preset.title));
        let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
        content.append(&thumb);
        content.append(&title);
        let button = gtk::ToggleButton::builder()
            .child(&content)
            .tooltip_text(preset.summary)
            .active(preset.id == current)
            .build();
        button.add_css_class("flat");
        button.set_widget_name(&format!("bar-design-{}", preset.id));
        button.set_group(lead.as_ref());
        lead.get_or_insert_with(|| button.clone());
        let (host, changed) = (host.downgrade(), changed.clone());
        button.connect_clicked(move |b| {
            if !b.is_active() || design_id() == id {
                return;
            }
            let Some(p) = theme::preset("bar", id) else {
                return;
            };
            theme::with(|c| c.design.part("bar").design = Some(id.into()));
            with(|s| apply_layout(&mut s.bar, p));
            changed();
            if let Some(host) = host.upgrade() {
                gtk::glib::idle_add_local_once(move || show(&host));
            }
        });
        flow.append(&button);
    }
    group.add(&flow);
    group
}

/// "Draw the bar with": Quickshell or Waybar.
fn program_row(host: &gtk::Box, program: Program) -> adw::ComboRow {
    let names = ["Quickshell", "Waybar"];
    let row = adw::ComboRow::builder()
        .title("Draw the Bar With")
        .subtitle("Quickshell draws any design; Waybar is simpler")
        .model(&gtk::StringList::new(&names))
        .selected(match program {
            Program::Quickshell => 0,
            Program::Waybar => 1,
        })
        .build();
    row.set_widget_name("bar-program");
    let host = host.downgrade();
    row.connect_selected_notify(move |r| {
        let program = if r.selected() == 1 {
            Program::Waybar
        } else {
            Program::Quickshell
        };
        if with(|s| s.program) == Some(program) {
            return;
        }
        // The running trial belongs to the program being left.
        if let Some(old) = with(|s| s.program) {
            run::stop_trial(old.tool().binary);
        }
        theme::with(|c| c.design.part("bar").program = Some(program.id().into()));
        theme::save_later();
        SESSION.with(|s| *s.borrow_mut() = Some(load()));
        if let Some(host) = host.upgrade() {
            gtk::glib::idle_add_local_once(move || show(&host));
        }
    });
    row
}

/// The resident memory of `binary`'s running trial, as text.
fn trial_memory(binary: &str) -> Option<String> {
    let mb = (run::trial_rss_kb(binary)? + 512) / 1024;
    super::theme_page::remember("bar", binary, mb);
    Some(format!("Trial uses {mb} MB of memory"))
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
    let program = with(|s| s.program).unwrap_or(Program::Quickshell);
    let tool = program.tool();
    let page = adw::PreferencesPage::new();
    page.set_widget_name("desktop-bar");
    page.set_vexpand(true);
    host.append(&page);
    let section = super::section("bar").expect("bar section");
    let programs = super::tools_group(section);
    programs.add(&program_row(host, program));
    page.add(&programs);
    let installed = tools::installed(&tool);

    // Preview, redrawn on every change; a running trial follows too.
    let area = gtk::DrawingArea::builder()
        .content_height(220)
        .hexpand(true)
        .build();
    area.set_widget_name("bar-preview");
    area.set_draw_func(|_, cr, w, h| {
        let style = style();
        with(|s| waybar::draw(cr, w as f64, h as f64, &s.bar, &style));
    });
    let pending = Rc::new(std::cell::Cell::new(false));
    let changed: Rc<dyn Fn()> = {
        let area = area.downgrade();
        Rc::new(move || {
            if let Some(area) = area.upgrade() {
                area.queue_draw();
            }
            with(|s| store(s));
            if !run::trial_running(tool.binary) || pending.replace(true) {
                return;
            }
            let pending = pending.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
                pending.set(false);
                if with(|s| write_trial(s).is_ok()) == Some(true) && program == Program::Waybar {
                    run::signal_trial("waybar", libc::SIGUSR2);
                }
            });
        })
    };
    page.add(&design_group(host, &changed));
    let preview = adw::PreferencesGroup::builder()
        .title("Preview")
        .description(format!(
            "Drawn here, whether or not {} is installed.",
            tool.name
        ))
        .build();
    preview.add(&gtk::Frame::builder().child(&area).build());
    page.add(&preview);

    // Try / Stop / Apply.
    let actions = adw::PreferencesGroup::new();
    let mut notes = with(|s| s.notes.join(" ")).unwrap_or_default();
    if program == Program::Quickshell {
        let skipped = with(|s| quickshell::unsupported(&s.bar)).unwrap_or_default();
        if !skipped.is_empty() {
            let names: Vec<String> = skipped.iter().map(|m| waybar::label(m)).collect();
            notes.push_str(&format!(
                " The Quickshell bar leaves out: {}.",
                names.join(", ")
            ));
        }
    }
    let row = adw::ActionRow::builder()
        .title(if installed {
            "Try it on your desktop".to_owned()
        } else {
            format!("Install {} to try or apply this bar", tool.name)
        })
        .subtitle(notes.as_str())
        .build();
    row.set_widget_name("bar-actions");
    let try_button = gtk::ToggleButton::builder()
        .label(try_label(run::trial_running(tool.binary)))
        .tooltip_text(format!(
            "Run a temporary {} with this design (yours is paused until you stop)",
            tool.name
        ))
        .valign(gtk::Align::Center)
        .active(run::trial_running(tool.binary))
        .sensitive(installed)
        .build();
    try_button.set_widget_name("bar-try");
    let apply = gtk::Button::builder()
        .label("Apply")
        .tooltip_text(match program {
            Program::Waybar => {
                "Write ~/.config/waybar (backed up first) and restart Waybar".to_owned()
            }
            Program::Quickshell => format!(
                "Write {} (backed up first) and run it",
                quickshell_dir().join("shell.qml").display()
            ),
        })
        .valign(gtk::Align::Center)
        .sensitive(installed)
        .build();
    apply.set_widget_name("bar-apply");
    apply.add_css_class("suggested-action");
    let reload = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text("Discard these edits and read the bar's files again")
        .valign(gtk::Align::Center)
        .build();
    reload.add_css_class("flat");
    row.add_suffix(&reload);
    row.add_suffix(&try_button);
    row.add_suffix(&apply);
    actions.add(&row);
    // Memory of the running trial, measured while it runs and the page is shown.
    let memory = gtk::Label::new(None);
    memory.add_css_class("caption");
    memory.add_css_class("dim-label");
    memory.set_xalign(0.);
    memory.set_margin_top(6);
    memory.set_visible(false);
    actions.add(&memory);
    {
        let memory = memory.downgrade();
        gtk::glib::timeout_add_local(std::time::Duration::from_secs(2), move || {
            let Some(label) = memory.upgrade() else {
                return gtk::glib::ControlFlow::Break;
            };
            let text = trial_memory(tool.binary);
            label.set_visible(text.is_some());
            label.set_text(text.as_deref().unwrap_or(""));
            gtk::glib::ControlFlow::Continue
        });
    }
    page.add(&actions);
    if program == Program::Quickshell {
        page.add(&autostart_group());
    }
    try_button.connect_toggled(move |b| {
        b.set_label(try_label(b.is_active()));
        if !b.is_active() {
            run::stop_trial(tool.binary);
            return;
        }
        let started = with(|s| write_trial(s))
            .unwrap_or(Err("No bar".into()))
            .and_then(|args| run::start_trial(tool.binary, &args));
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
                    let restarted = restart(program);
                    let text = match &restarted {
                        Ok(()) => format!("Bar applied and {} restarted", tool.name),
                        Err(e) => format!("Bar applied; {e}"),
                    };
                    if let Some(toast) = toast(b, &text) {
                        toast.set_button_label(Some("Undo"));
                        let anchor = b.downgrade();
                        toast.connect_button_clicked(move |_| {
                            let message = match undo() {
                                Ok(()) => {
                                    let _ = restart(program);
                                    SESSION.with(|s| *s.borrow_mut() = Some(load()));
                                    "Your previous bar files are back".to_owned()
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
    page.add(&module_group(&changed, program));
}

/// Apply the bar now (Apply Whole Desktop): write its files and restart it.
pub(crate) fn apply_now() -> Result<Undo, String> {
    SESSION.with(|s| {
        if s.borrow().is_none() {
            *s.borrow_mut() = Some(load());
        }
    });
    let program = with(|s| s.program).unwrap_or(Program::Quickshell);
    run::stop_trial(program.tool().binary);
    let undo = with(apply_files).unwrap_or(Err("No bar".into()))?;
    restart(program)?;
    Ok(Box::new(move || {
        undo()?;
        restart(program)
    }))
}

/// The bar's program, for Apply Whole Desktop and the memory list.
pub(crate) fn program_tool() -> tools::Tool {
    Program::current().tool()
}

/// The lines that start the applied Quickshell bar with Hyprland.
pub(crate) fn autostart_lines(dir: &std::path::Path) -> [(&'static str, String); 2] {
    let command = autostart_command(dir);
    [
        ("hyprland.conf", format!("exec-once = {command}")),
        (
            "hyprland.lua",
            format!(
                "hl.on(\"hyprland.start\", function() hl.exec_cmd({}) end)",
                serde_json::to_string(&command).unwrap_or_default()
            ),
        ),
    ]
}

/// The shell command that starts the applied Quickshell bar.
pub(crate) fn autostart_command(dir: &std::path::Path) -> String {
    let path = dir.display().to_string();
    let path = if path.contains(|c: char| c.is_whitespace() || "'\"$\\`".contains(c)) {
        format!("'{}'", path.replace('\'', "'\\''"))
    } else {
        path
    };
    format!("quickshell -p {path}")
}

fn autostart_group() -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Start With Hyprland")
        .description("After Apply, add one of these lines to your Hyprland config so the bar starts at login (and remove the line that starts your old bar).")
        .build();
    let add = adw::ActionRow::builder()
        .title("Add to the Hyprland Draft")
        .subtitle("Puts the start line into your Hyprland draft; Apply on the Hyprland side writes it to your config")
        .build();
    let add_button = gtk::Button::builder()
        .label("Add")
        .valign(gtk::Align::Center)
        .build();
    add_button.set_widget_name("bar-add-start");
    add.add_suffix(&add_button);
    group.add(&add);
    add_button.connect_clicked(|b| {
        let command = autostart_command(&quickshell_dir());
        let text = match super::add_start_command(&command) {
            Ok(()) => "Added to the Hyprland draft".to_owned(),
            Err(e) => e,
        };
        toast(b, &text);
    });
    for (file, line) in autostart_lines(&quickshell_dir()) {
        let row = adw::ActionRow::builder()
            .title(&line)
            .subtitle(file)
            .build();
        row.add_css_class("monospace");
        row.set_title_selectable(true);
        let copy = gtk::Button::builder()
            .icon_name("edit-copy-symbolic")
            .tooltip_text("Copy this line")
            .valign(gtk::Align::Center)
            .build();
        copy.add_css_class("flat");
        copy.connect_clicked(move |b| b.clipboard().set_text(&line));
        row.add_suffix(&copy);
        group.add(&row);
    }
    group
}

/// Restart the applied bar: Waybar with its own config; the Quickshell bar
/// by its config path, leaving other Quickshell instances running.
fn restart(program: Program) -> Result<(), String> {
    match program {
        Program::Waybar => run::restart("waybar"),
        Program::Quickshell => {
            let dir = quickshell_dir().display().to_string();
            run::restart_matching("quickshell", &dir, &["-p".into(), dir.clone()])
        }
    }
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
pub(crate) type Undo = Box<dyn Fn() -> Result<(), String>>;
fn apply_files(s: &mut Session) -> Result<Undo, String> {
    if s.program == Program::Quickshell {
        let (qml, custom) = applied_qml(&s.bar);
        // The component first: the bar's file must not load a missing one.
        let custom = match custom {
            Some(text) => {
                let path = s.qml.path.with_file_name(super::canvas::COMPONENT_FILE);
                let origin = hyprland_editor_core::storage::read_source(&path)
                    .ok()
                    .map(|c| c.identity);
                let written = run::write_config(&path, origin.as_ref(), &text)?;
                Some((path, written.backup, written.identity))
            }
            None => None,
        };
        let written = run::write_config(&s.qml.path, s.qml.origin.as_ref(), &qml)?;
        let (file, backup, identity) = (
            s.qml.clone(),
            written.backup.clone(),
            written.identity.clone(),
        );
        s.qml.origin = Some(written.identity);
        return Ok(Box::new(move || {
            match &backup {
                Some(backup) => crate::replace::Target::new(&identity).undo(backup)?,
                None => std::fs::remove_file(&file.path).map_err(|e| e.to_string())?,
            }
            if let Some((path, backup, identity)) = &custom {
                match backup {
                    Some(backup) => crate::replace::Target::new(identity).undo(backup)?,
                    None => std::fs::remove_file(path).map_err(|e| e.to_string())?,
                }
            }
            Ok(())
        }));
    }
    let config = run::write_config(&s.config.path, s.config.origin.as_ref(), &s.bar.text())?;
    let css = match run::write_config(&s.css.path, s.css.origin.as_ref(), &style().css()) {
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

fn look_group(changed: &Rc<dyn Fn()>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Look")
        .description("From the shared theme (Desktop › Theme). A change here applies to the bar only; reset it to follow the theme again. Written to style.css.")
        .build();
    let tokens = super::theme::resolved("bar");
    let changed = {
        let changed = changed.clone();
        Rc::new(move || {
            changed();
            super::theme::save_later();
        }) as Rc<dyn Fn()>
    };
    for key in waybar::STYLE_TOKENS {
        let Some(token) = super::theme::token_info(key) else {
            continue;
        };
        let value = tokens.get(key).unwrap_or_default();
        group.add(&token_rows::row(
            token,
            &value,
            token_rows::Binding::part("bar", key, changed.clone()),
        ));
    }
    group
}

/// Where a module dropped on row `target` of `zone` goes: before that row
/// (rows after it in the same zone shift up once it leaves).
pub(crate) fn drop_index(bar: &Bar, module: &str, zone: &str, target: usize) -> usize {
    let list = bar.zone(zone);
    let target = target.min(list.len());
    match list.iter().position(|m| m == module) {
        Some(at) if at < target => target - 1,
        _ => target,
    }
}

/// A drop target that moves the dragged module to `zone` before row `target`.
fn drop_target(
    zone: &'static str,
    target: usize,
    again: Rc<dyn Fn()>,
    changed: Rc<dyn Fn()>,
) -> gtk::DropTarget {
    let drop = gtk::DropTarget::new(String::static_type(), gtk::gdk::DragAction::MOVE);
    drop.connect_drop(move |_, value, _, _| {
        let Ok(module) = value.get::<String>() else {
            return false;
        };
        with(|s| {
            let at = drop_index(&s.bar, &module, zone, target);
            s.bar.place(&module, zone, at);
        });
        changed();
        let again = again.clone();
        // Rebuilt after the drop finishes, not while GTK still holds the row.
        gtk::glib::idle_add_local_once(move || again());
        true
    });
    drop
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
            "The arrows reorder a section; the picker moves a module to another section. You can also drag a module onto another (or onto Add Module for a section's end).",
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
                    // The arrows only reorder within this section; the section
                    // picker moves a module to another one, so nothing jumps
                    // out of sight.
                    let earlier: Box<dyn Fn(&mut Bar)> = {
                        let m = m.clone();
                        Box::new(move |bar| bar.place(&m, zone_name, i.saturating_sub(1)))
                    };
                    let later: Box<dyn Fn(&mut Bar)> = {
                        let m = m.clone();
                        Box::new(move |bar| bar.place(&m, zone_name, i + 1))
                    };
                    let titles: Vec<&str> = waybar::ZONES.iter().map(|(_, t)| *t).collect();
                    let section = gtk::DropDown::from_strings(&titles);
                    section.set_selected(z as u32);
                    section.set_valign(gtk::Align::Center);
                    section.set_tooltip_text(Some("Which part of the bar this module sits in"));
                    section.set_widget_name(&format!("bar-zone-{m}"));
                    {
                        let (m, again, changed) = (m.clone(), again.clone(), changed.clone());
                        section.connect_selected_notify(move |d| {
                            let Some((target, _)) = waybar::ZONES.get(d.selected() as usize) else {
                                return;
                            };
                            if *target == zone_name {
                                return;
                            }
                            with(|s| {
                                let end = s.bar.zone(target).len();
                                s.bar.place(&m, target, end);
                            });
                            changed();
                            let again = again.clone();
                            // Rebuilt after the dropdown's own signal, not inside it.
                            gtk::glib::idle_add_local_once(move || again());
                        });
                    }
                    row.add_suffix(&section);
                    row.add_suffix(&button(
                        "go-previous-symbolic",
                        "Move earlier in this section",
                        i > 0,
                        earlier,
                    ));
                    row.add_suffix(&button(
                        "go-next-symbolic",
                        "Move later in this section",
                        i + 1 < len,
                        later,
                    ));
                    let m2 = m.clone();
                    row.add_suffix(&button(
                        "list-remove-symbolic",
                        "Remove from the bar",
                        true,
                        Box::new(move |bar| bar.remove(&m2)),
                    ));
                    // Drag a module onto another to put it there, or onto a zone's
                    // Add Module row to put it at the zone's end.
                    let drag = gtk::DragSource::new();
                    drag.set_actions(gtk::gdk::DragAction::MOVE);
                    {
                        let m = m.clone();
                        drag.connect_prepare(move |_, _, _| {
                            Some(gtk::gdk::ContentProvider::for_value(&m.to_value()))
                        });
                    }
                    row.add_controller(drag);
                    row.add_controller(drop_target(zone_name, i, again.clone(), changed.clone()));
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
                    let zone_name = *zone;
                    add.add_controller(drop_target(
                        zone_name,
                        usize::MAX,
                        again.clone(),
                        changed.clone(),
                    ));
                    let (again, changed) = (again.clone(), changed.clone());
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
fn module_group(changed: &Rc<dyn Fn()>, program: Program) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Module Options")
        .description(match program {
            Program::Waybar => "Waybar format strings: {:%H:%M} is the time, {capacity} the battery level, {volume} the volume.",
            Program::Quickshell => "The clock uses strftime codes: {:%H:%M} is the time, {:%a %d %b} the date. It updates every minute unless it shows seconds (%S).",
        })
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
        if program == Program::Quickshell && (module, key) != ("clock", "format") {
            continue;
        }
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
    fn dropped_modules_land_before_the_target_row() {
        let mut bar = Bar::default();
        bar.set_zone("modules-right", vec!["a".into(), "b".into(), "c".into()]);
        // Down within a zone: before "c", which moves up once "a" leaves.
        let at = drop_index(&bar, "a", "modules-right", 2);
        bar.place("a", "modules-right", at);
        assert_eq!(bar.zone("modules-right"), ["b", "a", "c"]);
        // Up within a zone.
        let at = drop_index(&bar, "c", "modules-right", 0);
        bar.place("c", "modules-right", at);
        assert_eq!(bar.zone("modules-right"), ["c", "b", "a"]);
        // From another zone, and to a zone's end.
        assert_eq!(drop_index(&bar, "clock", "modules-right", 1), 1);
        assert_eq!(drop_index(&bar, "b", "modules-right", usize::MAX), 2);
    }
    #[test]
    fn autostart_lines_quote_unusual_paths() {
        let [conf, _] = autostart_lines(std::path::Path::new("/home/a b/q"));
        assert_eq!(conf.1, "exec-once = quickshell -p '/home/a b/q'");
    }
    #[test]
    fn autostart_lines_name_the_applied_config() {
        let [conf, lua] = autostart_lines(std::path::Path::new(
            "/home/u/.config/quickshell/hyprland-editor",
        ));
        assert_eq!(
            conf.1,
            "exec-once = quickshell -p /home/u/.config/quickshell/hyprland-editor"
        );
        assert_eq!(
            lua.1,
            "hl.on(\"hyprland.start\", function() hl.exec_cmd(\"quickshell -p /home/u/.config/quickshell/hyprland-editor\") end)"
        );
    }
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
            program: Program::Waybar,
            qml: File {
                path: dir.join("shell.qml"),
                origin: None,
            },
            bar: Bar::parse(&origin.content).unwrap(),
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
        // Quickshell: one shell.qml, created then removed by Undo.
        session.program = Program::Quickshell;
        let undo = apply_files(&mut session).unwrap();
        let qml = std::fs::read_to_string(dir.join("shell.qml")).unwrap();
        assert!(qml.contains("PanelWindow"), "{qml}");
        undo().unwrap();
        assert!(!dir.join("shell.qml").exists());
        assert!(
            !dir.join("Custom.qml").exists(),
            "no surfaces, no component"
        );
        // With custom surfaces in the design: one process loads them too.
        let set = |list: &[super::super::canvas::Surface]| {
            theme::with(|c| super::super::canvas::store(&mut c.design.part("custom").options, list))
        };
        set(&[super::super::canvas::starter("widget")]);
        session.qml.origin = None;
        let undo = apply_files(&mut session).unwrap();
        let qml = std::fs::read_to_string(dir.join("shell.qml")).unwrap();
        let custom = std::fs::read_to_string(dir.join("Custom.qml")).unwrap();
        assert!(qml
            .trim_end()
            .ends_with(&format!("{}\n}}", super::super::canvas::COMPONENT_LINE)));
        assert!(custom.contains("\nScope {") && custom.contains("// Desktop Clock"));
        undo().unwrap();
        assert!(!dir.join("shell.qml").exists() && !dir.join("Custom.qml").exists());
        set(&[]);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn the_component_line_goes_last_inside_shell_root() {
        assert_eq!(
            join_custom("ShellRoot {\n    X {}\n}\n"),
            format!(
                "ShellRoot {{\n    X {{}}\n    {}\n}}\n",
                super::super::canvas::COMPONENT_LINE
            )
        );
    }
}
