//! Grouped settings pages (Appearance, Layout, Input): related settings share a
//! page as rows of native controls that change the draft immediately, with
//! undo. Every setting stays reachable from the All Settings page.
use super::{presentation, settings_preview, Shared};
use adw::prelude::*;
use hyprland_editor_core::{Setting, Value};

/// A titled group of settings and editor links on a page.
pub(super) struct Group {
    title: &'static str,
    description: Option<&'static str>,
    settings: &'static [&'static str],
    /// (title, subtitle, window action) rows opening a dedicated editor.
    editors: &'static [(&'static str, &'static str, &'static str)],
}

const fn group(title: &'static str, settings: &'static [&'static str]) -> Group {
    Group {
        title,
        description: None,
        settings,
        editors: &[],
    }
}

/// The pages, in header order: (name, title, icon, groups).
pub(super) type PageDef = (&'static str, &'static str, &'static str, &'static [Group]);
pub(super) const PAGES: [PageDef; 4] = [
    (
        "appearance",
        "Appearance",
        "applications-graphics-symbolic",
        APPEARANCE,
    ),
    (
        "animations",
        "Animations",
        "media-playback-start-symbolic",
        ANIMATIONS,
    ),
    ("layout", "Layout", "view-grid-symbolic", LAYOUT),
    ("input", "Input", "input-keyboard-symbolic", INPUT),
];

const APPEARANCE: &[Group] = &[
    group(
        "Gaps",
        &[
            "general:gaps_in",
            "general:gaps_out",
            "general:gaps_workspaces",
            "general:float_gaps",
        ],
    ),
    group(
        "Borders",
        &[
            "general:border_size",
            "general:col.active_border",
            "general:col.inactive_border",
            "general:resize_on_border",
            "general:extend_border_grab_area",
            "general:hover_icon_on_border",
        ],
    ),
    group(
        "Corners and Opacity",
        &[
            "decoration:rounding",
            "decoration:rounding_power",
            "decoration:active_opacity",
            "decoration:inactive_opacity",
            "decoration:fullscreen_opacity",
            "decoration:dim_inactive",
            "decoration:dim_strength",
            "decoration:dim_special",
        ],
    ),
    group(
        "Blur",
        &[
            "decoration:blur:enabled",
            "decoration:blur:size",
            "decoration:blur:passes",
            "decoration:blur:vibrancy",
            "decoration:blur:noise",
            "decoration:blur:contrast",
            "decoration:blur:brightness",
            "decoration:blur:xray",
            "decoration:blur:popups",
            "decoration:blur:special",
        ],
    ),
    group(
        "Shadow",
        &[
            "decoration:shadow:enabled",
            "decoration:shadow:range",
            "decoration:shadow:render_power",
            "decoration:shadow:color",
            "decoration:shadow:color_inactive",
            "decoration:shadow:offset",
            "decoration:shadow:sharp",
        ],
    ),
    group(
        "Wallpaper and Logo",
        &["misc:force_default_wallpaper", "misc:disable_hyprland_logo"],
    ),
];

const ANIMATIONS: &[Group] = &[
    group(
        "Animations",
        &["animations:enabled", "animations:workspace_wraparound"],
    ),
    Group {
        title: "Curves and Declarations",
        description: Some("The Studio covers most needs; these edit the declarations directly."),
        settings: &[],
        editors: &[(
            "Animation Curves",
            "Bézier and spring curves and each animation's line, by hand",
            "win.animations",
        )],
    },
];

const LAYOUT: &[Group] = &[
    group("Tiling", &["general:layout"]),
    group(
        "Dwindle",
        &[
            "dwindle:preserve_split",
            "dwindle:smart_split",
            "dwindle:smart_resizing",
            "dwindle:force_split",
            "dwindle:default_split_ratio",
            "dwindle:split_width_multiplier",
        ],
    ),
    group(
        "Master",
        &[
            "master:mfact",
            "master:orientation",
            "master:new_status",
            "master:new_on_top",
            "master:new_on_active",
            "master:center_master_fallback",
            "master:slave_count_for_center_master",
        ],
    ),
    group(
        "Scrolling",
        &[
            "scrolling:column_width",
            "scrolling:fullscreen_on_one_column",
            "scrolling:focus_fit_method",
            "scrolling:follow_focus",
        ],
    ),
    Group {
        title: "Windows and Screens",
        description: None,
        settings: &["misc:vrr"],
        editors: &[
            (
                "Window Rules",
                "Float, size, opacity and more for matching windows",
                "win.rules",
            ),
            (
                "Workspaces",
                "Layout, gaps and monitor for each workspace",
                "win.workspaces",
            ),
            (
                "Monitors",
                "Resolution, scale, position and HDR",
                "win.monitors",
            ),
        ],
    },
];

const INPUT: &[Group] = &[
    group(
        "Keyboard",
        &[
            "input:kb_layout",
            "input:kb_variant",
            "input:kb_options",
            "input:repeat_rate",
            "input:repeat_delay",
            "input:numlock_by_default",
        ],
    ),
    group(
        "Mouse",
        &[
            "input:sensitivity",
            "input:accel_profile",
            "input:follow_mouse",
            "input:natural_scroll",
            "input:left_handed",
            "input:scroll_factor",
        ],
    ),
    group(
        "Touchpad",
        &[
            "input:touchpad:natural_scroll",
            "input:touchpad:tap-to-click",
            "input:touchpad:disable_while_typing",
            "input:touchpad:scroll_factor",
            "input:touchpad:clickfinger_behavior",
            "input:touchpad:drag_lock",
        ],
    ),
    Group {
        title: "Shortcuts and Devices",
        description: None,
        settings: &[],
        editors: &[
            ("Keybindings", "Shortcuts and what they do", "win.bindings"),
            (
                "Input Devices",
                "Per-device keyboard layouts, touchpads and tablets",
                "win.devices",
            ),
            (
                "Gestures",
                "Touchpad swipes and their actions",
                "win.gestures",
            ),
            (
                "Environment and Startup",
                "Environment variables, autostart commands and permissions",
                "win.session",
            ),
        ],
    },
];

/// The value a row shows: the draft's, else the running Hyprland's, else the default.
fn shown(state: &Shared, setting: &Setting) -> Option<Value> {
    let s = state.borrow();
    s.draft.values.get(&setting.id).cloned().or_else(|| {
        s.active
            .as_ref()
            .filter(|a| a.version.as_deref() == Some(setting.version.as_str()))
            .and_then(|a| a.values.get(&setting.id))
            .and_then(|o| o.current.clone())
            .or_else(|| setting.known_default())
    })
}

/// While on (the header's Live toggle), each change is also tried on Hyprland.
pub(super) static LIVE_FOLLOW: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Send one setting's value to the running Hyprland (Live mode). A removed
/// override sends the config's value back.
fn follow(state: &Shared, status: &gtk::Label, setting: &Setting) {
    if !LIVE_FOLLOW.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let value = {
        let s = state.borrow();
        s.draft.values.get(&setting.id).cloned().or_else(|| {
            super::changes::baseline_values(&s, &setting.version)
                .get(&setting.id)
                .cloned()
                .or_else(|| setting.known_default())
        })
    };
    let Some(value) = value else { return };
    let job = match super::live_job(&state.borrow(), setting, value) {
        Ok(job) => job,
        Err(e) => {
            status.set_text(&e);
            return;
        }
    };
    let status = status.downgrade();
    gtk::glib::spawn_future_local(async move {
        let result = gtk::gio::spawn_blocking(job)
            .await
            .unwrap_or_else(|_| Err("Live worker failed".into()));
        let text = match result {
            Ok(reply) if hyprland_editor_discovery::live_accepted(&reply) => {
                super::studio::LIVE_TRIAL.store(true, std::sync::atomic::Ordering::Relaxed);
                return;
            }
            Ok(reply) => format!(
                "Hyprland replied: {}",
                reply.lines().next().unwrap_or_default()
            ),
            Err(e) => format!("Live: {e}"),
        };
        if let Some(status) = status.upgrade() {
            status.set_text(&text);
        }
    });
}

/// Put `value` in the draft (or remove the override for `None`), with undo.
pub(super) fn set(
    state: &Shared,
    status: &gtk::Label,
    setting: &Setting,
    value: Option<Value>,
) -> Result<(), String> {
    if let Some(v) = &value {
        setting.validate(v)?;
    }
    {
        let mut s = state.borrow_mut();
        if s.draft.values.get(&setting.id) == value.as_ref() {
            return Ok(());
        }
        s.remember(&setting.id)?;
        match value {
            Some(v) => s.draft.values.insert(setting.id.clone(), v),
            None => s.draft.values.remove(&setting.id),
        };
    }
    super::summary(state, status);
    follow(state, status, setting);
    Ok(())
}

pub(super) fn short_help(setting: &Setting) -> String {
    let help = presentation::help(setting);
    if help.is_empty() {
        return String::new();
    }
    let first = help
        .split(". ")
        .next()
        .unwrap_or(help)
        .trim_end_matches('.');
    let mut text: String = first.chars().take(90).collect();
    if first.chars().count() > 90 {
        text.push('…');
    }
    text
}

/// One setting as a row with its native control and a reset button that shows
/// while the draft overrides it.
fn row(state: &Shared, status: &gtk::Label, setting: &Setting) -> gtk::Widget {
    let is_set: std::rc::Rc<dyn Fn() -> bool> = {
        let (state, id) = (state.clone(), setting.id.clone());
        std::rc::Rc::new(move || state.borrow().draft.values.contains_key(&id))
    };
    let apply: std::rc::Rc<dyn Fn(Option<Value>)> = {
        let (state, status, setting) = (state.clone(), status.clone(), setting.clone());
        std::rc::Rc::new(move |value| {
            if let Err(e) = set(&state, &status, &setting, value) {
                status.set_text(&e);
            }
        })
    };
    let widget = control_row(
        setting,
        &super::human_name(&setting.id),
        &short_help(setting),
        shown(state, setting),
        "Use your config's value (remove from the draft)",
        is_set,
        apply,
    );
    widget.set_widget_name(&setting.id);
    widget
}

/// A row for `setting` showing `value`, with its native control. Every change
/// calls `apply` at once; a reset button (`apply(None)`) shows while `is_set`.
pub(super) fn control_row(
    setting: &Setting,
    title: &str,
    subtitle: &str,
    value: Option<Value>,
    reset_tip: &str,
    is_set: std::rc::Rc<dyn Fn() -> bool>,
    apply: std::rc::Rc<dyn Fn(Option<Value>)>,
) -> gtk::Widget {
    let (title, subtitle) = (title.to_owned(), subtitle.to_owned());
    let reset = gtk::Button::builder()
        .icon_name("edit-undo-symbolic")
        .tooltip_text(reset_tip)
        .valign(gtk::Align::Center)
        .build();
    reset.add_css_class("flat");
    reset.set_visible(is_set());
    let apply: std::rc::Rc<dyn Fn(Option<Value>)> = {
        let reset = reset.downgrade();
        std::rc::Rc::new(move |value| {
            apply(value);
            if let Some(reset) = reset.upgrade() {
                reset.set_visible(is_set());
            }
        })
    };
    {
        let apply = apply.clone();
        reset.connect_clicked(move |_| apply(None));
    }
    let tooltip = presentation::help(setting);
    let widget: gtk::Widget = if let Some((mut choices, _)) =
        super::choices::of(&setting.id, &setting.version)
    {
        if let Some(v) = value
            .as_ref()
            .filter(|v| !choices.iter().any(|c| &c.value == *v))
        {
            choices.push(super::choices::Choice {
                value: v.clone(),
                label: current_label(v),
            });
        }
        let labels: Vec<&str> = choices.iter().map(|c| c.label.as_str()).collect();
        let r = adw::ComboRow::builder()
            .title(&title)
            .subtitle(&subtitle)
            .model(&gtk::StringList::new(&labels))
            .build();
        if let Some(i) = value
            .as_ref()
            .and_then(|v| choices.iter().position(|c| &c.value == v))
        {
            r.set_selected(i as u32);
        }
        r.add_suffix(&reset);
        r.connect_selected_notify(move |r| {
            if let Some(c) = choices.get(r.selected() as usize) {
                apply(Some(c.value.clone()));
            }
        });
        r.upcast()
    } else {
        match (setting.kind.as_str(), &value) {
            ("Bool", _) => {
                let r = adw::SwitchRow::builder()
                    .title(&title)
                    .subtitle(&subtitle)
                    .active(matches!(value, Some(Value::Bool(true))))
                    .build();
                r.add_suffix(&reset);
                r.connect_active_notify(move |r| apply(Some(Value::Bool(r.is_active()))));
                r.upcast()
            }
            ("Int" | "Float", _) => {
                let float = setting.kind == "Float";
                let (low, high) = (
                    setting
                        .bounds
                        .min
                        .unwrap_or(if float { -1_000_000. } else { -2_147_483_648. }),
                    setting
                        .bounds
                        .max
                        .unwrap_or(if float { 1_000_000. } else { 2_147_483_647. }),
                );
                let step = if !float {
                    1.
                } else if high - low <= 2. {
                    0.05
                } else {
                    0.1
                };
                let r = adw::SpinRow::with_range(low, high, step);
                // Out-of-range input snaps to the nearest bound.
                r.set_update_policy(gtk::SpinButtonUpdatePolicy::Always);
                r.set_title(&title);
                r.set_subtitle(&subtitle);
                r.set_digits(if float { 2 } else { 0 });
                r.set_value(match value {
                    Some(Value::Int(v)) => v as f64,
                    Some(Value::Float(v)) => v,
                    _ => 0.,
                });
                r.add_suffix(&reset);
                r.connect_value_notify(move |r| {
                    apply(Some(if float {
                        Value::Float(r.value())
                    } else {
                        Value::Int(r.value() as i64)
                    }))
                });
                r.upcast()
            }
            ("CssGap", Some(Value::CssGap([t, r_, b, l]))) if t == r_ && t == b && t == l => {
                let r = adw::SpinRow::with_range(0., 1000., 1.);
                r.set_update_policy(gtk::SpinButtonUpdatePolicy::Always);
                r.set_title(&title);
                r.set_subtitle(&format!("{subtitle} (all sides)"));
                r.set_value(*t as f64);
                r.add_suffix(&reset);
                r.connect_value_notify(move |r| apply(Some(Value::CssGap([r.value() as i64; 4]))));
                r.upcast()
            }
            ("Color", _) => {
                let r = adw::ActionRow::builder()
                    .title(&title)
                    .subtitle(&subtitle)
                    .build();
                let button = super::controls::color_button(match value {
                    Some(Value::Color(c)) => c,
                    _ => 0xff000000,
                });
                button.set_valign(gtk::Align::Center);
                r.add_suffix(&reset);
                r.add_suffix(&button);
                button.connect_rgba_notify(move |b| {
                    apply(Some(Value::Color(super::controls::color_value(b))))
                });
                r.upcast()
            }
            ("Gradient", Some(Value::Gradient { colors, angle })) if colors.len() <= 4 => {
                let r = adw::ActionRow::builder()
                    .title(&title)
                    .subtitle(if colors.len() > 1 {
                        format!("Gradient at {angle}°")
                    } else {
                        subtitle.clone()
                    })
                    .build();
                r.add_suffix(&reset);
                let buttons: Vec<gtk::ColorDialogButton> = colors
                    .iter()
                    .map(|c| {
                        let b = super::controls::color_button(*c);
                        b.set_valign(gtk::Align::Center);
                        r.add_suffix(&b);
                        b
                    })
                    .collect();
                let angle = *angle;
                for b in &buttons {
                    let (all, apply) = (buttons.clone(), apply.clone());
                    b.connect_rgba_notify(move |_| {
                        apply(Some(Value::Gradient {
                            colors: all.iter().map(super::controls::color_value).collect(),
                            angle,
                        }))
                    });
                }
                r.upcast()
            }
            ("String", _) => {
                let r = adw::EntryRow::builder()
                    .title(&title)
                    .text(match &value {
                        Some(Value::String(t)) => t.as_str(),
                        _ => "",
                    })
                    .show_apply_button(true)
                    .build();
                r.add_suffix(&reset);
                r.connect_apply(move |r| apply(Some(Value::String(r.text().to_string()))));
                r.upcast()
            }
            _ => {
                // Gradients, per-side gaps, vectors: the full form behind an
                // expander, applied with a button.
                let r = adw::ExpanderRow::builder()
                    .title(&title)
                    .subtitle(
                        value
                            .as_ref()
                            .map_or_else(|| subtitle.clone(), presentation::value_text),
                    )
                    .build();
                r.add_suffix(&reset);
                let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
                body.set_margin_top(12);
                body.set_margin_bottom(12);
                body.set_margin_start(12);
                body.set_margin_end(12);
                let getter = super::controls::form(setting, value.clone(), &body);
                let set_button = gtk::Button::with_label("Apply");
                set_button.set_halign(gtk::Align::End);
                set_button.add_css_class("suggested-action");
                body.append(&set_button);
                let error = gtk::Label::builder().xalign(0.).wrap(true).build();
                error.add_css_class("error");
                body.append(&error);
                let weak = r.downgrade();
                set_button.connect_clicked(move |_| match getter() {
                    Ok(v) => {
                        error.set_text("");
                        if let Some(r) = weak.upgrade() {
                            r.set_subtitle(&presentation::value_text(&v));
                        }
                        apply(Some(v));
                    }
                    Err(e) => error.set_text(&e),
                });
                r.add_row(&body);
                r.upcast()
            }
        }
    };
    widget.set_tooltip_text(Some(tooltip));
    widget
}

/// A page's content, built from the current state.
pub(super) fn build(
    state: &Shared,
    status: &gtk::Label,
    name: &str,
    groups: &'static [Group],
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let (catalogue, version) = {
        let s = state.borrow();
        (s.catalogue.clone(), s.draft.version.clone())
    };
    if name == "appearance" {
        page.add(&preview_group(state));
        page.add(&theme_group(state, status, groups));
    }
    if name == "animations" {
        page.add(&studio_group(state));
    }
    for g in groups {
        let pref = adw::PreferencesGroup::builder().title(g.title).build();
        if let Some(d) = g.description {
            pref.set_description(Some(d));
        }
        for id in g.settings {
            if let Some(setting) = catalogue
                .iter()
                .find(|s| s.version == version && s.id == *id)
            {
                pref.add(&row(state, status, setting));
            }
        }
        for (title, subtitle, action) in g.editors {
            let r = adw::ActionRow::builder()
                .title(*title)
                .subtitle(*subtitle)
                .activatable(true)
                .action_name(*action)
                .build();
            r.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
            pref.add(&r);
        }
        page.add(&pref);
    }
    page
}

/// Hyprland settings that follow the desktop theme, and their values from `t`.
/// `kind` gives a setting's value kind in the edited version.
pub(super) fn theme_values(
    t: &super::desktop::theme::Tokens,
    kind: impl Fn(&str) -> Option<String>,
) -> Vec<(&'static str, Value)> {
    let colour = |c: &str| {
        super::desktop::theme::hex(c)
            .and_then(|(h, _)| u32::from_str_radix(&h[1..], 16).ok())
            .map(|rgb| 0xff00_0000 | rgb)
    };
    let mut out = Vec::new();
    for (id, c) in [
        ("general:col.active_border", &t.accent),
        ("general:col.inactive_border", &t.border),
    ] {
        let Some(c) = colour(c) else { continue };
        match kind(id).as_deref() {
            Some("Gradient") => out.push((
                id,
                Value::Gradient {
                    colors: vec![c],
                    angle: 0.,
                },
            )),
            Some("Color") => out.push((id, Value::Color(c))),
            _ => {}
        }
    }
    for (id, n) in [
        ("general:gaps_in", (t.gap / 2) as i64),
        ("general:gaps_out", t.gap as i64),
        ("general:border_size", t.border_width as i64),
        ("decoration:rounding", t.radius as i64),
    ] {
        match kind(id).as_deref() {
            Some("CssGap") => out.push((id, Value::CssGap([n; 4]))),
            Some("Int") => out.push((id, Value::Int(n))),
            _ => {}
        }
    }
    out
}

/// "Use Desktop Theme": borders, gaps and rounding from the shared theme into the draft.
fn theme_group(
    state: &Shared,
    status: &gtk::Label,
    groups: &'static [Group],
) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    let row = adw::ActionRow::builder()
        .title("Match the Desktop Theme")
        .subtitle("Border colours (accent on the focused window), border width, gaps and rounding from Desktop › Theme")
        .build();
    let button = gtk::Button::builder()
        .label("Use Theme")
        .valign(gtk::Align::Center)
        .build();
    button.set_widget_name("use-desktop-theme");
    row.add_suffix(&button);
    group.add(&row);
    let (state, status) = (state.clone(), status.clone());
    button.connect_clicked(move |b| {
        let tokens = super::desktop::theme::resolved("hyprland");
        let (catalogue, version) = {
            let s = state.borrow();
            (s.catalogue.clone(), s.draft.version.clone())
        };
        let find = |id: &str| {
            catalogue
                .iter()
                .find(|s| s.version == version && s.id == id)
        };
        let values = theme_values(&tokens, |id| find(id).map(|s| s.kind.clone()));
        let mut applied = 0;
        for (id, value) in values {
            if let Some(setting) = find(id) {
                match set(&state, &status, setting, Some(value)) {
                    Ok(()) => applied += 1,
                    Err(e) => status.set_text(&e),
                }
            }
        }
        if applied > 0 {
            status.set_text(&format!("{applied} settings now follow the desktop theme"));
        }
        // Show the new values: rebuild this page in place.
        let page = b.ancestor(adw::PreferencesPage::static_type());
        let host = page
            .as_ref()
            .and_then(|p| p.parent())
            .and_downcast::<gtk::Box>();
        if let (Some(page), Some(host)) = (page, host) {
            let (state, status) = (state.clone(), status.clone());
            gtk::glib::idle_add_local_once(move || {
                host.remove(&page);
                let page = build(&state, &status, "appearance", groups);
                page.set_vexpand(true);
                host.append(&page);
            });
        }
    });
    group
}

/// The Animations page opens with the Studio: what it does and a big way in.
fn studio_group(state: &Shared) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("card");
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 10);
    inner.set_margin_top(18);
    inner.set_margin_bottom(18);
    inner.set_margin_start(18);
    inner.set_margin_end(18);
    let title = gtk::Label::builder()
        .label("Animation Studio")
        .xalign(0.)
        .build();
    title.add_css_class("title-2");
    let count = {
        let s = state.borrow();
        s.animations
            .get(&s.draft.version)
            .map_or(0, |a| a.declarations.len())
    };
    let text = gtk::Label::builder()
        .label(format!(
            "Watch every animation play (windows, workspaces, fades, layers) and change its curve, speed and style with a live preview, then try it on Hyprland. {}",
            match count {
                0 => "Your config's animations appear after an import.".to_string(),
                1 => "1 animation declaration in the draft.".to_string(),
                n => format!("{n} animation declarations in the draft."),
            }
        ))
        .xalign(0.)
        .wrap(true)
        .build();
    text.add_css_class("dim-label");
    let open = gtk::Button::with_label("Open Animation Studio");
    open.set_halign(gtk::Align::Start);
    open.add_css_class("suggested-action");
    open.add_css_class("pill");
    open.set_action_name(Some("win.animation-studio"));
    inner.append(&title);
    inner.append(&text);
    inner.append(&open);
    card.append(&inner);
    group.add(&card);
    group
}

/// Appearance opens with the whole look: your config against the draft, live.
fn preview_group(state: &Shared) -> adw::PreferencesGroup {
    let (before, catalogue, version) = {
        let s = state.borrow();
        let v = s.draft.version.clone();
        (
            settings_preview::Look::of(&super::changes::baseline_values(&s, &v), &s.catalogue, &v),
            s.catalogue.clone(),
            v,
        )
    };
    let weak = std::rc::Rc::downgrade(state);
    let before_look = before.clone();
    let after = move || {
        weak.upgrade().map_or_else(
            || before.clone(),
            |s| settings_preview::Look::of(&s.borrow().draft.values, &catalogue, &version),
        )
    };
    let group = adw::PreferencesGroup::builder()
        .title("Preview")
        .description("A simulation of your config against the draft. Turn on Live in the header to see it on your desktop.")
        .build();
    let frame = gtk::Frame::new(None);
    frame.set_child(Some(&settings_preview::widget(before_look, after)));
    group.add(&frame);
    group
}

/// How a value that is none of a setting's choices is shown in its list:
/// an empty one is Hyprland's default, not "Empty".
pub(super) fn current_label(v: &Value) -> String {
    match v {
        Value::String(t) if t.is_empty() => "Default".into(),
        Value::String(t) => format!("Current: {t}"),
        other => format!("Current: {}", presentation::value_text(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyprland_editor_core::{catalogue, BASELINE};
    #[test]
    fn the_desktop_theme_sets_borders_gaps_and_rounding() {
        let catalogue = catalogue();
        let t = crate::desktop::theme::Tokens {
            accent: "#102030".into(),
            gap: 10,
            ..Default::default()
        };
        let kind = |id: &str| {
            catalogue
                .iter()
                .find(|s| s.version == BASELINE && s.id == id)
                .map(|s| s.kind.clone())
        };
        let values = theme_values(&t, kind);
        assert_eq!(values.len(), 6, "{values:?}");
        for (id, v) in &values {
            let setting = catalogue
                .iter()
                .find(|s| s.version == BASELINE && s.id == *id)
                .unwrap();
            setting.validate(v).unwrap();
        }
        let active = values
            .iter()
            .find(|v| v.0 == "general:col.active_border")
            .unwrap();
        assert!(matches!(&active.1, Value::Gradient { colors, .. } if colors == &[0xff10_2030]));
    }
    #[test]
    fn every_grouped_setting_exists_once() {
        let catalogue = catalogue();
        let mut seen = std::collections::BTreeSet::new();
        for (_, _, _, groups) in PAGES {
            for g in groups {
                for id in g.settings {
                    assert!(
                        catalogue
                            .iter()
                            .any(|s| s.version == BASELINE && s.id == *id),
                        "{id}"
                    );
                    assert!(seen.insert(*id), "{id} appears twice");
                }
            }
        }
    }
}

#[cfg(test)]
mod current_label_tests {
    use super::*;
    #[test]
    fn an_empty_value_reads_as_the_default() {
        assert_eq!(current_label(&Value::String(String::new())), "Default");
        assert_eq!(
            current_label(&Value::String("flat".into())),
            "Current: flat"
        );
    }
}
