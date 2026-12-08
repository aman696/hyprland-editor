//! How long a worker process may run. The budget counts the worker's own CPU
//! time, not the wall clock, so a busy computer (a desktop starting up, a
//! slow virtual machine) does not stop a healthy worker. A wall-clock limit
//! several times longer still stops a worker that is stuck and not working.
use std::time::{Duration, Instant};

/// The wall-clock limit as a multiple of the budget. Tests keep the old
/// wall-clock behaviour so stuck-worker tests stay fast.
#[cfg(not(test))]
const BACKSTOP: u32 = 8;
#[cfg(test)]
const BACKSTOP: u32 = 1;

/// Whether the worker `pid`, started at `start`, has used up `budget`.
pub(crate) fn exceeded(start: Instant, pid: u32, budget: Duration) -> bool {
    exceeded_with(start.elapsed(), budget, BACKSTOP, || cpu_time(pid))
}

fn exceeded_with(
    wall: Duration,
    budget: Duration,
    backstop: u32,
    cpu: impl FnOnce() -> Option<Duration>,
) -> bool {
    if wall < budget {
        return false;
    }
    if wall >= budget * backstop {
        return true;
    }
    // Unreadable CPU time: fall back to the wall clock.
    cpu().is_none_or(|used| used >= budget)
}

/// User and system CPU time of `pid` and of its reaped children. `pid` is an
/// unreaped child of this process, so its id cannot belong to another one.
fn cpu_time(pid: u32) -> Option<Duration> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name in parentheses may contain spaces; fields follow the last ')'.
    let fields: Vec<&str> = stat.get(stat.rfind(')')? + 2..)?.split(' ').collect();
    // From field 3 (state): utime is field 14, stime 15, cutime 16, cstime 17.
    let ticks = (11..15)
        .map(|i| fields.get(i)?.parse::<u64>().ok())
        .sum::<Option<u64>>()?;
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    (hz > 0).then(|| Duration::from_millis(ticks * 1000 / hz as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: Duration = Duration::from_secs(1);
    #[test]
    fn a_busy_computer_does_not_stop_a_worker_that_is_waiting_its_turn() {
        // Past the budget on the clock, but the worker itself used little CPU.
        assert!(!exceeded_with(2 * S, S, 8, || Some(S / 4)));
        // It used its whole budget: stop it.
        assert!(exceeded_with(2 * S, S, 8, || Some(S)));
        // Stuck far past the budget: stop it whatever its CPU time.
        assert!(exceeded_with(8 * S, S, 8, || Some(Duration::ZERO)));
        // Within the budget: never.
        assert!(!exceeded_with(S / 2, S, 8, || Some(10 * S)));
        // CPU time unknown: the wall clock decides.
        assert!(exceeded_with(2 * S, S, 8, || None));
    }
    #[test]
    fn reads_this_process_cpu_time() {
        let start = Instant::now();
        let mut x = 0u64;
        while start.elapsed() < Duration::from_millis(60) {
            x = x.wrapping_add(std::hint::black_box(1));
        }
        assert!(x > 0);
        assert!(cpu_time(std::process::id()).unwrap() >= Duration::from_millis(20));
    }
}
