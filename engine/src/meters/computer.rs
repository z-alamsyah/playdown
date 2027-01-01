//! The processor and the memory of the whole computer. What the system does not
//! say is `null`, never 0. How busy it is takes two readings.

use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What the processors did since the computer was started, in ticks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ticks {
    busy: u64,
    total: u64,
}

impl Ticks {
    pub fn now() -> Option<Ticks> {
        os::ticks()
    }

    /// The part of the time since `before` that they were busy, from 0 to 1.
    /// `None`: no time has passed, or the counters began anew.
    pub fn busy_since(self, before: Ticks) -> Option<f64> {
        if self.total <= before.total || self.busy < before.busy {
            return None;
        }
        let part = (self.busy - before.busy) as f64 / (self.total - before.total) as f64;
        Some(part.min(1.0))
    }
}

pub fn cores() -> usize {
    std::thread::available_parallelism().map_or(0, usize::from)
}

/// All there is, and what is in use, in bytes.
pub fn memory() -> (Option<u64>, Option<u64>) {
    os::memory()
}

/// What of the memory is on the disk, in bytes.
pub fn swap() -> Option<u64> {
    os::swap()
}

/// Closer together they say nothing, and several clients ask at once.
const APART: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct Computer(Mutex<Option<(Instant, Option<Ticks>, Value)>>);

impl Computer {
    /// How it is now, against when somebody last asked.
    pub fn sample(&self) -> Value {
        let mut last = self.0.lock().unwrap();
        if let Some((at, _, said)) = last.as_ref() {
            if at.elapsed() < APART {
                return said.clone();
            }
        }
        let ticks = Ticks::now();
        // A Mac that is asked often, by whatever program, says the same as before
        // for up to a second or two.
        if let Some((_, _, said)) = last.as_ref().filter(|last| last.1 == ticks) {
            return said.clone();
        }
        let before = last.as_ref().and_then(|(_, ticks, _)| *ticks);
        let busy = ticks
            .zip(before)
            .and_then(|(now, then)| now.busy_since(then));
        let (total, used) = memory();
        let said = json!({
            "cpu_busy": busy,
            "cores": cores(),
            "mem_total": total,
            "mem_used": used,
            "pressure": os::pressure(),
        });
        *last = Some((Instant::now(), ticks, said.clone()));
        said
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::Ticks;
    use std::ffi::CStr;
    use std::mem::{size_of, zeroed};
    use std::ptr::null_mut;
    use std::sync::OnceLock;

    /// Every time it is asked for, the system counts one more that has it.
    #[allow(deprecated)] // for a crate, which is much for one call
    fn host() -> libc::mach_port_t {
        static HOST: OnceLock<libc::mach_port_t> = OnceLock::new();
        // SAFETY: a plain question.
        *HOST.get_or_init(|| unsafe { libc::mach_host_self() })
    }

    pub fn ticks() -> Option<Ticks> {
        // SAFETY: a structure of plain numbers, and its size is passed along.
        let (read, info) = unsafe {
            let mut info: libc::host_cpu_load_info = zeroed();
            let mut count = libc::HOST_CPU_LOAD_INFO_COUNT;
            let to = std::ptr::from_mut(&mut info).cast();
            let kind = libc::HOST_CPU_LOAD_INFO;
            (libc::host_statistics(host(), kind, to, &mut count), info)
        };
        if read != libc::KERN_SUCCESS {
            return None;
        }
        let all = info.cpu_ticks.map(u64::from);
        let total: u64 = all.iter().sum();
        Some(Ticks {
            busy: total - all[libc::CPU_STATE_IDLE as usize],
            total,
        })
    }

    /// Of numbers that the system has under a name.
    trait Plain: Copy {}
    impl Plain for i32 {}
    impl Plain for u64 {}
    impl Plain for libc::xsw_usage {}

    fn number<T: Plain>(name: &CStr) -> Option<T> {
        // SAFETY: a `Plain` one may be all zeros. The system writes at most `size`
        // bytes into it, and says how many.
        let (read, size, value) = unsafe {
            let (mut value, mut size) = (zeroed::<T>(), size_of::<T>());
            let to = std::ptr::from_mut(&mut value).cast();
            let read = libc::sysctlbyname(name.as_ptr(), to, &mut size, null_mut(), 0);
            (read, size, value)
        };
        (read == 0 && size == size_of::<T>()).then_some(value)
    }

    pub fn swap() -> Option<u64> {
        number::<libc::xsw_usage>(c"vm.swapusage").map(|swap| swap.xsu_used)
    }

    /// As Activity Monitor says it: what programs have, what the system needs for
    /// itself, and what was made smaller. Not what is only kept of files.
    pub fn memory() -> (Option<u64>, Option<u64>) {
        let total = number::<u64>(c"hw.memsize");
        // SAFETY: a structure of plain numbers, and its size is passed along.
        let (read, info, page) = unsafe {
            let mut info: libc::vm_statistics64 = zeroed();
            let mut count = libc::HOST_VM_INFO64_COUNT;
            let to = std::ptr::from_mut(&mut info).cast();
            let read = libc::host_statistics64(host(), libc::HOST_VM_INFO64, to, &mut count);
            (read, info, libc::sysconf(libc::_SC_PAGESIZE).max(0) as u64)
        };
        let of = u64::from;
        let own = of(info.internal_page_count).saturating_sub(of(info.purgeable_count));
        let pages = own + of(info.wire_count) + of(info.compressor_page_count);
        (total, (read == libc::KERN_SUCCESS).then_some(pages * page))
    }

    pub fn pressure() -> Option<&'static str> {
        match number::<i32>(c"kern.memorystatus_vm_pressure_level")? {
            1 => Some("normal"),
            2 => Some("warn"),
            4 => Some("critical"),
            _ => None,
        }
    }
}

#[cfg(target_os = "linux")]
mod os {
    use super::Ticks;
    use std::fs::read_to_string;

    pub fn ticks() -> Option<Ticks> {
        super::stat(&read_to_string("/proc/stat").ok()?)
    }

    pub fn memory() -> (Option<u64>, Option<u64>) {
        super::meminfo(&read_to_string("/proc/meminfo").unwrap_or_default())
    }

    pub fn swap() -> Option<u64> {
        super::swapped(&read_to_string("/proc/meminfo").ok()?)
    }

    pub fn pressure() -> Option<&'static str> {
        None
    }
}

/// "cpu  user nice system idle iowait irq softirq steal ..." of `/proc/stat`.
#[cfg(any(target_os = "linux", test))]
fn stat(text: &str) -> Option<Ticks> {
    let line = text.lines().find_map(|line| line.strip_prefix("cpu "))?;
    // What comes after `steal` is in the first two already.
    let all = line.split_whitespace().take(8).map(str::parse::<u64>);
    let all: Vec<u64> = all.collect::<Result<_, _>>().ok()?;
    let idle = all.get(3)? + all.get(4).unwrap_or(&0);
    let total: u64 = all.iter().sum();
    Some(Ticks {
        busy: total - idle,
        total,
    })
}

#[cfg(any(target_os = "linux", test))]
fn meminfo(text: &str) -> (Option<u64>, Option<u64>) {
    let total = bytes_of(text, "MemTotal:");
    let free = bytes_of(text, "MemAvailable:");
    let used = total.zip(free).map(|(all, free)| all.saturating_sub(free));
    (total, used)
}

/// 0 on a computer that has no place for it.
#[cfg(any(target_os = "linux", test))]
fn swapped(text: &str) -> Option<u64> {
    let free = bytes_of(text, "SwapFree:")?;
    Some(bytes_of(text, "SwapTotal:")?.saturating_sub(free))
}

#[cfg(any(target_os = "linux", test))]
fn bytes_of(text: &str, name: &str) -> Option<u64> {
    let line = text.lines().find_map(|line| line.strip_prefix(name))?;
    let kilobytes: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    Some(kilobytes * 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_busy_it_was_is_between_two_readings() {
        let ticks = |busy, total| Ticks { busy, total };
        assert_eq!(ticks(150, 600).busy_since(ticks(100, 400)), Some(0.25));
        for later in [ticks(90, 500), ticks(100, 400), ticks(100, 300)] {
            assert_eq!(later.busy_since(ticks(100, 400)), None);
        }
    }

    #[test]
    fn what_linux_says_is_read() {
        let text = "cpu  100 20 30 800 50 0 0 0 7 7\ncpu0 1 2 3 4\nintr 1\n";
        let (busy, total) = (150, 1000);
        assert_eq!(stat(text), Some(Ticks { busy, total }));
        assert_eq!(stat("cpu  1 2\n"), None);
        assert_eq!(stat("intr 1\n"), None);
        let text = "MemTotal:  16000 kB\nMemFree: 500 kB\nMemAvailable:    4000 kB\n";
        assert_eq!(meminfo(text), (Some(16000 * 1024), Some(12000 * 1024)));
        assert_eq!(meminfo("MemTotal: 10 kB\n"), (Some(10 * 1024), None));
        assert_eq!(meminfo(""), (None, None));
        let text = "SwapCached: 9 kB\nSwapTotal:  300 kB\nSwapFree:  100 kB\n";
        assert_eq!(swapped(text), Some(200 * 1024));
        assert_eq!(swapped("SwapTotal: 0 kB\nSwapFree: 0 kB\n"), Some(0));
        assert_eq!(swapped("MemTotal: 10 kB\n"), None);
    }

    #[test]
    fn this_computer_says_something_sensible() {
        let computer = Computer::default();
        assert_eq!(computer.sample()["cpu_busy"], json!(null));
        assert_eq!(computer.sample()["cpu_busy"], json!(null), "too soon");
        let again = || {
            std::thread::sleep(Duration::from_millis(300));
            Some(computer.sample()).filter(|now| !now["cpu_busy"].is_null())
        };
        let now = (0..30).find_map(|_| again()).unwrap();
        let busy = now["cpu_busy"].as_f64().unwrap();
        assert!((0.0..=1.0).contains(&busy));
        assert!(now["cores"].as_u64().unwrap() > 0);
        let (total, used) = (now["mem_total"].as_u64(), now["mem_used"].as_u64());
        assert!(used.unwrap() > 0 && used < total, "{now}");
        assert_eq!(now["pressure"].is_string(), cfg!(target_os = "macos"));
        assert!(swap().is_some());
    }
}
