//! Try a desktop tool with a temporary config, apply a config for real, and
//! restart the tool. A trial stops the user's own instance first and brings it
//! back when the trial ends (Stop, another trial, or closing the app).
use hyprland_editor_core::source::SourceIdentity;
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

/// A running trial: the temporary instance, and whether the user's own
/// instance was stopped for it.
struct Trial {
    child: Child,
    restore: bool,
}

thread_local! {
    static TRIALS: RefCell<HashMap<&'static str, Trial>> = RefCell::new(HashMap::new());
}

/// Where trial configs go: `$XDG_RUNTIME_DIR/hyprland-editor/<tool>/`.
pub(crate) fn trial_dir(tool: &str) -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("hyprland-editor").join(tool);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    Ok(dir)
}

/// Whether a `/proc/<pid>/comm` value names `binary`, also as a Nix wrapper
/// (`.waybar-wrapped`); the kernel truncates names to 15 bytes.
pub(crate) fn comm_matches(comm: &str, binary: &str) -> bool {
    let comm = comm.trim_end();
    let cut = |s: String| s.chars().take(15).collect::<String>();
    comm == cut(binary.to_owned()) || comm == cut(format!(".{binary}-wrapped"))
}

/// Process ids of this user's running instances of `binary`, except `skip`.
fn running(binary: &str, skip: Option<u32>) -> Vec<i32> {
    let uid = unsafe { libc::getuid() };
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let pid: i32 = e.file_name().to_str()?.parse().ok()?;
            if Some(pid as u32) == skip {
                return None;
            }
            use std::os::unix::fs::MetadataExt;
            if e.metadata().ok()?.uid() != uid {
                return None;
            }
            let comm = std::fs::read_to_string(e.path().join("comm")).ok()?;
            comm_matches(&comm, binary).then_some(pid)
        })
        .collect()
}

pub(crate) fn is_running(binary: &str) -> bool {
    !running(binary, None).is_empty()
}

fn terminate(pids: &[i32]) {
    for &pid in pids {
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
    // Give them a moment to release layer surfaces and D-Bus names.
    for _ in 0..20 {
        if pids
            .iter()
            .all(|p| !Path::new(&format!("/proc/{p}")).exists())
        {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Start `binary` with `args`, detached from this app's lifetime.
fn spawn_detached(binary: &str, args: &[String]) -> Result<Child, String> {
    Command::new(binary)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Cannot start {binary}: {e}"))
}

/// Run a trial of `binary` with `args` (pointing at a config in [`trial_dir`]),
/// replacing any earlier trial of it and stopping the user's own instance.
pub(crate) fn start_trial(binary: &'static str, args: &[String]) -> Result<(), String> {
    let earlier = TRIALS.with(|t| t.borrow_mut().remove(binary));
    let restore = match earlier {
        Some(mut trial) => {
            let _ = trial.child.kill();
            let _ = trial.child.wait();
            trial.restore
        }
        None => {
            let own = running(binary, None);
            terminate(&own);
            !own.is_empty()
        }
    };
    match spawn_detached(binary, args) {
        Ok(child) => {
            TRIALS.with(|t| t.borrow_mut().insert(binary, Trial { child, restore }));
            Ok(())
        }
        Err(e) => {
            if restore {
                let _ = spawn_detached(binary, &[]);
            }
            Err(e)
        }
    }
}

pub(crate) fn trial_running(binary: &str) -> bool {
    TRIALS.with(|t| {
        t.borrow_mut()
            .get_mut(binary)
            .is_some_and(|trial| matches!(trial.child.try_wait(), Ok(None)))
    })
}

/// Send `signal` to the running trial of `binary` (Waybar reloads on SIGUSR2).
pub(crate) fn signal_trial(binary: &str, signal: i32) {
    TRIALS.with(|t| {
        if let Some(trial) = t.borrow().get(binary) {
            unsafe { libc::kill(trial.child.id() as i32, signal) };
        }
    });
}

/// End the trial of `binary`, restarting the user's own instance if it ran before.
pub(crate) fn stop_trial(binary: &str) {
    if let Some(mut trial) = TRIALS.with(|t| t.borrow_mut().remove(binary)) {
        let _ = trial.child.kill();
        let _ = trial.child.wait();
        if trial.restore {
            let _ = spawn_detached(binary, &[]);
        }
    }
}

/// End every trial (the app is closing).
pub(crate) fn stop_all() {
    let names: Vec<&'static str> = TRIALS.with(|t| t.borrow().keys().copied().collect());
    for name in names {
        stop_trial(name);
    }
}

/// Restart `binary` so it reads its real config: stop any trial and running
/// instance, then start it detached.
pub(crate) fn restart(binary: &'static str) -> Result<(), String> {
    if let Some(mut trial) = TRIALS.with(|t| t.borrow_mut().remove(binary)) {
        let _ = trial.child.kill();
        let _ = trial.child.wait();
    }
    terminate(&running(binary, None));
    spawn_detached(binary, &[]).map(drop)
}

pub(crate) fn stamp() -> String {
    gtk::glib::DateTime::now_local()
        .and_then(|now| now.format("%Y-%m-%d-%H%M"))
        .map_or_else(|_| "backup".into(), |t| t.to_string())
}

/// What writing a config did: the backup of the previous file, if there was one.
pub(crate) struct Written {
    pub backup: Option<PathBuf>,
    pub identity: SourceIdentity,
}

/// Write `text` to a tool's config: over the file read as `origin` after a
/// timestamped backup (refused if it changed since), or as a new file.
pub(crate) fn write_config(
    path: &Path,
    origin: Option<&SourceIdentity>,
    text: &str,
) -> Result<Written, String> {
    let backup = match origin {
        Some(origin) => Some(super::super::replace::Target::new(origin).replace(text, &stamp())?),
        None => {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
            file.write_all(text.as_bytes())
                .and_then(|()| file.sync_all())
                .map_err(|e| e.to_string())?;
            None
        }
    };
    let identity = hyprland_editor_core::storage::read_source(path)?.identity;
    Ok(Written { backup, identity })
}

/// `$XDG_CONFIG_HOME/<relative>`, falling back to `~/.config/<relative>`.
pub(crate) fn config_path(relative: &str) -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join(relative))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn process_names_match_plain_and_nix_wrapped_binaries() {
        assert!(comm_matches("waybar\n", "waybar"));
        assert!(comm_matches(".waybar-wrapped\n", "waybar"));
        assert!(comm_matches(".hyprpaper-wrap\n", "hyprpaper"));
        assert!(!comm_matches("waybar2\n", "waybar"));
        assert!(!comm_matches("mako\n", "waybar"));
    }
    #[test]
    fn writing_creates_then_backs_up() {
        let dir = std::env::temp_dir().join(format!("hye-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("waybar").join("config.jsonc");
        let first = write_config(&path, None, "{}\n").unwrap();
        assert!(first.backup.is_none());
        assert!(
            write_config(&path, None, "{}\n").is_err(),
            "never overwrites blindly"
        );
        let second =
            write_config(&path, Some(&first.identity), "{ \"layer\": \"top\" }\n").unwrap();
        let backup = second.backup.unwrap();
        assert_eq!(std::fs::read_to_string(backup).unwrap(), "{}\n");
        assert!(std::fs::read_to_string(&path).unwrap().contains("layer"));
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn trials_restart_nothing_when_nothing_ran() {
        let _ = trial_dir("hye-test").unwrap();
        assert!(!trial_running("hye-no-such-tool"));
        stop_trial("hye-no-such-tool");
        assert!(start_trial("hye-no-such-tool", &[]).is_err());
    }
}
