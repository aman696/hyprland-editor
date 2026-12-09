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
    /// The command lines of the user's own instances it stopped, started again after.
    restore: Vec<Vec<String>>,
    /// The last CPU sample: user + system clock ticks, and when.
    cpu: Option<(u64, std::time::Instant)>,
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

/// Other names a program runs under (Quickshell's `qs` symlink).
fn aliases(binary: &str) -> &'static [&'static str] {
    match binary {
        "quickshell" => &["qs"],
        _ => &[],
    }
}

/// A process's command line, split at NULs.
fn cmdline(pid: i32) -> Option<Vec<String>> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let argv: Vec<String> = raw
        .split(|b| *b == 0)
        .filter(|a| !a.is_empty())
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect();
    (!argv.is_empty()).then_some(argv)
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
            let matches = comm_matches(&comm, binary)
                || aliases(binary).iter().any(|a| comm_matches(&comm, a));
            matches.then_some(pid)
        })
        .collect()
}

/// The resident memory of this user's running `binary` processes together, in kB.
pub(crate) fn running_rss_kb(binary: &str) -> Option<u64> {
    let pids = running(binary, None);
    if pids.is_empty() {
        return None;
    }
    // An exited process not yet reaped has no VmRSS: 0 means no reading.
    let kb: u64 = pids
        .iter()
        .filter_map(|p| rss_kb(&std::fs::read_to_string(format!("/proc/{p}/status")).ok()?))
        .sum();
    (kb > 0).then_some(kb)
}

pub(crate) fn is_running(binary: &str) -> bool {
    !running(binary, None).is_empty()
}

/// Stop every running instance of `binary` (this user's).
pub(crate) fn stop_running(binary: &str) {
    terminate(&running(binary, None));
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
        // Desktop programs pick their own display backend: a GDK_BACKEND
        // set for this app (x11, say) would stop GTK layer-shell programs
        // like swaync and wleave from starting.
        .env_remove("GDK_BACKEND")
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
            let argv = own.iter().filter_map(|p| cmdline(*p)).collect();
            terminate(&own);
            argv
        }
    };
    match spawn_detached(binary, args) {
        Ok(child) => {
            TRIALS.with(|t| {
                t.borrow_mut().insert(
                    binary,
                    Trial {
                        child,
                        restore,
                        cpu: None,
                    },
                )
            });
            Ok(())
        }
        Err(e) => {
            relaunch(&restore);
            Err(e)
        }
    }
}

/// Run a trial of `binary` under its own `key`, next to the user's own
/// instances (nothing of theirs is stopped). [`stop_trial`],
/// [`trial_running`] and [`trial_rss_kb`] take the key.
pub(crate) fn start_side_trial(
    key: &'static str,
    binary: &str,
    args: &[String],
) -> Result<(), String> {
    if let Some(mut trial) = TRIALS.with(|t| t.borrow_mut().remove(key)) {
        let _ = trial.child.kill();
        let _ = trial.child.wait();
    }
    let child = spawn_detached(binary, args)?;
    TRIALS.with(|t| {
        t.borrow_mut().insert(
            key,
            Trial {
                child,
                restore: vec![],
                cpu: None,
            },
        )
    });
    Ok(())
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
        relaunch(&trial.restore);
    }
}

/// Start the user's own instances again, each with its original command line.
fn relaunch(argvs: &[Vec<String>]) {
    for argv in argvs {
        if let Some((program, args)) = argv.split_first() {
            let _ = spawn_detached(program, args);
        }
    }
}

/// The trial's resident memory in kB (`VmRSS` in `/proc/<pid>/status`).
pub(crate) fn trial_rss_kb(binary: &str) -> Option<u64> {
    if !trial_running(binary) {
        return None;
    }
    let pid = TRIALS.with(|t| t.borrow().get(binary).map(|trial| trial.child.id()))?;
    rss_kb(&std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?)
}

/// The trial's CPU use since the previous call, in percent of one core
/// (`None` on the first call, which only takes a sample).
pub(crate) fn trial_cpu_percent(binary: &str) -> Option<f64> {
    if !trial_running(binary) {
        return None;
    }
    TRIALS.with(|t| {
        let mut trials = t.borrow_mut();
        let trial = trials.get_mut(binary)?;
        let stat = std::fs::read_to_string(format!("/proc/{}/stat", trial.child.id())).ok()?;
        let now = (cpu_ticks(&stat)?, std::time::Instant::now());
        let before = trial.cpu.replace(now)?;
        let seconds = now.1.duration_since(before.1).as_secs_f64();
        // SAFETY: sysconf only reads a system constant.
        let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
        (seconds > 0. && hz > 0.)
            .then(|| now.0.saturating_sub(before.0) as f64 / hz / seconds * 100.)
    })
}

/// User + system clock ticks (fields 14 and 15) from a `/proc/<pid>/stat`
/// line; the command name in brackets may itself hold spaces or brackets.
fn cpu_ticks(stat: &str) -> Option<u64> {
    let rest = &stat[stat.rfind(')')? + 1..];
    let mut fields = rest.split_whitespace().skip(11);
    let user: u64 = fields.next()?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    Some(user + system)
}

fn rss_kb(status: &str) -> Option<u64> {
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// Restart only the instances of `binary` whose command line contains
/// `needle` (one config among several), started again with `args`.
pub(crate) fn restart_matching(
    binary: &'static str,
    needle: &str,
    args: &[String],
) -> Result<(), String> {
    stop_trial(binary);
    stop_matching(binary, needle);
    spawn_detached(binary, args).map(drop)
}

/// Stop the instances of `binary` whose command line contains `needle`.
pub(crate) fn stop_matching(binary: &str, needle: &str) {
    let pids: Vec<i32> = running(binary, None)
        .into_iter()
        .filter(|p| cmdline(*p).is_some_and(|argv| argv.iter().any(|a| a.contains(needle))))
        .collect();
    terminate(&pids);
}

/// Run a one-off helper command (`notify-send`, `swaync-client -rs`), not waited for.
/// Start a program that keeps running (a daemon, a terminal the user
/// watches), detached and reaped when it exits; it is never stopped.
pub(crate) fn spawn_program(program: &str, args: &[&str]) -> Result<(), String> {
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let mut child = spawn_detached(program, &args)?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Run a one-off helper command (it should finish within seconds).
pub(crate) fn spawn_once(program: &str, args: &[&str]) -> Result<(), String> {
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let mut child = spawn_detached(program, &args)?;
    // Reap it in the background so it doesn't linger as a zombie; a helper
    // that waits on something that never comes (swaync-client with no
    // swaync running) is stopped after a few seconds.
    std::thread::spawn(move || {
        for _ in 0..50 {
            if !matches!(child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let _ = child.kill();
        let _ = child.wait();
    });
    Ok(())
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
    restart_with(binary, &[])
}

/// Like [`restart`], starting it with `args`.
pub(crate) fn restart_with(binary: &'static str, args: &[String]) -> Result<(), String> {
    if let Some(mut trial) = TRIALS.with(|t| t.borrow_mut().remove(binary)) {
        let _ = trial.child.kill();
        let _ = trial.child.wait();
    }
    terminate(&running(binary, None));
    spawn_detached(binary, args).map(drop)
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
    fn programs_that_keep_running_are_not_stopped() {
        spawn_program("sleep", &["601"]).unwrap();
        let running = || {
            running("sleep", None)
                .into_iter()
                .filter(|p| {
                    cmdline(*p).is_some_and(|a| a.get(1).map(String::as_str) == Some("601"))
                })
                .collect::<Vec<_>>()
        };
        std::thread::sleep(std::time::Duration::from_millis(5600));
        let left = running();
        assert_eq!(left.len(), 1, "still running after 5 s");
        terminate(&left);
    }
    #[test]
    fn one_off_helpers_that_hang_are_stopped() {
        spawn_once("sleep", &["600"]).unwrap();
        let running = || {
            running("sleep", None)
                .into_iter()
                .filter(|p| {
                    cmdline(*p).is_some_and(|a| a.get(1).map(String::as_str) == Some("600"))
                })
                .count()
        };
        // Give the child a moment to exec before looking for it.
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(running(), 1);
        std::thread::sleep(std::time::Duration::from_millis(5300));
        assert_eq!(running(), 0, "stopped after about 5 s");
    }
    #[test]
    fn cpu_ticks_add_user_and_system_time() {
        let stat = "4242 (qs (wrap) x) S 1 4242 4242 0 -1 4194560 900 0 0 0 150 25 0 0 20 0 9 0";
        assert_eq!(cpu_ticks(stat), Some(175));
        assert_eq!(cpu_ticks("garbage"), None);
        let own = std::fs::read_to_string("/proc/self/stat").unwrap();
        assert!(cpu_ticks(&own).is_some());
    }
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
    fn own_command_lines_are_read_whole() {
        let me = cmdline(std::process::id() as i32).unwrap();
        assert!(me[0].contains("hyprland"), "{me:?}");
        assert!(cmdline(-1).is_none());
        assert_eq!(aliases("quickshell"), ["qs"]);
        assert_eq!(rss_kb("Name:\tx\nVmRSS:\t  51200 kB\n"), Some(51200));
        assert_eq!(rss_kb("Name:\tx\n"), None);
    }
    #[test]
    fn trials_restart_nothing_when_nothing_ran() {
        let _ = trial_dir("hye-test").unwrap();
        assert!(!trial_running("hye-no-such-tool"));
        stop_trial("hye-no-such-tool");
        assert!(start_trial("hye-no-such-tool", &[]).is_err());
    }
}
