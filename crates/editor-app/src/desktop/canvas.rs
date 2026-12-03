//! Custom designs (phase I): surfaces the user lays out element by element,
//! written as one Quickshell `shell.qml` (one process for the whole design).
//!
//! Stored in the design file under `parts.custom.options.surfaces`.
//! Quickshell API used here was checked against quickshell 0.3.0's source:
//! `PanelWindow` (anchors, margins, `exclusionMode`), `WlrLayershell.layer`,
//! `Hyprland.dispatch`, `Hyprland.workspaces`/`activeToplevel`,
//! `Quickshell.execDetached`, `SystemClock`, `UPower.displayDevice`,
//! `Pipewire.defaultAudioSink`, `Networking.devices`, `SystemTray.items`,
//! `FileView`, `Process` + `StdioCollector`.
use super::quickshell::{colour, reindent, string};
use super::theme::Tokens;
use serde::{Deserialize, Serialize};

/// Where a surface sits on each screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Place {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Center,
}

impl Place {
    pub const ALL: [(Place, &'static str); 9] = [
        (Place::Top, "Top edge"),
        (Place::Bottom, "Bottom edge"),
        (Place::Left, "Left edge"),
        (Place::Right, "Right edge"),
        (Place::TopLeft, "Top left corner"),
        (Place::TopRight, "Top right corner"),
        (Place::BottomLeft, "Bottom left corner"),
        (Place::BottomRight, "Bottom right corner"),
        (Place::Center, "Centre of the screen"),
    ];
    /// Edges can stretch along their length.
    pub fn edge(self) -> bool {
        matches!(
            self,
            Place::Top | Place::Bottom | Place::Left | Place::Right
        )
    }
    /// A vertical edge: stretching runs top to bottom.
    pub fn vertical(self) -> bool {
        matches!(self, Place::Left | Place::Right)
    }
    fn anchors(self, span: bool) -> &'static str {
        match (self, span) {
            (Place::Top, true) => "anchors.top: true; anchors.left: true; anchors.right: true",
            (Place::Bottom, true) => {
                "anchors.bottom: true; anchors.left: true; anchors.right: true"
            }
            (Place::Left, true) => "anchors.left: true; anchors.top: true; anchors.bottom: true",
            (Place::Right, true) => "anchors.right: true; anchors.top: true; anchors.bottom: true",
            (Place::Top, false) => "anchors.top: true",
            (Place::Bottom, false) => "anchors.bottom: true",
            (Place::Left, false) => "anchors.left: true",
            (Place::Right, false) => "anchors.right: true",
            (Place::TopLeft, _) => "anchors.top: true; anchors.left: true",
            (Place::TopRight, _) => "anchors.top: true; anchors.right: true",
            (Place::BottomLeft, _) => "anchors.bottom: true; anchors.left: true",
            (Place::BottomRight, _) => "anchors.bottom: true; anchors.right: true",
            (Place::Center, _) => "",
        }
    }
}

/// The layer-shell layer: above windows, below them (desktop widgets), or
/// above everything (on-screen displays).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Layer {
    #[default]
    Top,
    Bottom,
    Overlay,
}

/// What an edge-stretched surface keeps an element's position relative to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// What a text element shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub(crate) enum Source {
    Static {
        text: String,
    },
    /// A Qt date format such as `HH:mm` or `ddd d MMM`.
    Clock {
        format: String,
    },
    Window,
    Battery,
    Volume,
    Brightness,
    Network,
    Cpu,
    Memory,
    /// The focused workspace's name.
    Workspace,
    /// The active submap's name (empty outside one).
    Submap,
    /// The playing (else the first) media player's artist – title (MPRIS).
    Media,
    /// A shell command's output, run once or every `interval` seconds.
    Command {
        command: String,
        #[serde(default)]
        interval: u32,
    },
}

/// A value between 0 and 1 for a level bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Level {
    Battery,
    Volume,
    Brightness,
    Cpu,
    Memory,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub(crate) enum Kind {
    Text {
        source: Source,
    },
    Level {
        level: Level,
    },
    Workspaces,
    Tray,
    Image {
        path: String,
    },
    Shape {
        round: bool,
    },
    /// Elements side by side (or stacked with `vertical`), `spacing` px
    /// apart; the group is sized to fit them ([`fit_group`]).
    Group {
        #[serde(default)]
        vertical: bool,
        #[serde(default)]
        spacing: u32,
        #[serde(default)]
        children: Vec<Element>,
    },
}

/// Where a group's children sit, relative to the group: one after another
/// along its direction, centred across it.
pub(crate) fn group_layout(e: &Element) -> Vec<(i32, i32)> {
    let Kind::Group {
        vertical,
        spacing,
        children,
    } = &e.kind
    else {
        return vec![];
    };
    let mut along = 0i32;
    children
        .iter()
        .map(|c| {
            let at = if *vertical {
                ((e.w as i32 - c.w as i32) / 2, along)
            } else {
                (along, (e.h as i32 - c.h as i32) / 2)
            };
            along += if *vertical { c.h } else { c.w } as i32 + *spacing as i32;
            at
        })
        .collect()
}

/// Size a group to hold its children (at least 4 × 4).
pub(crate) fn fit_group(e: &mut Element) {
    if let Kind::Group {
        vertical,
        spacing,
        children,
    } = &e.kind
    {
        let gaps = spacing * children.len().saturating_sub(1) as u32;
        let sum = |f: fn(&Element) -> u32| children.iter().map(f).sum::<u32>() + gaps;
        let max = |f: fn(&Element) -> u32| children.iter().map(f).max().unwrap_or(0);
        let (w, h) = if *vertical {
            (max(|c| c.w), sum(|c| c.h))
        } else {
            (sum(|c| c.w), max(|c| c.h))
        };
        (e.w, e.h) = (w.max(4), h.max(4));
    }
}

/// `elements` and, inside groups, their children (depth first).
fn flat(elements: &[Element]) -> Vec<&Element> {
    let mut out = vec![];
    for e in elements {
        out.push(e);
        if let Kind::Group { children, .. } = &e.kind {
            out.extend(flat(children));
        }
    }
    out
}

/// What a click or scroll does.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub(crate) enum Action {
    #[default]
    None,
    /// A Hyprland dispatcher with its argument, e.g. `workspace +1`. With a
    /// `hyprland.lua` config Hyprland takes a Lua expression instead
    /// (Quickshell's `Hyprland.usingLua`): `lua`, or when empty what
    /// [`lua_dispatch`] makes of `dispatcher`.
    Dispatch {
        dispatcher: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        lua: String,
    },
    /// A shell command, started detached.
    Command {
        command: String,
    },
    ToggleMute,
    VolumeUp,
    VolumeDown,
    /// Play/pause, next or previous on the media player (MPRIS).
    MediaToggle,
    MediaNext,
    MediaPrevious,
}

/// Per-element overrides of the theme tokens; unset follows the theme.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Style {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<u32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Element {
    pub kind: Kind,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    #[serde(default)]
    pub align: Align,
    #[serde(default)]
    pub style: Style,
    #[serde(default)]
    pub on_click: Action,
    #[serde(default)]
    pub on_scroll_up: Action,
    #[serde(default)]
    pub on_scroll_down: Action,
}

impl Element {
    pub fn new(kind: Kind, x: i32, y: i32, w: u32, h: u32) -> Element {
        Element {
            kind,
            x,
            y,
            w,
            h,
            align: Align::Start,
            style: Style::default(),
            on_click: Action::None,
            on_scroll_up: Action::None,
            on_scroll_down: Action::None,
        }
    }
}

/// One custom surface: a bar, panel, corner widget or overlay.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Surface {
    pub name: String,
    pub place: Place,
    /// Stretch along its edge (edges only).
    pub span: bool,
    /// The designed size; a stretched surface keeps elements by their `align`.
    pub width: u32,
    pub height: u32,
    pub margin: u32,
    pub layer: Layer,
    /// Keep windows out of its area (edges only).
    pub reserve: bool,
    /// Draw the theme background behind it.
    pub background: bool,
    /// Always shown, or only for `hide_after` ms after a value changes (OSD).
    pub show: Show,
    pub hide_after: u32,
    pub elements: Vec<Element>,
}

/// When a surface is on screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Show {
    #[default]
    Always,
    /// When the volume or mute changes.
    OnVolume,
    /// When the screen brightness changes.
    OnBrightness,
}

impl Default for Surface {
    fn default() -> Self {
        Surface {
            name: "My Bar".into(),
            place: Place::Top,
            span: true,
            width: 1280,
            height: 36,
            margin: 0,
            layer: Layer::Top,
            reserve: true,
            background: true,
            show: Show::Always,
            hide_after: 1500,
            elements: vec![],
        }
    }
}

/// The surfaces stored in a design part's options.
pub(crate) fn surfaces(options: &serde_json::Map<String, serde_json::Value>) -> Vec<Surface> {
    options
        .get("surfaces")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

pub(crate) fn store(options: &mut serde_json::Map<String, serde_json::Value>, list: &[Surface]) {
    options.insert(
        "surfaces".into(),
        serde_json::to_value(list).unwrap_or_default(),
    );
}

/// Which shared readers a design needs.
#[derive(Default)]
struct Needs {
    clock: bool,
    seconds: bool,
    audio: bool,
    battery: bool,
    network: bool,
    cpu: bool,
    memory: bool,
    brightness: bool,
    tray: bool,
    layers: bool,
    submap: bool,
    media: bool,
    /// A surface shows on brightness changes: read it often, not every 5 s.
    fast_brightness: bool,
    commands: Vec<(String, u32)>,
}

fn needs(list: &[Surface]) -> Needs {
    let mut n = Needs::default();
    for s in list {
        n.layers |= s.layer != Layer::Top;
        match s.show {
            Show::Always => {}
            Show::OnVolume => n.audio = true,
            Show::OnBrightness => {
                n.brightness = true;
                n.fast_brightness = true;
            }
        }
        for e in flat(&s.elements) {
            let level = |l: Level, n: &mut Needs| match l {
                Level::Battery => n.battery = true,
                Level::Volume => n.audio = true,
                Level::Brightness => n.brightness = true,
                Level::Cpu => n.cpu = true,
                Level::Memory => n.memory = true,
            };
            match &e.kind {
                Kind::Text { source } => match source {
                    Source::Clock { format } => {
                        n.clock = true;
                        n.seconds |= format.contains('s');
                    }
                    Source::Battery => level(Level::Battery, &mut n),
                    Source::Volume => level(Level::Volume, &mut n),
                    Source::Brightness => level(Level::Brightness, &mut n),
                    Source::Cpu => level(Level::Cpu, &mut n),
                    Source::Memory => level(Level::Memory, &mut n),
                    Source::Network => n.network = true,
                    Source::Command { command, interval } => {
                        if !n.commands.iter().any(|(c, _)| c == command) {
                            n.commands.push((command.clone(), *interval));
                        }
                    }
                    Source::Submap => n.submap = true,
                    Source::Media => n.media = true,
                    Source::Static { .. } | Source::Window | Source::Workspace => {}
                },
                Kind::Level { level: l } => level(*l, &mut n),
                Kind::Tray => n.tray = true,
                Kind::Workspaces | Kind::Image { .. } | Kind::Shape { .. } | Kind::Group { .. } => {
                }
            }
            for a in [&e.on_click, &e.on_scroll_up, &e.on_scroll_down] {
                n.audio |= matches!(
                    a,
                    Action::ToggleMute | Action::VolumeUp | Action::VolumeDown
                );
                n.media |= matches!(
                    a,
                    Action::MediaToggle | Action::MediaNext | Action::MediaPrevious
                );
            }
        }
    }
    n
}

/// The first backlight device, read when the QML is written.
fn backlight_device() -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir("/sys/class/backlight")
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names.into_iter().next()
}

const AUDIO: &str =
    "(Pipewire.defaultAudioSink && Pipewire.defaultAudioSink.audio ? Pipewire.defaultAudioSink.audio : null)";

/// A 0–1 JavaScript expression for `level`.
fn level_expr(level: Level) -> String {
    match level {
        Level::Battery => "UPower.displayDevice.percentage".into(),
        Level::Volume => format!("({AUDIO} ? {AUDIO}.volume : 0)"),
        Level::Brightness => {
            "(backlightMax.text() ? Number(backlight.text()) / Number(backlightMax.text()) : 0)"
                .into()
        }
        Level::Cpu => "cpuState.usage".into(),
        Level::Memory => "memState.used".into(),
    }
}

fn percent(level: Level) -> String {
    format!("Math.round({} * 100) + \"%\"", level_expr(level))
}

/// The id of a command's process: one per distinct command.
fn command_id(list: &[(String, u32)], command: &str) -> String {
    let i = list.iter().position(|(c, _)| c == command).unwrap_or(0);
    format!("command{i}")
}

/// A JavaScript string expression for `source`.
fn text_expr(source: &Source, commands: &[(String, u32)]) -> String {
    match source {
        Source::Static { text } => string(text),
        Source::Clock { format } => format!("Qt.formatDateTime(clock.date, {})", string(format)),
        Source::Window => "(Hyprland.activeToplevel ? Hyprland.activeToplevel.title : \"\")".into(),
        Source::Workspace => {
            "(Hyprland.focusedWorkspace ? Hyprland.focusedWorkspace.name : \"\")".into()
        }
        Source::Submap => "submapState.name".into(),
        Source::Media => "(!mediaState.player ? \"\" : mediaState.player.trackArtist ? mediaState.player.trackArtist + \" – \" + mediaState.player.trackTitle : mediaState.player.trackTitle)".into(),
        Source::Battery => percent(Level::Battery),
        Source::Volume => format!(
            "(!{AUDIO} ? \"\" : {AUDIO}.muted ? \"Muted\" : Math.round({AUDIO}.volume * 100) + \"%\")"
        ),
        Source::Brightness => percent(Level::Brightness),
        Source::Cpu => percent(Level::Cpu),
        Source::Memory => percent(Level::Memory),
        Source::Network => "(Networking.devices.values.some(d => d.connected && d.type === DeviceType.Wifi) ? \"Wi-Fi\" : Networking.devices.values.some(d => d.connected) ? \"Wired\" : \"Offline\")".into(),
        Source::Command { command, .. } => {
            format!("{}Out.text.trim()", command_id(commands, command))
        }
    }
}

/// A Lua string literal (double quotes, escaped).
pub(crate) fn lua_string(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The Lua form (`hl.dsp.…`, as a `hyprland.lua` config takes it) of a
/// common classic dispatcher line, or `None` when it is not one of them.
/// Constructors and arguments as in the pinned catalogue (`data/actions.json`,
/// Hyprland 0.56.2); `workspace` follows Quickshell 0.3.0's own
/// `HyprlandWorkspace::activate` (`hl.dsp.focus({ workspace = "…" })`).
pub(crate) fn lua_dispatch(classic: &str) -> Option<String> {
    let classic = classic.trim();
    let (name, arg) = classic
        .split_once(char::is_whitespace)
        .map_or((classic, ""), |(n, a)| (n, a.trim()));
    let toggle = |constructor: &str| {
        arg.is_empty()
            .then(|| format!("hl.dsp.{constructor}({{ action = \"toggle\" }})"))
    };
    match name {
        "workspace" if !arg.is_empty() => Some(format!(
            "hl.dsp.focus({{ workspace = {} }})",
            lua_string(arg)
        )),
        "exec" if !arg.is_empty() => Some(format!("hl.dsp.exec_cmd({})", lua_string(arg))),
        "submap" if !arg.is_empty() => Some(format!("hl.dsp.submap({})", lua_string(arg))),
        "togglespecialworkspace" => Some(format!(
            "hl.dsp.workspace.toggle_special({})",
            if arg.is_empty() {
                String::new()
            } else {
                lua_string(arg)
            }
        )),
        "killactive" if arg.is_empty() => Some("hl.dsp.window.close()".into()),
        "forcekillactive" if arg.is_empty() => Some("hl.dsp.window.kill()".into()),
        "togglefloating" => toggle("window.float"),
        "pseudo" => toggle("window.pseudo"),
        "fullscreen" => match arg {
            "" | "0" => Some("hl.dsp.window.fullscreen()".into()),
            "1" => Some("hl.dsp.window.fullscreen({ mode = \"maximized\" })".into()),
            _ => None,
        },
        "exit" if arg.is_empty() => Some("hl.dsp.exit()".into()),
        _ => None,
    }
}

/// JavaScript statements for `action`, or None.
fn action_js(action: &Action) -> Option<String> {
    Some(match action {
        Action::None => return None,
        Action::Dispatch { dispatcher, lua } => {
            let classic = string(dispatcher);
            match (!lua.trim().is_empty())
                .then(|| lua.trim().to_string())
                .or_else(|| lua_dispatch(dispatcher))
            {
                Some(lua) => format!(
                    "Hyprland.dispatch(Hyprland.usingLua ? {} : {classic})",
                    string(&lua)
                ),
                None => format!(
                    "if (Hyprland.usingLua) console.warn({}); else Hyprland.dispatch({classic})",
                    string(&format!(
                        "\"{}\" has no Lua form: add one in Hyprland Editor",
                        dispatcher.trim()
                    ))
                ),
            }
        }
        Action::Command { command } => {
            format!(
                "Quickshell.execDetached([\"sh\", \"-c\", {}])",
                string(command)
            )
        }
        Action::ToggleMute => format!("if ({AUDIO}) {AUDIO}.muted = !{AUDIO}.muted"),
        Action::VolumeUp => {
            format!("if ({AUDIO}) {AUDIO}.volume = Math.min(1, {AUDIO}.volume + 0.05)")
        }
        Action::VolumeDown => {
            format!("if ({AUDIO}) {AUDIO}.volume = Math.max(0, {AUDIO}.volume - 0.05)")
        }
        Action::MediaToggle => {
            "if (mediaState.player && mediaState.player.canTogglePlaying) mediaState.player.togglePlaying()".into()
        }
        Action::MediaNext => {
            "if (mediaState.player && mediaState.player.canGoNext) mediaState.player.next()".into()
        }
        Action::MediaPrevious => {
            "if (mediaState.player && mediaState.player.canGoPrevious) mediaState.player.previous()".into()
        }
    })
}

/// The element's position expressions inside a surface designed at
/// `size` but possibly stretched: `align` keeps its distance to that edge.
fn position(e: &Element, s: &Surface) -> (String, String) {
    let along = |offset: i32, designed: u32, axis: &str| match e.align {
        Align::Start => offset.to_string(),
        Align::Center => format!("(parent.{axis} - {designed}) / 2 + {offset}"),
        Align::End => format!(
            "parent.{axis} - {}",
            i64::from(designed) - i64::from(offset)
        ),
    };
    let stretch = s.span && s.place.edge();
    if stretch && !s.place.vertical() {
        (along(e.x, s.width, "width"), e.y.to_string())
    } else if stretch {
        (e.x.to_string(), along(e.y, s.height, "height"))
    } else {
        (e.x.to_string(), e.y.to_string())
    }
}

fn element_qml(e: &Element, s: &Surface, t: &Tokens, commands: &[(String, u32)]) -> String {
    element_at(e, position(e, s), t, commands)
}

/// `e` as an `Item` at `(x, y)` (QML expressions).
fn element_at(
    e: &Element,
    (x, y): (String, String),
    t: &Tokens,
    commands: &[(String, u32)],
) -> String {
    let fg = colour(e.style.color.as_deref().unwrap_or(&t.text), 1.);
    let radius = e.style.radius.unwrap_or(t.radius).min(e.w.min(e.h) / 2);
    let size = e.style.font_size.unwrap_or(t.font_size).max(6);
    let weight = if e.style.bold { 700 } else { t.font_weight };
    let font = format!(
        "font.family: {}; font.pixelSize: {size}; font.weight: {weight}",
        string(&t.font)
    );
    let mut out = format!("Item {{\nx: {x}; y: {y}; width: {}; height: {}\n", e.w, e.h);
    if let Some(bg) = &e.style.background {
        if !matches!(e.kind, Kind::Shape { .. }) {
            out.push_str(&format!(
                "Rectangle {{ anchors.fill: parent; color: {}; radius: {radius} }}\n",
                colour(bg, 1.)
            ));
        }
    }
    match &e.kind {
        Kind::Text { source } => out.push_str(&format!(
            "Text {{\nanchors.fill: parent\nhorizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter\nelide: Text.ElideRight\ncolor: {fg}; {font}\ntext: {}\n}}\n",
            text_expr(source, commands)
        )),
        Kind::Level { level } => {
            let fill = colour(e.style.color.as_deref().unwrap_or(&t.accent), 1.);
            let track = colour(&t.muted, 0.35);
            out.push_str(&format!(
                "Rectangle {{ anchors.fill: parent; color: {track}; radius: {radius} }}\nRectangle {{\nheight: parent.height; radius: {radius}; color: {fill}\nwidth: parent.width * Math.max(0, Math.min(1, {}))\n}}\n",
                level_expr(*level)
            ));
        }
        Kind::Workspaces => {
            let cell = e.h.max(8);
            out.push_str(&format!(
                "Row {{\nanchors.verticalCenter: parent.verticalCenter\nspacing: 4\nRepeater {{\nmodel: Hyprland.workspaces\ndelegate: Rectangle {{\nid: ws\nrequired property var modelData\nvisible: modelData.id > 0\nwidth: Math.max(label.implicitWidth + 12, {cell}); height: {cell}; radius: {r}\ncolor: modelData.focused ? {accent} : \"transparent\"\nText {{\nid: label\nanchors.centerIn: parent\ntext: ws.modelData.name\ncolor: ws.modelData.focused ? {on} : {fg}\n{font}\n}}\nMouseArea {{ anchors.fill: parent; onClicked: ws.modelData.activate() }}\n}}\n}}\n}}\n",
                r = radius.min(cell / 2),
                accent = colour(&t.accent, 1.),
                on = colour(&t.accent_text, 1.),
            ));
        }
        Kind::Tray => out.push_str(&format!(
            "Row {{\nanchors.verticalCenter: parent.verticalCenter\nspacing: 6\nRepeater {{\nmodel: SystemTray.items\ndelegate: IconImage {{\nid: item\nrequired property var modelData\nsource: modelData.icon\nimplicitSize: {}\nMouseArea {{\nanchors.fill: parent\nacceptedButtons: Qt.LeftButton | Qt.RightButton\nonClicked: (mouse) => mouse.button === Qt.LeftButton ? item.modelData.activate() : item.modelData.secondaryActivate()\n}}\n}}\n}}\n}}\n",
            e.h.clamp(8, 64)
        )),
        // Decoded at its shown size, so a large picture costs little memory.
        Kind::Image { path } => out.push_str(&format!(
            "Image {{\nanchors.fill: parent\nsource: {}\nfillMode: Image.PreserveAspectCrop\nsourceSize.width: {}; sourceSize.height: {}\nasynchronous: true\n}}\n",
            string(&format!("file://{path}")),
            e.w,
            e.h
        )),
        Kind::Shape { round } => out.push_str(&format!(
            "Rectangle {{ anchors.fill: parent; color: {}; radius: {} }}\n",
            colour(e.style.background.as_deref().unwrap_or(&t.accent), 1.),
            if *round { e.w.min(e.h) / 2 } else { radius }
        )),
        Kind::Group { children, .. } => {
            out.push_str("clip: true\n");
            for (c, (cx, cy)) in children.iter().zip(group_layout(e)) {
                out.push_str(&element_at(c, (cx.to_string(), cy.to_string()), t, commands));
            }
        }
    }
    let click = action_js(&e.on_click);
    let up = action_js(&e.on_scroll_up);
    let down = action_js(&e.on_scroll_down);
    if click.is_some() || up.is_some() || down.is_some() {
        out.push_str("MouseArea {\nanchors.fill: parent\n");
        if let Some(js) = click {
            out.push_str(&format!("onClicked: {{ {js} }}\n"));
        }
        if up.is_some() || down.is_some() {
            out.push_str(&format!(
                "onWheel: (wheel) => {{ if (wheel.angleDelta.y > 0) {{ {} }} else {{ {} }} }}\n",
                up.unwrap_or_default(),
                down.unwrap_or_default()
            ));
        }
        out.push_str("}\n");
    }
    out.push_str("}\n");
    out
}

/// The `shell.qml` for every surface in `list`, drawn with tokens `t`.
/// The file the surfaces go into beside the bar's `shell.qml` when both run
/// in one Quickshell process.
pub(crate) const COMPONENT_FILE: &str = "Custom.qml";

/// The line the bar's `shell.qml` loads [`COMPONENT_FILE`] with.
pub(crate) const COMPONENT_LINE: &str = "Custom {} // hyprland-editor custom surfaces (Custom.qml)";

/// The surfaces as a component (`Scope` root, Quickshell's reload-aware
/// container) for [`COMPONENT_FILE`]; ids stay local to the file.
pub(crate) fn component_qml(list: &[Surface], t: &Tokens, title: &str) -> String {
    shell_qml(list, t, title).replacen("\nShellRoot {\n", "\nScope {\n", 1)
}

pub(crate) fn shell_qml(list: &[Surface], t: &Tokens, title: &str) -> String {
    let n = needs(list);
    let brightness = if n.brightness {
        backlight_device()
    } else {
        None
    };
    let mut imports = vec!["QtQuick", "Quickshell", "Quickshell.Hyprland"];
    if n.battery {
        imports.push("Quickshell.Services.UPower");
    }
    if n.audio {
        imports.push("Quickshell.Services.Pipewire");
    }
    if n.network {
        imports.push("Quickshell.Networking");
    }
    let reads = n.cpu || n.memory || brightness.is_some();
    if reads || !n.commands.is_empty() {
        imports.push("Quickshell.Io");
    }
    if n.layers {
        imports.push("Quickshell.Wayland");
    }
    if n.media {
        imports.push("Quickshell.Services.Mpris");
    }
    if n.tray {
        imports.push("Quickshell.Services.SystemTray");
        imports.push("Quickshell.Widgets");
    }
    let mut out = format!(
        "pragma ComponentBehavior: Bound\n// Custom design written by hyprland-editor for the desktop design {}.\n// Edits made here are replaced the next time the design is applied from the editor.\n",
        string(title)
    );
    for i in &imports {
        out.push_str(&format!("import {i}\n"));
    }
    out.push_str("\nShellRoot {\n");
    if n.clock {
        out.push_str(&format!(
            "SystemClock {{ id: clock; precision: SystemClock.{} }}\n",
            if n.seconds { "Seconds" } else { "Minutes" }
        ));
    }
    if n.audio {
        out.push_str("PwObjectTracker { objects: [Pipewire.defaultAudioSink] }\n");
    }
    if n.submap {
        // Hyprland sends `submap>>NAME`, with an empty name on reset.
        out.push_str("QtObject { id: submapState; property string name: \"\" }\nConnections {\ntarget: Hyprland\nfunction onRawEvent(event) { if (event.name === \"submap\") submapState.name = event.data }\n}\n");
    }
    if n.media {
        // The playing player, else the first one.
        out.push_str("QtObject {\nid: mediaState\nproperty var player: Mpris.players.values.find(p => p.isPlaying) || (Mpris.players.values.length > 0 ? Mpris.players.values[0] : null)\n}\n");
    }
    if reads {
        // File reads every 5 s; no process per tick.
        let mut reload = vec![];
        if n.cpu {
            out.push_str("QtObject { id: cpuState; property real usage: 0; property real idle: 0; property real total: 0 }\nFileView {\nid: procStat\npath: \"/proc/stat\"\nonLoaded: {\nconst f = text().split(\"\\n\")[0].trim().split(/\\s+/).slice(1).map(Number);\nconst idle = f[3] + (f[4] || 0);\nconst total = f.reduce((a, b) => a + b, 0);\nif (cpuState.total > 0 && total > cpuState.total)\ncpuState.usage = 1 - (idle - cpuState.idle) / (total - cpuState.total);\ncpuState.idle = idle;\ncpuState.total = total;\n}\n}\n");
            reload.push("procStat.reload()");
        }
        if n.memory {
            out.push_str("QtObject { id: memState; property real used: 0 }\nFileView {\nid: procMem\npath: \"/proc/meminfo\"\nonLoaded: {\nlet total = 0, avail = 0;\nfor (const line of text().split(\"\\n\")) {\nconst p = line.split(/\\s+/);\nif (p[0] === \"MemTotal:\") total = Number(p[1]);\nelse if (p[0] === \"MemAvailable:\") avail = Number(p[1]);\n}\nif (total) memState.used = 1 - avail / total;\n}\n}\n");
            reload.push("procMem.reload()");
        }
        if let Some(device) = &brightness {
            let dir = format!("/sys/class/backlight/{device}");
            out.push_str(&format!(
                "FileView {{ id: backlight; path: {} }}\nFileView {{ id: backlightMax; path: {} }}\n",
                string(&format!("{dir}/brightness")),
                string(&format!("{dir}/max_brightness"))
            ));
            if n.fast_brightness {
                // Quick enough for a popup; a tiny sysfs read.
                out.push_str("Timer { interval: 250; running: true; repeat: true; onTriggered: backlight.reload() }\n");
            } else {
                reload.push("backlight.reload()");
            }
        }
        if !reload.is_empty() {
            out.push_str(&format!(
                "Timer {{ interval: 5000; running: true; repeat: true; onTriggered: {{ {} }} }}\n",
                reload.join("; ")
            ));
        }
    }
    if n.brightness && brightness.is_none() {
        // No backlight on this machine: brightness reads stay empty.
        out.push_str("QtObject { id: backlight; function text() { return \"\" } }\nQtObject { id: backlightMax; function text() { return \"\" } }\n");
    }
    for (i, (command, interval)) in n.commands.iter().enumerate() {
        out.push_str(&format!(
            "Process {{ id: command{i}; command: [\"sh\", \"-c\", {}]; running: true; stdout: StdioCollector {{ id: command{i}Out }} }}\n",
            string(command)
        ));
        if *interval > 0 {
            out.push_str(&format!(
                "Timer {{ interval: {}; running: true; repeat: true; onTriggered: command{i}.running = true }}\n",
                interval.max(&1) * 1000
            ));
        }
    }
    for (i, s) in list.iter().enumerate() {
        let watched = match s.show {
            Show::Always => None,
            Show::OnVolume => Some(format!(
                "({AUDIO} ? {AUDIO}.volume + ({AUDIO}.muted ? 2 : 0) : -1)"
            )),
            Show::OnBrightness => Some(level_expr(Level::Brightness)),
        };
        if let Some(watched) = &watched {
            // Shown after a change, hidden `hide_after` ms later; changes in
            // the first 1.5 s (values arriving at start) show nothing.
            out.push_str(&format!(
                "QtObject {{\nid: popup{i}\nproperty bool shown: false\nproperty bool ready: false\nproperty real watched: {watched}\nonWatchedChanged: if (ready) {{ shown = true; popup{i}Hide.restart() }}\n}}\nTimer {{ id: popup{i}Hide; interval: {}; onTriggered: popup{i}.shown = false }}\nTimer {{ interval: 1500; running: true; onTriggered: popup{i}.ready = true }}\n",
                s.hide_after.max(100)
            ));
        }
        let stretch = s.span && s.place.edge();
        let size = match (stretch, s.place.vertical()) {
            (true, false) => format!("implicitHeight: {}", s.height),
            (true, true) => format!("implicitWidth: {}", s.width),
            _ => format!("implicitWidth: {}; implicitHeight: {}", s.width, s.height),
        };
        let mut window = format!(
            "\n// {}\nVariants {{\nmodel: Quickshell.screens\nPanelWindow {{\nrequired property var modelData\nscreen: modelData\n{}\n{size}\nmargins.top: {m}; margins.bottom: {m}; margins.left: {m}; margins.right: {m}\ncolor: \"transparent\"\n",
            s.name.replace('\n', " "),
            s.place.anchors(stretch),
            m = s.margin
        );
        if watched.is_some() {
            window.push_str(&format!("visible: popup{i}.shown\n"));
        }
        if !(s.reserve && s.place.edge()) || watched.is_some() {
            window.push_str("exclusionMode: ExclusionMode.Ignore\n");
        }
        match s.layer {
            Layer::Top => {}
            Layer::Bottom => window.push_str("WlrLayershell.layer: WlrLayer.Bottom\n"),
            Layer::Overlay => window.push_str("WlrLayershell.layer: WlrLayer.Overlay\n"),
        }
        if s.background {
            window.push_str(&format!(
                "Rectangle {{ anchors.fill: parent; color: {}; radius: {} }}\n",
                colour(&t.background, t.opacity),
                t.radius.min(s.width.min(s.height) / 2)
            ));
        }
        for e in &s.elements {
            window.push_str(&element_qml(e, s, t, &n.commands));
        }
        window.push_str("}\n}\n");
        out.push_str(&window);
    }
    out.push_str("}\n");
    reindent(&out)
}

/// A starting point for a new surface of each kind.
pub(crate) fn starter(kind: &str) -> Surface {
    let text = |source: Source, x, w| Element::new(Kind::Text { source }, x, 0, w, 36);
    match kind {
        // A volume popup (OSD): shown for 1.5 s after the volume changes.
        "osd" => Surface {
            name: "Volume Popup".into(),
            place: Place::Bottom,
            span: false,
            width: 320,
            height: 56,
            margin: 96,
            layer: Layer::Overlay,
            reserve: false,
            background: true,
            show: Show::OnVolume,
            hide_after: 1500,
            elements: vec![
                Element::new(
                    Kind::Text {
                        source: Source::Volume,
                    },
                    16,
                    12,
                    64,
                    32,
                ),
                Element::new(
                    Kind::Level {
                        level: Level::Volume,
                    },
                    88,
                    24,
                    216,
                    8,
                ),
            ],
        },
        "widget" => Surface {
            name: "Desktop Clock".into(),
            place: Place::TopRight,
            span: false,
            width: 260,
            height: 120,
            margin: 40,
            layer: Layer::Bottom,
            reserve: false,
            background: false,
            show: Show::Always,
            hide_after: 1500,
            elements: vec![
                Element {
                    style: Style {
                        font_size: Some(48),
                        bold: true,
                        ..Style::default()
                    },
                    ..Element::new(
                        Kind::Text {
                            source: Source::Clock {
                                format: "HH:mm".into(),
                            },
                        },
                        0,
                        0,
                        260,
                        72,
                    )
                },
                Element::new(
                    Kind::Text {
                        source: Source::Clock {
                            format: "dddd d MMMM".into(),
                        },
                    },
                    0,
                    76,
                    260,
                    32,
                ),
            ],
        },
        "panel" => Surface {
            name: "Side Panel".into(),
            place: Place::Right,
            span: true,
            width: 320,
            height: 720,
            margin: 8,
            layer: Layer::Top,
            reserve: false,
            background: true,
            show: Show::Always,
            hide_after: 1500,
            elements: vec![
                Element::new(
                    Kind::Text {
                        source: Source::Clock {
                            format: "HH:mm".into(),
                        },
                    },
                    16,
                    16,
                    288,
                    48,
                ),
                Element::new(
                    Kind::Text {
                        source: Source::Volume,
                    },
                    16,
                    80,
                    80,
                    24,
                ),
                Element::new(
                    Kind::Level {
                        level: Level::Volume,
                    },
                    104,
                    88,
                    200,
                    8,
                ),
                Element::new(
                    Kind::Text {
                        source: Source::Cpu,
                    },
                    16,
                    112,
                    80,
                    24,
                ),
                Element::new(Kind::Level { level: Level::Cpu }, 104, 120, 200, 8),
                Element::new(
                    Kind::Text {
                        source: Source::Memory,
                    },
                    16,
                    144,
                    80,
                    24,
                ),
                Element::new(
                    Kind::Level {
                        level: Level::Memory,
                    },
                    104,
                    152,
                    200,
                    8,
                ),
            ],
        },
        _ => Surface {
            elements: vec![
                Element::new(Kind::Workspaces, 8, 4, 200, 28),
                Element {
                    align: Align::Center,
                    ..text(Source::Window, 440, 400)
                },
                Element {
                    align: Align::End,
                    on_click: Action::ToggleMute,
                    on_scroll_up: Action::VolumeUp,
                    on_scroll_down: Action::VolumeDown,
                    ..text(Source::Volume, 1080, 80)
                },
                Element {
                    align: Align::End,
                    ..text(
                        Source::Clock {
                            format: "HH:mm".into(),
                        },
                        1180,
                        92,
                    )
                },
            ],
            ..Surface::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn balanced(qml: &str) -> bool {
        let (mut depth, mut in_string, mut escaped) = (0i32, false, false);
        for c in qml.chars() {
            if in_string {
                match (escaped, c) {
                    (true, _) => escaped = false,
                    (false, '\\') => escaped = true,
                    (false, '"') => in_string = false,
                    _ => {}
                }
                continue;
            }
            match c {
                '"' => in_string = true,
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            if depth < 0 {
                return false;
            }
        }
        depth == 0 && !in_string
    }
    #[test]
    fn starters_generate_balanced_qml_in_one_process() {
        let list = vec![starter("bar"), starter("panel"), starter("widget")];
        let qml = shell_qml(&list, &Tokens::default(), "Test");
        assert!(balanced(&qml), "{qml}");
        assert_eq!(qml.matches("PanelWindow {").count(), 3);
        assert_eq!(qml.matches("ShellRoot").count(), 1);
        assert!(
            qml.contains("import Quickshell.Wayland")
                && qml.contains("WlrLayershell.layer: WlrLayer.Bottom")
        );
        assert!(qml.contains("precision: SystemClock.Minutes"));
        assert!(qml.contains("procStat.reload()") && qml.contains("procMem.reload()"));
        assert!(qml.contains("onWheel"));
    }
    #[test]
    fn stretched_surfaces_keep_elements_by_their_edge() {
        let s = starter("bar");
        let qml = shell_qml(std::slice::from_ref(&s), &Tokens::default(), "x");
        // The clock is designed 1180 px into a 1280 px bar, aligned to the end.
        assert!(
            qml.contains("x: parent.width - 100; y: 0; width: 92"),
            "{qml}"
        );
        assert!(qml.contains("x: (parent.width - 1280) / 2 + 440"));
        assert!(qml.contains("anchors.top: true; anchors.left: true; anchors.right: true"));
        assert!(!qml.contains("ExclusionMode.Ignore"));
    }
    #[test]
    fn actions_and_commands() {
        let mut s = Surface {
            span: false,
            place: Place::Center,
            ..Surface::default()
        };
        let mut e = Element::new(
            Kind::Text {
                source: Source::Command {
                    command: "date +%s".into(),
                    interval: 30,
                },
            },
            0,
            0,
            100,
            30,
        );
        e.on_click = Action::Dispatch {
            dispatcher: "workspace +1".into(),
            lua: String::new(),
        };
        e.on_scroll_up = Action::Command {
            command: "notify-send hi".into(),
        };
        s.elements = vec![e.clone(), e];
        let qml = shell_qml(&[s], &Tokens::default(), "x");
        assert!(balanced(&qml));
        assert_eq!(
            qml.matches("Process {").count(),
            1,
            "one process per distinct command"
        );
        assert!(qml.contains("interval: 30000"));
        assert!(qml.contains(
            "Hyprland.dispatch(Hyprland.usingLua ? \"hl.dsp.focus({ workspace = \\\"+1\\\" })\" : \"workspace +1\")"
        ));
        assert!(qml.contains("Quickshell.execDetached([\"sh\", \"-c\", \"notify-send hi\"])"));
        assert!(qml.contains("exclusionMode: ExclusionMode.Ignore"));
        assert!(!qml.contains("Pipewire"));
    }
    #[test]
    fn workspace_submap_and_media_sources() {
        let mut s = starter("widget");
        let text = |source| Element::new(Kind::Text { source }, 0, 0, 40, 20);
        s.elements = vec![
            text(Source::Workspace),
            text(Source::Submap),
            text(Source::Media),
        ];
        s.elements[2].on_click = Action::MediaToggle;
        let qml = shell_qml(std::slice::from_ref(&s), &Tokens::default(), "x");
        assert!(balanced(&qml), "{qml}");
        assert!(qml.contains("Hyprland.focusedWorkspace.name"));
        assert_eq!(qml.matches("id: submapState").count(), 1);
        assert!(qml.contains("function onRawEvent(event)"));
        assert!(qml.contains("import Quickshell.Services.Mpris"));
        assert!(qml.contains("mediaState.player.togglePlaying()"));
        s.elements.truncate(1);
        let qml = shell_qml(&[s], &Tokens::default(), "x");
        assert!(!qml.contains("Mpris") && !qml.contains("submapState"));
    }
    #[test]
    fn groups_lay_out_and_generate_their_children() {
        let text = |t: &str, w| {
            Element::new(
                Kind::Text {
                    source: Source::Static { text: t.into() },
                },
                0,
                0,
                w,
                20,
            )
        };
        let mut g = Element::new(
            Kind::Group {
                vertical: false,
                spacing: 8,
                children: vec![text("a", 40), text("b", 60)],
            },
            10,
            4,
            0,
            0,
        );
        if let Kind::Group { children, .. } = &mut g.kind {
            children[1].h = 30;
            children[1].kind = Kind::Text {
                source: Source::Command {
                    command: "date".into(),
                    interval: 0,
                },
            };
        }
        fit_group(&mut g);
        assert_eq!((g.w, g.h), (108, 30));
        assert_eq!(group_layout(&g), vec![(0, 5), (48, 0)]);
        if let Kind::Group { vertical, .. } = &mut g.kind {
            *vertical = true;
        }
        fit_group(&mut g);
        assert_eq!((g.w, g.h), (60, 58));
        assert_eq!(group_layout(&g), vec![(10, 0), (0, 28)]);
        let mut s = starter("widget");
        s.elements = vec![g];
        let qml = shell_qml(&[s.clone()], &Tokens::default(), "x");
        assert!(balanced(&qml), "{qml}");
        assert!(qml.contains("clip: true") && qml.contains("x: 0; y: 28; width: 60; height: 30"));
        // Children's sources are read like top-level ones.
        assert_eq!(qml.matches("Process {").count(), 1);
        let back: Vec<Surface> = {
            let mut options = serde_json::Map::new();
            store(&mut options, &[s.clone()]);
            surfaces(&options)
        };
        assert_eq!(back, vec![s]);
    }
    #[test]
    fn popups_show_after_a_change_and_hide_again() {
        let mut list = vec![starter("osd"), starter("osd")];
        list[1].show = Show::OnBrightness;
        list[1].hide_after = 900;
        let qml = shell_qml(&list, &Tokens::default(), "x");
        assert!(balanced(&qml), "{qml}");
        assert!(qml.contains("id: popup0") && qml.contains("visible: popup0.shown"));
        assert!(qml.contains(".muted ? 2 : 0"));
        assert!(qml.contains("id: popup1Hide; interval: 900"));
        assert!(qml.contains("import Quickshell.Services.Pipewire"));
        assert_eq!(
            qml.matches("exclusionMode: ExclusionMode.Ignore").count(),
            2
        );
        // Always-shown surfaces have none of it.
        let qml = shell_qml(&[starter("widget")], &Tokens::default(), "x");
        assert!(!qml.contains("popup") && !qml.contains("visible:"));
    }
    #[test]
    fn surfaces_also_generate_as_a_scope_component() {
        let list = vec![starter("bar"), starter("widget")];
        let qml = component_qml(&list, &Tokens::default(), "Test");
        assert!(balanced(&qml));
        assert!(!qml.contains("ShellRoot") && qml.contains("\nScope {\n"));
        assert_eq!(qml.matches("PanelWindow {").count(), 2);
    }
    #[test]
    fn common_dispatchers_have_lua_forms() {
        for (classic, lua) in [
            ("workspace +1", "hl.dsp.focus({ workspace = \"+1\" })"),
            (
                "workspace name:\"x\"",
                "hl.dsp.focus({ workspace = \"name:\\\"x\\\"\" })",
            ),
            ("exec  kitty", "hl.dsp.exec_cmd(\"kitty\")"),
            ("killactive", "hl.dsp.window.close()"),
            (
                "togglefloating",
                "hl.dsp.window.float({ action = \"toggle\" })",
            ),
            (
                "fullscreen 1",
                "hl.dsp.window.fullscreen({ mode = \"maximized\" })",
            ),
            (
                "togglespecialworkspace",
                "hl.dsp.workspace.toggle_special()",
            ),
            ("submap resize", "hl.dsp.submap(\"resize\")"),
            ("exit", "hl.dsp.exit()"),
        ] {
            assert_eq!(lua_dispatch(classic).as_deref(), Some(lua), "{classic}");
        }
        for classic in [
            "movefocus l",
            "workspace",
            "togglefloating address:0x1",
            "fullscreen 2",
        ] {
            assert_eq!(lua_dispatch(classic), None, "{classic}");
        }
        // An own Lua form wins; without any, Lua configs get a warning.
        let js = action_js(&Action::Dispatch {
            dispatcher: "movefocus l".into(),
            lua: "hl.dsp.focus({ direction = \"left\" })".into(),
        })
        .unwrap();
        assert!(js.contains("Hyprland.usingLua ? \"hl.dsp.focus({ direction = \\\"left\\\" })\""));
        let js = action_js(&Action::Dispatch {
            dispatcher: "movefocus l".into(),
            lua: String::new(),
        })
        .unwrap();
        assert!(
            js.starts_with("if (Hyprland.usingLua) console.warn("),
            "{js}"
        );
        assert!(
            js.ends_with("else Hyprland.dispatch(\"movefocus l\")"),
            "{js}"
        );
    }
    #[test]
    fn surfaces_round_trip_through_part_options() {
        let list = vec![starter("bar"), starter("widget")];
        let mut options = serde_json::Map::new();
        store(&mut options, &list);
        assert_eq!(surfaces(&options), list);
        assert!(surfaces(&serde_json::Map::new()).is_empty());
    }
}

/// Writes the starter designs for checking with `qmllint` or a real Quickshell:
/// `HYE_CANVAS_OUT=<dir> cargo test -p hyprland-editor --bin hyprland-editor dump_canvas -- --ignored`.
#[cfg(test)]
#[test]
#[ignore]
fn dump_canvas_samples() {
    let Some(dir) = std::env::var_os("HYE_CANVAS_OUT").map(std::path::PathBuf::from) else {
        return;
    };
    let mut list = vec![starter("bar"), starter("panel"), starter("widget")];
    list[0]
        .elements
        .push(Element::new(Kind::Tray, 900, 4, 120, 28));
    list[1].elements.push(Element::new(
        Kind::Text {
            source: Source::Battery,
        },
        16,
        180,
        80,
        24,
    ));
    list[1].elements.push(Element::new(
        Kind::Level {
            level: Level::Brightness,
        },
        104,
        188,
        200,
        8,
    ));
    list[1].elements.push(Element::new(
        Kind::Text {
            source: Source::Network,
        },
        16,
        212,
        120,
        24,
    ));
    list[1]
        .elements
        .push(Element::new(Kind::Shape { round: true }, 16, 250, 40, 40));
    list[1].elements.push(Element::new(
        Kind::Image {
            path: "/usr/share/pixmaps/x.png".into(),
        },
        64,
        250,
        40,
        40,
    ));
    list[2].elements[0].on_click = Action::Dispatch {
        dispatcher: "workspace 1".into(),
        lua: String::new(),
    };
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("shell.qml"),
        shell_qml(&list, &Tokens::default(), "Samples"),
    )
    .unwrap();
}
