//! The running compositor's key binds, read once through the fixed `j/binds`
//! query. These are observations: Lua binds report only their dispatcher's
//! name (`HL.Dispatcher(exec_cmd)`) or `function: 0x…`, never the command or
//! the function body, so a bind's action cannot be rebuilt from them.
use super::*;

/// One bind as the user would read it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LiveBind {
    /// Keys as Hyprland's `hl.bind` takes them, e.g. `SUPER + SHIFT + Q`.
    pub keys: String,
    /// Submap the bind belongs to; empty for the global map.
    pub submap: String,
    pub description: Option<String>,
    /// What the bind does, as far as the compositor says: a dispatcher name,
    /// "Lua function", or a native dispatcher with its argument.
    pub action: String,
    /// Flags that are set, in Lua option names (`locked`, `repeating`, …).
    pub flags: Vec<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BindSnapshot {
    pub identity: SessionIdentity,
    pub commit: String,
    pub sampled_unix_ms: u128,
    pub binds: Vec<LiveBind>,
}

#[derive(Deserialize)]
struct RawBind {
    #[serde(default)]
    locked: bool,
    #[serde(default)]
    mouse: bool,
    #[serde(default)]
    release: bool,
    #[serde(default, rename = "repeat")]
    repeating: bool,
    #[serde(default, rename = "longPress")]
    long_press: bool,
    #[serde(default)]
    non_consuming: bool,
    #[serde(default)]
    modmask: u32,
    #[serde(default)]
    submap: String,
    #[serde(default)]
    key: String,
    #[serde(default)]
    keycode: u32,
    #[serde(default)]
    catch_all: bool,
    #[serde(default)]
    has_description: bool,
    #[serde(default)]
    description: String,
    #[serde(default)]
    dispatcher: String,
    #[serde(default)]
    arg: String,
}

/// Hyprland's modifier bits, in the order configs usually write them.
const MODIFIERS: [(u32, &str); 8] = [
    (64, "SUPER"),
    (4, "CTRL"),
    (8, "ALT"),
    (1, "SHIFT"),
    (2, "CAPS"),
    (16, "MOD2"),
    (32, "MOD3"),
    (128, "MOD5"),
];

fn clean(text: &str) -> bool {
    text.len() <= 4096 && !text.chars().any(char::is_control)
}

fn action(dispatcher: &str, arg: &str) -> String {
    if let Some(name) = dispatcher
        .strip_prefix("HL.Dispatcher(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return name.to_owned();
    }
    if dispatcher.starts_with("function:") || dispatcher == "function" {
        return "Lua function".into();
    }
    if arg.is_empty() {
        dispatcher.to_owned()
    } else {
        format!("{dispatcher} {arg}")
    }
}

pub(crate) fn parse(bytes: &[u8]) -> Result<Vec<LiveBind>, String> {
    if bytes.len() > MAX_REPLY {
        return Err("Bind response exceeds 2 MiB".into());
    }
    let raw: Vec<RawBind> =
        serde_json::from_slice(bytes).map_err(|_| "Compositor returned malformed binds JSON")?;
    if raw.len() > 8192 {
        return Err("More than 8,192 binds were returned".into());
    }
    let mut binds = vec![];
    for bind in raw {
        let key = if bind.catch_all {
            "catchall".to_owned()
        } else if !bind.key.is_empty() {
            bind.key.clone()
        } else if bind.keycode > 0 {
            format!("code:{}", bind.keycode)
        } else {
            continue;
        };
        if ![
            &key,
            &bind.submap,
            &bind.description,
            &bind.dispatcher,
            &bind.arg,
        ]
        .iter()
        .all(|text| clean(text))
        {
            return Err("Invalid or oversized bind observation".into());
        }
        let mut tokens: Vec<&str> = MODIFIERS
            .iter()
            .filter(|(bit, _)| bind.modmask & bit != 0)
            .map(|(_, name)| *name)
            .collect();
        tokens.push(&key);
        let flags = [
            (bind.locked, "locked"),
            (bind.repeating, "repeating"),
            (bind.release, "release"),
            (bind.long_press, "long_press"),
            (bind.non_consuming, "non_consuming"),
            (bind.mouse, "mouse"),
        ]
        .into_iter()
        .filter_map(|(set, name)| set.then_some(name))
        .collect();
        binds.push(LiveBind {
            keys: tokens.join(" + "),
            submap: bind.submap,
            description: (bind.has_description || !bind.description.is_empty())
                .then_some(bind.description)
                .filter(|d| !d.is_empty()),
            action: action(&bind.dispatcher, &bind.arg),
            flags,
        });
    }
    Ok(binds)
}

pub fn bind_snapshot(runtime: &Path, signature: &str) -> Result<BindSnapshot, String> {
    let session = ReadSession::attach(runtime, signature)?;
    let version: VersionReply = serde_json::from_slice(&session.request(Query::Version)?)
        .map_err(|_| "Compositor returned malformed version JSON")?;
    let binds = parse(&session.request(Query::Binds)?)?;
    session.recheck()?;
    Ok(BindSnapshot {
        identity: session.identity,
        commit: version.commit,
        sampled_unix_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_millis(),
        binds,
    })
}

pub fn current_session_binds() -> Result<BindSnapshot, String> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or("No user runtime directory; start the editor inside your Hyprland session")?;
    let signature = std::env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .map_err(|_| "No selected Hyprland session in this environment")?;
    bind_snapshot(&runtime, &signature)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shaped like Hyprland 0.57.2's `bindsRequest` JSON, including its quoted
    /// `submap_universal` boolean.
    const REPLY: &str = r#"[
{"locked": false, "mouse": false, "release": false, "repeat": false, "longPress": false,
 "non_consuming": false, "auto_consuming": false, "has_description": true, "modmask": 64,
 "submap": "", "submap_universal": "false", "key": "Q", "keycode": 0, "catch_all": false,
 "description": "Terminal", "allow_input_capture": false,
 "dispatcher": "HL.Dispatcher(exec_cmd)", "arg": "12"},
{"locked": true, "mouse": false, "release": false, "repeat": true, "longPress": false,
 "non_consuming": false, "has_description": false, "modmask": 0, "submap": "",
 "key": "XF86AudioRaiseVolume", "keycode": 0, "catch_all": false, "description": "",
 "dispatcher": "function: 0x5581c0", "arg": "13"},
{"modmask": 65, "submap": "resize", "key": "", "keycode": 24, "dispatcher": "exec", "arg": "foot"},
{"modmask": 0, "submap": "resize", "key": "", "keycode": 0, "catch_all": true, "dispatcher": "submap", "arg": "reset"},
{"modmask": 64, "key": "", "keycode": 0, "dispatcher": "nothing"}
]"#;

    #[test]
    fn binds_read_as_keys_flags_and_what_the_compositor_says_they_do() {
        let binds = parse(REPLY.as_bytes()).unwrap();
        let summary: Vec<_> = binds
            .iter()
            .map(|b| (b.keys.as_str(), b.submap.as_str(), b.action.as_str()))
            .collect();
        assert_eq!(
            summary,
            [
                ("SUPER + Q", "", "exec_cmd"),
                ("XF86AudioRaiseVolume", "", "Lua function"),
                ("SUPER + SHIFT + code:24", "resize", "exec foot"),
                ("catchall", "resize", "submap reset"),
            ]
        );
        assert_eq!(binds[0].description.as_deref(), Some("Terminal"));
        assert_eq!(binds[1].description, None);
        assert_eq!(binds[1].flags, ["locked", "repeating"]);
        assert!(parse(b"{}").is_err());
        assert!(parse(br#"[{"key": "a\u0007", "dispatcher": "x"}]"#).is_err());
    }

    #[test]
    fn snapshot_uses_only_the_fixed_version_and_binds_queries() {
        let (root, listener) = crate::tests::fixture();
        let server = std::thread::spawn(move || {
            let mut seen = vec![];
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut bytes = [0; 64];
                let n = stream.read(&mut bytes).unwrap();
                let request = bytes[..n].to_vec();
                let reply = if request == b"j/version" {
                    format!("{{\"commit\":\"{BASE_COMMIT}\"}}")
                } else {
                    REPLY.to_string()
                };
                stream.write_all(reply.as_bytes()).unwrap();
                seen.push(request);
            }
            seen
        });
        let snapshot = bind_snapshot(&root, "test").unwrap();
        let seen = server.join().unwrap();
        assert_eq!(seen, [b"j/version".to_vec(), b"j/binds".to_vec()]);
        assert_eq!(snapshot.binds.len(), 4);
        std::fs::remove_dir_all(root).unwrap();
    }
}
