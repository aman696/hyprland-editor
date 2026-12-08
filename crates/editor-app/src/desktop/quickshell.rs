//! The bar as a Quickshell config: one `shell.qml` generated from the bar
//! layout (the same model as the Waybar designer), the bar's resolved theme
//! tokens and its design. Checked against Quickshell 0.3.0's QML API.
//!
//! Lightweight by construction: Hyprland state comes from Quickshell's
//! event-socket service, the clock ticks per minute unless it shows seconds,
//! and battery, audio, network and tray are D-Bus/PipeWire services, so
//! nothing polls or spawns processes.
use super::theme::{hex, Tokens};
use super::waybar::{Bar, ZONES};

/// Modules the Quickshell bar can show, by Waybar module name.
pub(crate) const SUPPORTED: [&str; 13] = [
    "backlight",
    "hyprland/submap",
    "idle_inhibitor",
    "cpu",
    "memory",
    "temperature",
    "hyprland/workspaces",
    "hyprland/window",
    "clock",
    "battery",
    "network",
    "pulseaudio",
    "tray",
];

/// The modules in `bar` this generator leaves out.
pub(crate) fn unsupported(bar: &Bar) -> Vec<String> {
    ZONES
        .iter()
        .flat_map(|(z, _)| bar.zone(z))
        .filter(|m| !SUPPORTED.contains(&m.as_str()) && !m.starts_with("custom/"))
        .collect()
}

/// A QML id for a custom module: `custom/weather` → `custom_weather`.
fn custom_id(name: &str) -> String {
    let tail: String = name
        .trim_start_matches("custom/")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("custom_{tail}")
}

/// The backlight device: Waybar's `device` option, else the first one in /sys.
pub(crate) fn backlight_device(bar: &Bar) -> Option<String> {
    if let Some(d) = bar
        .option("backlight", "device")
        .filter(|d| !d.contains('/'))
    {
        return Some(d);
    }
    let mut names: Vec<String> = std::fs::read_dir("/sys/class/backlight")
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .collect();
    names.sort();
    names.into_iter().next()
}

/// A QML colour literal: `"#rrggbb"`, or `"#aarrggbb"` below full opacity.
pub(crate) fn colour(c: &str, alpha: f64) -> String {
    let (h, a) = hex(c).unwrap_or_else(|| ("#808080".into(), 1.));
    let a = (a * alpha).clamp(0., 1.);
    if a >= 0.999 {
        format!("\"{h}\"")
    } else {
        format!("\"#{:02x}{}\"", (a * 255.).round() as u8, &h[1..])
    }
}

/// A QML string literal.
pub(crate) fn string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// Waybar's strftime clock format (`{:%H:%M}`) as a Qt date format, and
/// whether it shows seconds.
pub(crate) fn qt_format(waybar: &str) -> (String, bool) {
    let inner = waybar
        .find("{:")
        .and_then(|start| {
            let rest = &waybar[start + 2..];
            rest.find('}').map(|end| &rest[..end])
        })
        .unwrap_or("%H:%M");
    let mut out = String::new();
    let mut literal = String::new();
    let flush = |out: &mut String, literal: &mut String| {
        // Letters and quotes would be read as format codes: quote them.
        if literal.chars().any(|c| c.is_alphabetic() || c == '\'') {
            out.push('\'');
            out.push_str(&literal.replace('\'', "''"));
            out.push('\'');
        } else {
            out.push_str(literal);
        }
        literal.clear();
    };
    let mut seconds = false;
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            literal.push(c);
            continue;
        }
        let code = match chars.next() {
            Some('H') => "HH",
            Some('I') => "hh",
            Some('M') => "mm",
            Some('S') => {
                seconds = true;
                "ss"
            }
            Some('p') => "AP",
            Some('A') => "dddd",
            Some('a') => "ddd",
            Some('d') => "dd",
            Some('e') => "d",
            Some('B') => "MMMM",
            Some('b') => "MMM",
            Some('m') => "MM",
            Some('Y') => "yyyy",
            Some('y') => "yy",
            Some('R') => "HH:mm",
            Some('T') => {
                seconds = true;
                "HH:mm:ss"
            }
            Some('%') => {
                literal.push('%');
                continue;
            }
            _ => continue,
        };
        flush(&mut out, &mut literal);
        out.push_str(code);
    }
    flush(&mut out, &mut literal);
    (out, seconds)
}

struct Look {
    bar: String,
    text: String,
    muted: String,
    accent: String,
    on_accent: String,
    radius: u32,
    pad: u32,
    font: String,
    size: u32,
    weight: u32,
    thick: i64,
    vertical: bool,
}

impl Look {
    fn text_props(&self, color: &str) -> String {
        format!(
            "color: {color}; font.family: {}; font.pixelSize: {}; font.weight: {}",
            string(&self.font),
            self.size,
            self.weight
        )
    }
}

/// One module's QML body, and a visibility binding for its slot.
fn module(name: &str, look: &Look, bar: &Bar) -> Option<(String, Option<&'static str>)> {
    let text = look.text_props(&look.text);
    let body = match name {
        "hyprland/workspaces" => {
            let size = (look.thick as f64 * 0.7).round() as i64;
            let layout = if look.vertical { "Column" } else { "Row" };
            format!(
                "{layout} {{
                spacing: 4
                Repeater {{
                    model: Hyprland.workspaces
                    delegate: Rectangle {{
                        id: ws
                        required property var modelData
                        visible: modelData.id > 0
                        width: Math.max(label.implicitWidth + 12, {size})
                        height: {size}
                        radius: {r}
                        color: modelData.focused ? {accent} : \"transparent\"
                        Text {{
                            id: label
                            anchors.centerIn: parent
                            text: ws.modelData.name
                            color: ws.modelData.focused ? {on_accent} : (ws.modelData.active ? {fg} : {muted})
                            font.family: {font}; font.pixelSize: {fs}; font.weight: {fw}
                        }}
                        MouseArea {{ anchors.fill: parent; onClicked: ws.modelData.activate() }}
                    }}
                }}
            }}",
                r = look.radius.min(size as u32 / 2),
                accent = look.accent,
                on_accent = look.on_accent,
                fg = look.text,
                muted = look.muted,
                font = string(&look.font),
                fs = look.size,
                fw = look.weight,
            )
        }
        "hyprland/window" if !look.vertical => format!(
            "Text {{
                {text}
                text: Hyprland.activeToplevel ? Hyprland.activeToplevel.title : \"\"
                elide: Text.ElideRight
                width: Math.min(implicitWidth, 360)
            }}"
        ),
        "hyprland/window" => return None,
        // Shown only while a submap is active, like Waybar.
        "hyprland/submap" => {
            return Some((
                format!("Text {{ {text}; text: submapState.name }}"),
                Some("submapState.name !== \"\""),
            ))
        }
        // Click to keep the session awake while this bar is shown.
        "idle_inhibitor" => format!(
            "Text {{
                {text}
                text: idleState.on ? \"Awake: on\" : \"Awake: off\"
                MouseArea {{ anchors.fill: parent; onClicked: idleState.on = !idleState.on }}
                IdleInhibitor {{ window: panel; enabled: idleState.on }}
            }}"
        ),
        "cpu" => format!("Text {{ {text}; text: \"CPU \" + Math.round(cpuState.usage * 100) + \"%\" }}"),
        "memory" => format!(
            "Text {{
                {text}
                text: {{
                    let total = 0, avail = 0;
                    for (const line of procMem.text().split(\"\\n\")) {{
                        const p = line.split(/\\s+/);
                        if (p[0] === \"MemTotal:\") total = Number(p[1]);
                        else if (p[0] === \"MemAvailable:\") avail = Number(p[1]);
                    }}
                    return total ? \"RAM \" + Math.round((1 - avail / total) * 100) + \"%\" : \"\";
                }}
            }}"
        ),
        "backlight" if backlight_device(bar).is_none() => return None,
        "backlight" => format!(
            "Text {{ {text}; text: backlightMax.text() ? \"Light \" + Math.round(Number(backlight.text()) / Number(backlightMax.text()) * 100) + \"%\" : \"\" }}"
        ),
        custom if custom.starts_with("custom/") => {
            let id = custom_id(custom);
            format!("Text {{ {text}; text: {id}Out.text.trim() }}")
        }
        "temperature" => format!(
            "Text {{ {text}; text: thermal.text() ? Math.round(Number(thermal.text()) / 1000) + \"°C\" : \"\" }}"
        ),
        "clock" => {
            let format = bar
                .option("clock", "format")
                .unwrap_or_else(|| "{:%H:%M}".into());
            let (format, _) = qt_format(&format);
            format!(
                "Text {{ {text}; text: Qt.formatDateTime(clock.date, {}) }}",
                string(&format)
            )
        }
        "battery" => {
            return Some((
                format!(
                    "Text {{ {text}; text: Math.round(UPower.displayDevice.percentage * 100) + \"%\" }}"
                ),
                Some("UPower.displayDevice.isLaptopBattery"),
            ))
        }
        "pulseaudio" => format!(
            "Text {{
                {text}
                readonly property var audio: Pipewire.defaultAudioSink ? Pipewire.defaultAudioSink.audio : null
                text: !audio ? \"\" : audio.muted ? \"Muted\" : \"Vol \" + Math.round(audio.volume * 100) + \"%\"
                MouseArea {{
                    anchors.fill: parent
                    onClicked: if (parent.audio) parent.audio.muted = !parent.audio.muted
                    onWheel: (wheel) => {{
                        if (parent.audio)
                            parent.audio.volume = Math.max(0, Math.min(1, parent.audio.volume + (wheel.angleDelta.y > 0 ? 0.05 : -0.05)))
                    }}
                }}
            }}"
        ),
        // Hidden when no network service (such as NetworkManager) reports
        // devices: "Offline" would then be a guess, often wrong.
        "network" => {
            return Some((
                format!(
                    "Text {{
                {text}
                text: {{
                    let wifi = false, wired = false;
                    for (const d of Networking.devices.values) {{
                        if (!d.connected) continue;
                        if (d.type === DeviceType.Wifi) wifi = true; else wired = true;
                    }}
                    return wifi ? \"Wi-Fi\" : wired ? \"Wired\" : \"Offline\";
                }}
            }}"
                ),
                Some("Networking.devices.values.length > 0"),
            ))
        }
        "tray" => {
            let layout = if look.vertical { "Column" } else { "Row" };
            format!(
                "{layout} {{
                spacing: 6
                Repeater {{
                    model: SystemTray.items
                    delegate: IconImage {{
                        id: item
                        required property var modelData
                        source: modelData.icon
                        implicitSize: {icon}
                        MouseArea {{
                            anchors.fill: parent
                            acceptedButtons: Qt.LeftButton | Qt.RightButton
                            onClicked: (mouse) => mouse.button === Qt.LeftButton ? item.modelData.activate() : item.modelData.secondaryActivate()
                        }}
                    }}
                }}
            }}",
                icon = look.size + 4
            )
        }
        _ => return None,
    };
    // Hidden while there is nothing to show (no Hyprland workspaces yet, no
    // focused window, no audio device, an empty tray): in the Pills design
    // an empty module would still draw its chip.
    let shown = match name {
        "hyprland/workspaces" => Some("Hyprland.workspaces.values.length > 0"),
        "hyprland/window" => Some("Hyprland.activeToplevel !== null"),
        "pulseaudio" => Some("Pipewire.defaultAudioSink !== null"),
        "tray" => Some("SystemTray.items.values.length > 0"),
        "backlight" => Some("backlightMax.text() !== \"\""),
        "temperature" => Some("thermal.text() !== \"\""),
        _ => None,
    };
    Some((body, shown))
}

/// The `shell.qml` for `bar` drawn with tokens `t` in `design`.
pub(crate) fn shell_qml(bar: &Bar, t: &Tokens, design: &str, title: &str) -> String {
    let position = bar.str("position", "top");
    let vertical = bar.vertical();
    let thick = if vertical {
        bar.int("width", 40)
    } else {
        bar.int("height", 32)
    }
    .clamp(16, 200);
    let look = Look {
        bar: colour(&t.background, t.opacity),
        text: colour(&t.text, 1.),
        muted: colour(&t.muted, 1.),
        accent: colour(&t.accent, 1.),
        on_accent: colour(&t.accent_text, 1.),
        radius: t.radius,
        pad: t.padding,
        font: t.font.clone(),
        size: t.font_size.max(6),
        weight: t.font_weight,
        thick,
        vertical,
    };
    let chips = design == "pills";
    let island = design == "island";
    let modules: Vec<String> = ZONES.iter().flat_map(|(z, _)| bar.zone(z)).collect();
    let uses = |m: &str| modules.iter().any(|x| x == m);
    let mut imports = vec!["QtQuick", "Quickshell", "Quickshell.Hyprland"];
    if uses("battery") {
        imports.push("Quickshell.Services.UPower");
    }
    if uses("pulseaudio") {
        imports.push("Quickshell.Services.Pipewire");
    }
    if uses("network") {
        imports.push("Quickshell.Networking");
    }
    let backlight = if uses("backlight") {
        backlight_device(bar)
    } else {
        None
    };
    let reads = ["cpu", "memory", "temperature"].iter().any(|m| uses(m)) || backlight.is_some();
    let customs: Vec<&String> = modules
        .iter()
        .filter(|m| m.starts_with("custom/"))
        .collect();
    if reads || !customs.is_empty() {
        imports.push("Quickshell.Io");
    }
    if uses("idle_inhibitor") {
        imports.push("Quickshell.Wayland");
    }
    if uses("tray") {
        imports.push("Quickshell.Services.SystemTray");
        imports.push("Quickshell.Widgets");
    }
    let mut out = format!(
        "pragma ComponentBehavior: Bound\n// Bar written by hyprland-editor for the desktop design {title}, bar design \"{design}\".\n\
         // Edits made here are replaced the next time the bar is applied from the editor.\n"
    );
    for i in &imports {
        out.push_str(&format!("import {i}\n"));
    }
    out.push_str("\nShellRoot {\n");
    if uses("clock") {
        let format = bar
            .option("clock", "format")
            .unwrap_or_else(|| "{:%H:%M}".into());
        let precision = if qt_format(&format).1 {
            "Seconds"
        } else {
            "Minutes"
        };
        out.push_str(&format!(
            "    SystemClock {{ id: clock; precision: SystemClock.{precision} }}\n"
        ));
    }
    if uses("pulseaudio") {
        out.push_str("    PwObjectTracker { objects: [Pipewire.defaultAudioSink] }\n");
    }
    if uses("hyprland/submap") {
        // Hyprland sends `submap>>NAME`, with an empty name on reset.
        out.push_str(
            "    QtObject { id: submapState; property string name: \"\" }\n\
             Connections {\n\
             target: Hyprland\n\
             function onRawEvent(event) { if (event.name === \"submap\") submapState.name = event.data }\n\
             }\n",
        );
    }
    if uses("idle_inhibitor") {
        out.push_str("    QtObject { id: idleState; property bool on: false }\n");
    }
    if reads {
        // System readings from /proc and /sys every 5 s: file reads, no processes.
        let mut reload = Vec::new();
        if uses("cpu") {
            out.push_str(
                "    QtObject { id: cpuState; property real usage: 0; property real idle: 0; property real total: 0 }\n\
                 FileView {\n\
                 id: procStat\n\
                 path: \"/proc/stat\"\n\
                 onLoaded: {\n\
                 const f = text().split(\"\\n\")[0].trim().split(/\\s+/).slice(1).map(Number);\n\
                 const idle = f[3] + (f[4] || 0);\n\
                 const total = f.reduce((a, b) => a + b, 0);\n\
                 if (cpuState.total > 0 && total > cpuState.total)\n\
                 cpuState.usage = 1 - (idle - cpuState.idle) / (total - cpuState.total);\n\
                 cpuState.idle = idle;\n\
                 cpuState.total = total;\n\
                 }\n\
                 }\n",
            );
            reload.push("procStat.reload()");
        }
        if uses("memory") {
            out.push_str("    FileView { id: procMem; path: \"/proc/meminfo\" }\n");
            reload.push("procMem.reload()");
        }
        if uses("temperature") {
            let zone = bar
                .0
                .get("temperature")
                .and_then(|t| t.get("thermal-zone"))
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            out.push_str(&format!(
                "    FileView {{ id: thermal; path: \"/sys/class/thermal/thermal_zone{zone}/temp\" }}\n"
            ));
            reload.push("thermal.reload()");
        }
        if let Some(device) = &backlight {
            let dir = format!("/sys/class/backlight/{device}");
            out.push_str(&format!(
                "    FileView {{ id: backlight; path: {} }}\n    FileView {{ id: backlightMax; path: {} }}\n",
                string(&format!("{dir}/brightness")),
                string(&format!("{dir}/max_brightness"))
            ));
            reload.push("backlight.reload()");
        }
        out.push_str(&format!(
            "    Timer {{ interval: 5000; running: true; repeat: true; onTriggered: {{ {} }} }}\n",
            reload.join("; ")
        ));
    }
    // Custom modules run their own command: once, or every `interval` seconds
    // (at least 1 s). Each spawns a process per run, like Waybar does.
    for name in &customs {
        let id = custom_id(name);
        let command = bar.option(name, "exec").unwrap_or_default();
        let interval = bar
            .0
            .get(name.as_str())
            .and_then(|m| m.get("interval"))
            .and_then(serde_json::Value::as_u64);
        out.push_str(&format!(
            "    Process {{ id: {id}; command: [\"sh\", \"-c\", {}]; running: true; stdout: StdioCollector {{ id: {id}Out }} }}\n",
            string(&command)
        ));
        if let Some(secs) = interval {
            out.push_str(&format!(
                "    Timer {{ interval: {}; running: true; repeat: true; onTriggered: {id}.running = true }}\n",
                secs.max(1) * 1000
            ));
        }
    }
    let anchors = match (position.as_str(), island) {
        (_, true) => "anchors.top: true",
        ("bottom", _) => "anchors.bottom: true; anchors.left: true; anchors.right: true",
        ("left", _) => "anchors.left: true; anchors.top: true; anchors.bottom: true",
        ("right", _) => "anchors.right: true; anchors.top: true; anchors.bottom: true",
        _ => "anchors.top: true; anchors.left: true; anchors.right: true",
    };
    let margins: Vec<String> = [
        ("margin-top", "top"),
        ("margin-bottom", "bottom"),
        ("margin-left", "left"),
        ("margin-right", "right"),
    ]
    .iter()
    .map(|(k, side)| format!("margins.{side}: {}", bar.int(k, 0).max(0)))
    .collect();
    let size = if island {
        format!(
            "implicitHeight: {thick}; implicitWidth: centre.implicitWidth + {}",
            2 * look.pad
        )
    } else if vertical {
        format!("implicitWidth: {thick}")
    } else {
        format!("implicitHeight: {thick}")
    };
    out.push_str(&format!(
        "\n    Variants {{\n        model: Quickshell.screens\n        PanelWindow {{\n            {}required property var modelData\n            screen: modelData\n            {anchors}\n            {}\n            {size}\n            color: \"transparent\"\n",
        if uses("idle_inhibitor") { "id: panel\n            " } else { "" },
        margins.join("; ")
    ));
    if !chips {
        out.push_str(&format!(
            "            Rectangle {{ anchors.fill: parent; color: {}; radius: {} }}\n",
            look.bar,
            look.radius.min(thick as u32 / 2)
        ));
    }
    let slot_bg = if chips {
        look.bar.clone()
    } else {
        "\"transparent\"".into()
    };
    let layout = if vertical { "Column" } else { "Row" };
    let spacing = bar.int("spacing", 4).max(0);
    let zones: Vec<(&str, Vec<String>)> = if island {
        vec![("modules-center", modules.clone())]
    } else {
        ZONES.iter().map(|(z, _)| (*z, bar.zone(z))).collect()
    };
    let mut slot = 0;
    for (zone, list) in zones {
        let place = match (zone, vertical) {
            ("modules-left", false) => format!(
                "anchors.left: parent.left; anchors.leftMargin: {}; anchors.verticalCenter: parent.verticalCenter",
                look.pad
            ),
            ("modules-right", false) => format!(
                "anchors.right: parent.right; anchors.rightMargin: {}; anchors.verticalCenter: parent.verticalCenter",
                look.pad
            ),
            ("modules-left", true) => format!(
                "anchors.top: parent.top; anchors.topMargin: {}; anchors.horizontalCenter: parent.horizontalCenter",
                look.pad
            ),
            ("modules-right", true) => format!(
                "anchors.bottom: parent.bottom; anchors.bottomMargin: {}; anchors.horizontalCenter: parent.horizontalCenter",
                look.pad
            ),
            _ => "anchors.centerIn: parent".to_owned(),
        };
        let id = if zone == "modules-center" {
            "id: centre; "
        } else {
            ""
        };
        out.push_str(&format!(
            "            {layout} {{\n                {id}{place}\n                spacing: {spacing}\n"
        ));
        for name in &list {
            let Some((body, visible)) = module(name, &look, bar) else {
                continue;
            };
            slot += 1;
            let inner = format!("slot{slot}");
            let (w, h) = if vertical {
                (
                    format!("{thick}"),
                    format!("{inner}.implicitHeight + {}", look.pad),
                )
            } else {
                (
                    format!("{inner}.implicitWidth + {}", 2 * look.pad),
                    format!("{thick}"),
                )
            };
            let visible = visible.map_or(String::new(), |v| format!("visible: {v}; "));
            out.push_str(&format!(
                "                // {name}\n                Rectangle {{\n                    {visible}color: {slot_bg}; radius: {r}\n                    implicitWidth: {w}; implicitHeight: {h}\n                    Item {{\n                        id: {inner}\n                        anchors.centerIn: parent\n                        implicitWidth: childrenRect.width; implicitHeight: childrenRect.height\n                        width: implicitWidth; height: implicitHeight\n            {body}\n                    }}\n                }}\n",
                r = look.radius.min(thick as u32 / 2),
            ));
        }
        out.push_str("            }\n");
    }
    out.push_str("        }\n    }\n}\n");
    reindent(&out)
}

/// Indent each line by its brace depth (four spaces), ignoring braces in strings.
pub(crate) fn reindent(qml: &str) -> String {
    let mut out = String::with_capacity(qml.len());
    let mut depth = 0usize;
    for line in qml.lines() {
        let line = line.trim();
        let (mut opens, mut closes_first, mut closes) = (0usize, 0usize, 0usize);
        let mut in_string = false;
        let mut escaped = false;
        let mut leading = true;
        for c in line.chars() {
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
                '{' => opens += 1,
                '}' if leading && opens == 0 => closes_first += 1,
                '}' => closes += 1,
                _ => {}
            }
            if c != '}' {
                leading = false;
            }
        }
        depth = depth.saturating_sub(closes_first);
        if !line.is_empty() {
            out.push_str(&"    ".repeat(depth));
            out.push_str(line);
        }
        out.push('\n');
        depth = (depth + opens).saturating_sub(closes);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn balanced(qml: &str) -> bool {
        let mut depth = 0i32;
        let mut in_string = false;
        let mut escaped = false;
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
    fn every_design_and_position_generates_balanced_qml() {
        for design in ["full", "floating", "pills", "island", "vertical"] {
            for position in ["top", "bottom", "left", "right"] {
                let mut bar = Bar::default();
                bar.set("position", json!(position));
                let qml = shell_qml(&bar, &Tokens::default(), design, "\"Test\"");
                assert!(balanced(&qml), "{design} {position}:\n{qml}");
                assert!(qml.contains("PanelWindow"));
                assert!(qml.contains("Pipewire.defaultAudioSink"));
            }
        }
    }
    #[test]
    fn imports_follow_the_modules_used() {
        let mut bar = Bar::default();
        bar.set_zone("modules-left", vec!["clock".into()]);
        bar.set_zone("modules-center", vec![]);
        bar.set_zone("modules-right", vec![]);
        let qml = shell_qml(&bar, &Tokens::default(), "full", "x");
        assert!(!qml.contains("Pipewire") && !qml.contains("UPower") && !qml.contains("Timer"));
        assert!(qml.contains("precision: SystemClock.Minutes"));
        assert_eq!(unsupported(&bar), Vec::<String>::new());
        bar.set_zone(
            "modules-right",
            vec!["cpu".into(), "memory".into(), "temperature".into()],
        );
        let qml = shell_qml(&bar, &Tokens::default(), "full", "x");
        assert!(qml.contains("import Quickshell.Io") && qml.contains("interval: 5000"));
        assert!(qml.contains("procStat.reload(); procMem.reload(); thermal.reload()"));
        bar.set_option("clock", "format", "{:%H:%M:%S}");
        let qml = shell_qml(&bar, &Tokens::default(), "full", "x");
        assert!(qml.contains("SystemClock.Seconds"));
    }
    #[test]
    fn custom_modules_run_their_command() {
        let mut bar = Bar::default();
        bar.set_zone("modules-right", vec!["custom/my-weather".into()]);
        bar.set_option("custom/my-weather", "exec", "curl -s 'wttr.in?format=1'");
        bar.0["custom/my-weather"]["interval"] = serde_json::json!(600);
        let qml = shell_qml(&bar, &Tokens::default(), "full", "x");
        assert!(qml.contains("Process { id: custom_my_weather; command: [\"sh\", \"-c\", \"curl -s 'wttr.in?format=1'\"]"), "{qml}");
        assert!(qml.contains("interval: 600000"));
        assert!(qml.contains("text: custom_my_weatherOut.text.trim()"));
        assert!(unsupported(&bar).is_empty());
    }
    #[test]
    fn modules_with_nothing_to_show_are_hidden() {
        let mut bar = Bar::default();
        bar.set_zone(
            "modules-left",
            vec!["hyprland/workspaces".into(), "hyprland/window".into()],
        );
        bar.set_zone("modules-center", vec![]);
        bar.set_zone(
            "modules-right",
            vec!["pulseaudio".into(), "network".into(), "tray".into()],
        );
        let qml = shell_qml(&bar, &Tokens::default(), "pills", "x");
        assert!(balanced(&qml), "{qml}");
        for shown in [
            "visible: Hyprland.workspaces.values.length > 0",
            "visible: Hyprland.activeToplevel !== null",
            "visible: Pipewire.defaultAudioSink !== null",
            "visible: SystemTray.items.values.length > 0",
            "visible: Networking.devices.values.length > 0",
        ] {
            assert!(qml.contains(shown), "{shown}");
        }
    }
    #[test]
    fn submap_and_idle_inhibitor() {
        let mut bar = Bar::default();
        bar.set_zone("modules-left", vec!["hyprland/submap".into()]);
        bar.set_zone("modules-center", vec![]);
        bar.set_zone("modules-right", vec!["idle_inhibitor".into()]);
        assert!(unsupported(&bar).is_empty());
        let qml = shell_qml(&bar, &Tokens::default(), "full", "x");
        assert!(balanced(&qml), "{qml}");
        assert!(qml.contains("function onRawEvent(event) { if (event.name === \"submap\") submapState.name = event.data }"));
        assert!(qml.contains("visible: submapState.name !== \"\""));
        assert!(qml.contains("import Quickshell.Wayland"));
        assert!(qml.contains("id: panel"));
        assert!(qml.contains("IdleInhibitor { window: panel; enabled: idleState.on }"));
        bar.set_zone("modules-right", vec![]);
        let qml = shell_qml(&bar, &Tokens::default(), "full", "x");
        assert!(!qml.contains("Quickshell.Wayland") && !qml.contains("id: panel"));
    }
    #[test]
    fn backlight_uses_the_configured_device() {
        let mut bar = Bar::default();
        bar.set_zone("modules-right", vec!["backlight".into()]);
        bar.set_option("backlight", "device", "intel_backlight");
        let qml = shell_qml(&bar, &Tokens::default(), "full", "x");
        assert!(qml.contains("\"/sys/class/backlight/intel_backlight/max_brightness\""));
        assert!(qml.contains("backlight.reload()"));
    }
    #[test]
    fn clock_formats_become_qt_formats() {
        assert_eq!(qt_format("{:%H:%M}"), ("HH:mm".into(), false));
        assert_eq!(
            qt_format("{:%a %d %b, %H:%M:%S}"),
            ("ddd dd MMM, HH:mm:ss".into(), true)
        );
        assert_eq!(qt_format("{:it's %I %p}").0, "'it''s 'hh AP");
    }
    #[test]
    fn colours_carry_opacity() {
        assert_eq!(colour("#102030", 1.), "\"#102030\"");
        assert_eq!(colour("#102030", 0.5), "\"#80102030\"");
    }
}
/// Writes sample bars for checking with `qmllint` or a real Quickshell:
/// `HYE_QML_OUT=<dir> cargo test -p hyprland-editor --bin hyprland-editor dump_samples -- --ignored`.
/// Does nothing without `HYE_QML_OUT` (the GUI CI run includes ignored tests).
#[cfg(test)]
#[test]
#[ignore]
fn dump_samples_for_qmllint() {
    let Some(dir) = std::env::var_os("HYE_QML_OUT").map(std::path::PathBuf::from) else {
        return;
    };
    for design in ["full", "pills", "island", "vertical"] {
        let mut bar = Bar::default();
        bar.place("cpu", "modules-right", 0);
        bar.place("backlight", "modules-right", 0);
        bar.set_option("backlight", "device", "intel_backlight");
        bar.place("custom/hello", "modules-right", 0);
        bar.set_option("custom/hello", "exec", "echo hi");
        bar.0["custom/hello"]["interval"] = serde_json::json!(30);
        bar.place("memory", "modules-right", 0);
        bar.place("temperature", "modules-right", 0);
        bar.place("hyprland/submap", "modules-left", 0);
        bar.place("idle_inhibitor", "modules-right", 0);
        if design == "vertical" {
            bar.set("position", serde_json::json!("left"));
        }
        let d = dir.join(design);
        std::fs::create_dir_all(&d).unwrap();
        let qml = shell_qml(&bar, &Tokens::default(), design, "\"x\"");
        std::fs::write(d.join("shell.qml"), qml).unwrap();
    }
}
