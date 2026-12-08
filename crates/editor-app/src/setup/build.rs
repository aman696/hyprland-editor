//! The Hyprland config the setup writes: Hyprland's own default config with
//! the chosen apps in its app variables, a few extra shortcuts, the theme's
//! borders, gaps and rounding, and the start lines for the desktop parts.
use super::apps::Choices;
use crate::desktop::{canvas::lua_string, theme::Tokens};

/// Borders, gaps and rounding, as the theme gives them to Hyprland (the same
/// mapping as Appearance's "Use theme").
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Look {
    pub active: String,
    pub inactive: String,
    pub gaps_in: u32,
    pub gaps_out: u32,
    pub border: u32,
    pub rounding: u32,
    /// The desktop colour behind windows (shown where no wallpaper is set,
    /// instead of Hyprland's own default wallpaper and logo).
    pub background: String,
}

impl Look {
    pub(crate) fn from_tokens(t: &Tokens) -> Look {
        let rgba = |c: &str| {
            crate::desktop::theme::hex(c).map_or_else(
                || "rgba(888888ff)".into(),
                |(h, _)| format!("rgba({}ff)", &h[1..]),
            )
        };
        Look {
            active: rgba(&t.accent),
            inactive: rgba(&t.border),
            gaps_in: t.gap / 2,
            gaps_out: t.gap,
            border: t.border_width,
            rounding: t.radius,
            background: crate::desktop::theme::hex(&t.background).map_or_else(
                || "rgb(111111)".into(),
                |(h, _)| format!("rgb({})", &h[1..]),
            ),
        }
    }
}

/// Replace the value of the line that starts with `key` (first match).
fn set_line(text: &str, key: &str, line: &str) -> String {
    let mut done = false;
    text.lines()
        .map(|l| {
            if !done && l.trim_start().starts_with(key) {
                done = true;
                line.to_string()
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// The whole config: `base` (Hyprland's default, Lua when `lua`) with the
/// choices, the look and one start line per `start` command.
pub(crate) fn config_text(
    base: &str,
    lua: bool,
    c: &Choices,
    look: &Look,
    start: &[String],
) -> String {
    let mut text = base.to_string();
    let mut add = String::from(if lua {
        "\n-- Made by Set Up Your Desktop (Hyprland Editor).\n"
    } else {
        "\n# Made by Set Up Your Desktop (Hyprland Editor).\n"
    });
    if lua {
        for (key, value) in [
            ("local terminal ", &c.terminal),
            ("local fileManager ", &c.files),
            ("local menu ", &c.launcher),
        ] {
            let name = key.trim_start_matches("local ").trim();
            text = set_line(&text, key, &format!("local {name} = {}", lua_string(value)));
        }
        for (key, command) in [
            ("B", c.browser.as_str()),
            ("L", "hyprlock"),
            ("Escape", "wleave"),
            ("N", "swaync-client -t -sw"),
        ] {
            add.push_str(&format!(
                "hl.bind(mainMod .. \" + {key}\", hl.dsp.exec_cmd({}))\n",
                lua_string(command)
            ));
        }
        add.push_str(&format!(
            "hl.config({{\n    general = {{\n        gaps_in = {},\n        gaps_out = {},\n        border_size = {},\n        col = {{\n            active_border = {},\n            inactive_border = {},\n        }},\n    }},\n    decoration = {{\n        rounding = {},\n    }},\n    misc = {{\n        background_color = {},\n        force_default_wallpaper = 0,\n        disable_hyprland_logo = true,\n        disable_splash_rendering = true,\n    }},\n}})\n",
            look.gaps_in,
            look.gaps_out,
            look.border,
            lua_string(&look.active),
            lua_string(&look.inactive),
            look.rounding,
            lua_string(&look.background)
        ));
        for command in start {
            add.push_str(&format!(
                "hl.on(\"hyprland.start\", function() hl.exec_cmd({}) end)\n",
                lua_string(command)
            ));
        }
    } else {
        // `$name = value` keeps the rest of the line verbatim, so no quoting.
        for (key, value) in [
            ("$terminal ", &c.terminal),
            ("$fileManager ", &c.files),
            ("$menu ", &c.launcher),
        ] {
            text = set_line(&text, key, &format!("{}= {value}", key));
        }
        for (key, command) in [
            ("B", c.browser.as_str()),
            ("L", "hyprlock"),
            ("Escape", "wleave"),
            ("N", "swaync-client -t -sw"),
        ] {
            add.push_str(&format!("bind = $mainMod, {key}, exec, {command}\n"));
        }
        add.push_str(&format!(
            "general {{\n    gaps_in = {}\n    gaps_out = {}\n    border_size = {}\n    col.active_border = {}\n    col.inactive_border = {}\n}}\ndecoration {{\n    rounding = {}\n}}\nmisc {{\n    background_color = {}\n    force_default_wallpaper = 0\n    disable_hyprland_logo = true\n    disable_splash_rendering = true\n}}\n",
            look.gaps_in, look.gaps_out, look.border, look.active, look.inactive, look.rounding, look.background
        ));
        for command in start {
            add.push_str(&format!("exec-once = {command}\n"));
        }
    }
    text.push_str(&add);
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyprland_editor_core::{catalogue, legacy, lua, BASELINE};
    const LUA: &str = include_str!("../../../editor-core/tests/fixtures/stock/hyprland-0.55.4.lua");
    const CONF: &str =
        include_str!("../../../editor-core/tests/fixtures/stock/hyprland-0.52.2.conf");
    fn choices() -> Choices {
        Choices {
            terminal: "foot".into(),
            browser: "firefox".into(),
            files: "thunar".into(),
            launcher: "rofi -show drun".into(),
        }
    }
    fn look() -> Look {
        Look::from_tokens(&Tokens::default())
    }
    #[test]
    fn lua_config_uses_the_choices() {
        let text = config_text(LUA, true, &choices(), &look(), &["swaync".into()]);
        assert!(text.contains("local terminal = \"foot\"\n"));
        assert!(text.contains("local fileManager = \"thunar\"\n"));
        assert!(text.contains("hl.bind(mainMod .. \" + B\", hl.dsp.exec_cmd(\"firefox\"))"));
        assert!(text.contains("hl.on(\"hyprland.start\", function() hl.exec_cmd(\"swaync\") end)"));
        let base = lua::parse(LUA, BASELINE, &catalogue()).unwrap();
        let made = lua::parse(&text, BASELINE, &catalogue()).unwrap();
        assert_eq!(
            made.diagnostics.len(),
            base.diagnostics.len(),
            "{:?}",
            made.diagnostics
        );
        assert_eq!(made.bindings.binds.len(), base.bindings.binds.len() + 4);
        assert!(made.session.entries.len() > base.session.entries.len());
    }
    #[test]
    fn conf_config_uses_the_choices() {
        let text = config_text(CONF, false, &choices(), &look(), &["swaync".into()]);
        assert!(text.contains("\n$terminal = foot\n"));
        assert!(text.contains("\nbind = $mainMod, B, exec, firefox\n"));
        assert!(text.ends_with("exec-once = swaync\n"));
        let base = legacy::Document::new(CONF.into(), &catalogue()).unwrap();
        let made = legacy::Document::new(text, &catalogue()).unwrap();
        assert_eq!(made.bindings.unresolved, base.bindings.unresolved);
        assert_eq!(
            made.bindings.draft.entries.len(),
            base.bindings.draft.entries.len() + 4
        );
        assert_eq!(
            made.session.draft.entries.len(),
            base.session.draft.entries.len() + 1
        );
    }
    /// Write the setup's config in both languages to `$HYE_SETUP_OUT` (for
    /// `Hyprland --verify-config`; run with `--ignored`).
    #[test]
    #[ignore = "writes sample configs for checking with a real Hyprland"]
    fn dump_setup_configs() {
        // CI runs every ignored test: without a folder there is nothing to do.
        let Some(dir) = std::env::var_os("HYE_SETUP_OUT").map(std::path::PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&dir).unwrap();
        let start = ["waybar".to_string(), "swaync".into()];
        for (lua, name) in [(true, "hyprland.lua"), (false, "hyprland.conf")] {
            let text = config_text(
                &crate::scratch::stock(lua),
                lua,
                &choices(),
                &look(),
                &start,
            );
            std::fs::write(dir.join(name), text).unwrap();
        }
    }
    #[test]
    fn quotes_survive() {
        let mut c = choices();
        c.terminal = "sh -c \"echo \\\"hi\\\"\"".into();
        let text = config_text(LUA, true, &c, &look(), &[]);
        let made = lua::parse(&text, BASELINE, &catalogue()).unwrap();
        let base = lua::parse(LUA, BASELINE, &catalogue()).unwrap();
        assert_eq!(
            made.diagnostics.len(),
            base.diagnostics.len(),
            "{:?}",
            made.diagnostics
        );
    }
}
