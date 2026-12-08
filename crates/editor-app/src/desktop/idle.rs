//! hypridle: what happens after the computer sits idle. Four steps (dim, lock,
//! screen off, suspend), each a `listener` block found by its command, edited
//! in place so the rest of the file stays. Options checked against hypridle
//! 0.1.7 (`listener { timeout, on-timeout, on-resume }`, `general:*_cmd`).
use super::{run, toast};
use crate::hyprlock::Doc;
use adw::prelude::*;
use hyprland_editor_core::source::SourceIdentity;
use std::{cell::RefCell, path::PathBuf};

pub(crate) struct Step {
    pub id: &'static str,
    pub title: &'static str,
    pub default_secs: u64,
    /// Whether a listener's `on-timeout` command is this step.
    detect: fn(&str) -> bool,
}

pub(crate) const STEPS: [Step; 4] = [
    Step {
        id: "dim",
        title: "Dim the Screen After",
        default_secs: 150,
        detect: |c| c.contains("brightnessctl") && !c.contains("kbd"),
    },
    Step {
        id: "lock",
        title: "Lock After",
        default_secs: 300,
        detect: |c| c.contains("lock-session") || c.contains("hyprlock"),
    },
    Step {
        id: "screen",
        title: "Turn the Screen Off After",
        default_secs: 330,
        detect: |c| c.contains("dpms") && c.contains("off"),
    },
    Step {
        id: "suspend",
        title: "Suspend After",
        default_secs: 1800,
        detect: |c| c.contains("suspend") || c.contains("hibernate"),
    },
];

/// Hyprland's dpms command for the config kind (`hyprctl eval` for Lua configs).
fn dpms(on: bool, lua: bool) -> String {
    let state = if on { "on" } else { "off" };
    if lua {
        format!("hyprctl eval 'hl.dispatch(hl.dsp.dpms({{ action = \"{state}\" }}))'")
    } else {
        format!("hyprctl dispatch dpms {state}")
    }
}

/// (on-timeout, on-resume) for a step.
fn commands(id: &str, lua: bool) -> (String, Option<String>) {
    match id {
        "dim" => (
            "brightnessctl -s set 10".into(),
            Some("brightnessctl -r".into()),
        ),
        "lock" => ("loginctl lock-session".into(), None),
        "screen" => (dpms(false, lua), Some(dpms(true, lua))),
        _ => ("systemctl suspend".into(), None),
    }
}

/// A new hypridle.conf: locking through hyprlock and every step at its default.
pub(crate) fn new_conf(lua: bool) -> String {
    let mut out = format!(
        "# Idle behaviour written by hyprland-editor.\n\n\
         general {{\n    lock_cmd = pidof hyprlock || hyprlock\n    before_sleep_cmd = loginctl lock-session\n    after_sleep_cmd = {}\n}}\n",
        dpms(true, lua)
    );
    for step in &STEPS {
        let (on, resume) = commands(step.id, lua);
        out.push_str(&format!(
            "\nlistener {{\n    timeout = {}\n    on-timeout = {on}\n",
            step.default_secs
        ));
        if let Some(r) = resume {
            out.push_str(&format!("    on-resume = {r}\n"));
        }
        out.push_str("}\n");
    }
    out
}

fn find(doc: &Doc, step: &Step) -> Option<usize> {
    (0..doc.widgets("listener")).find(|i| {
        doc.widget_value("listener", *i, "on-timeout")
            .is_some_and(|c| (step.detect)(&c))
    })
}

/// A step's timeout in seconds; `None` when the file has no such listener.
pub(crate) fn timeout(doc: &Doc, step: &Step) -> Option<u64> {
    let i = find(doc, step)?;
    doc.widget_value("listener", i, "timeout")?
        .trim()
        .parse()
        .ok()
}

/// Set a step's timeout, adding its listener when missing; `None` removes it.
pub(crate) fn set(doc: &mut Doc, step: &Step, secs: Option<u64>, lua: bool) {
    match (find(doc, step), secs) {
        (Some(i), Some(secs)) => doc.set_widget_value("listener", i, "timeout", &secs.to_string()),
        (Some(i), None) => doc.remove_widget("listener", i),
        (None, Some(secs)) => {
            let (on, resume) = commands(step.id, lua);
            let secs = secs.to_string();
            let mut entries = vec![("timeout", secs.as_str()), ("on-timeout", on.as_str())];
            if let Some(r) = &resume {
                entries.push(("on-resume", r.as_str()));
            }
            doc.add_widget("listener", &entries);
        }
        (None, None) => {}
    }
}

/// A new hypridle.conf that locks after `lock_min` and turns the screen off
/// after `off_min` minutes (0 = never); the other steps at their defaults.
pub(crate) fn conf_with(lua: bool, lock_min: u64, off_min: u64) -> String {
    let mut doc = Doc::parse(&new_conf(lua)).expect("own config parses");
    for (id, minutes) in [("lock", lock_min), ("screen", off_min)] {
        if let Some(step) = STEPS.iter().find(|s| s.id == id) {
            set(&mut doc, step, (minutes > 0).then_some(minutes * 60), lua);
        }
    }
    doc.text()
}

/// Whether Hyprland reads a Lua config (then dpms goes through `hyprctl eval`).
pub(crate) fn lua_config() -> bool {
    run::config_path("hypr/hyprland.lua").is_some_and(|p| p.exists())
}

struct Session {
    path: PathBuf,
    doc: Doc,
    origin: Option<SourceIdentity>,
    dirty: bool,
    note: Option<String>,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

fn load() -> Session {
    let path =
        run::config_path("hypr/hypridle.conf").unwrap_or_else(|| PathBuf::from("hypridle.conf"));
    match hyprland_editor_core::storage::read_source(&path) {
        Ok(captured) => match Doc::parse(&captured.content) {
            Ok(doc) => Session {
                path,
                doc,
                origin: Some(captured.identity),
                dirty: false,
                note: None,
            },
            Err(e) => Session {
                doc: Doc::parse(&new_conf(lua_config())).expect("own config parses"),
                note: Some(format!(
                    "{} could not be read ({e}); saving replaces it after a backup.",
                    crate::presentation::tilde(&path.display().to_string())
                )),
                path,
                origin: Some(captured.identity),
                dirty: false,
            },
        },
        Err(_) => Session {
            note: Some(format!(
                "No hypridle config yet; saving creates {}.",
                crate::presentation::tilde(&path.display().to_string())
            )),
            doc: Doc::parse(&new_conf(lua_config())).expect("own config parses"),
            path,
            origin: None,
            dirty: true,
        },
    }
}

fn with<R>(f: impl FnOnce(&mut Session) -> R) -> R {
    SESSION.with(|s| f(s.borrow_mut().get_or_insert_with(load)))
}

#[cfg(test)]
pub(crate) fn forget() {
    SESSION.with(|s| s.borrow_mut().take());
}

/// The Idle group for the Lock & Idle page.
pub(crate) fn group() -> adw::PreferencesGroup {
    let note = with(|s| s.note.clone());
    let group = adw::PreferencesGroup::builder()
        .title("When Idle")
        .description(note.unwrap_or_else(|| {
            "hypridle runs these steps after you stop using the computer. Minutes; 0 turns a step off.".into()
        }))
        .build();
    group.set_widget_name("idle-group");
    let save = gtk::Button::builder()
        .label("Save")
        .valign(gtk::Align::Center)
        .tooltip_text("Write hypridle.conf (backed up first) and restart hypridle")
        .sensitive(with(|s| s.dirty))
        .build();
    save.add_css_class("suggested-action");
    save.set_widget_name("idle-save");
    group.set_header_suffix(Some(&save));
    let lua = lua_config();
    for step in &STEPS {
        let secs = with(|s| timeout(&s.doc, step));
        let row = adw::SpinRow::with_range(0., 600., 0.5);
        row.set_title(&format!("{} (minutes)", step.title));
        row.set_digits(1);
        row.set_update_policy(gtk::SpinButtonUpdatePolicy::Always);
        row.set_value(secs.map_or(0., |s| s as f64 / 60.));
        row.set_subtitle(if secs.is_some() { "" } else { "Off" });
        row.set_widget_name(&format!("idle-{}", step.id));
        let save = save.downgrade();
        row.connect_value_notify(move |r| {
            let minutes = r.value();
            let secs = (minutes > 0.).then(|| (minutes * 60.).round() as u64);
            with(|s| {
                set(&mut s.doc, step, secs, lua);
                s.dirty = true;
            });
            r.set_subtitle(if secs.is_some() { "" } else { "Off" });
            if let Some(b) = save.upgrade() {
                b.set_sensitive(true);
            }
        });
        group.add(&row);
    }
    save.connect_clicked(|b| {
        let result = with(|s| {
            let written = run::write_config(&s.path, s.origin.as_ref(), &s.doc.text())?;
            s.origin = Some(written.identity);
            s.dirty = false;
            Ok::<_, String>(written.backup)
        });
        let text = match result {
            Ok(_) => match run::restart("hypridle") {
                Ok(()) => "Idle settings saved and hypridle restarted".to_owned(),
                Err(e) => format!("Idle settings saved; {e}"),
            },
            Err(e) => e,
        };
        b.set_sensitive(with(|s| s.dirty));
        toast(b, &text);
    });
    group
}

#[cfg(test)]
mod tests {
    use super::*;
    const EXAMPLE: &str = "general {\n    lock_cmd = pidof hyprlock || hyprlock\n}\n\nlistener {\n    timeout = 150 # 2.5min\n    on-timeout = brightnessctl -s set 10\n    on-resume = brightnessctl -r\n}\n\nlistener {\n    timeout = 150\n    on-timeout = brightnessctl -sd rgb:kbd_backlight set 0\n}\n\nlistener {\n    timeout = 330\n    on-timeout = hyprctl dispatch dpms off\n    on-resume = hyprctl dispatch dpms on\n}\n";
    #[test]
    fn steps_are_found_by_their_commands() {
        let doc = Doc::parse(EXAMPLE).unwrap();
        assert_eq!(
            timeout(&doc, &STEPS[0]),
            Some(150),
            "dim, not the keyboard light"
        );
        assert_eq!(timeout(&doc, &STEPS[1]), None);
        assert_eq!(timeout(&doc, &STEPS[2]), Some(330));
    }
    #[test]
    fn steps_change_in_place_and_come_and_go() {
        let mut doc = Doc::parse(EXAMPLE).unwrap();
        set(&mut doc, &STEPS[0], Some(60), false);
        set(&mut doc, &STEPS[1], Some(300), false);
        set(&mut doc, &STEPS[2], None, false);
        let text = doc.text();
        assert!(
            text.contains("timeout = 60 # 2.5min"),
            "comments stay:\n{text}"
        );
        assert!(text.contains("kbd_backlight"), "other listeners stay");
        assert!(!text.contains("dpms off"));
        let doc = Doc::parse(&text).unwrap();
        assert_eq!(timeout(&doc, &STEPS[1]), Some(300));
    }
    #[test]
    fn new_configs_cover_every_step_for_both_config_kinds() {
        for lua in [false, true] {
            let doc = Doc::parse(&new_conf(lua)).unwrap();
            for step in &STEPS {
                assert_eq!(timeout(&doc, step), Some(step.default_secs), "{}", step.id);
            }
            assert_eq!(new_conf(lua).contains("hyprctl eval"), lua);
        }
    }
}
