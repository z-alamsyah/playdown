//! How much memory the engine itself takes, in bytes: what Activity Monitor
//! shows on macOS, and what is resident on Linux. 0 when it cannot be read.

#[cfg(target_os = "macos")]
pub fn used() -> u64 {
    // SAFETY: the structure is plain numbers, of the version that is asked for.
    unsafe {
        let mut usage: libc::rusage_info_v4 = std::mem::zeroed();
        let to = (&mut usage as *mut libc::rusage_info_v4).cast();
        match libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V4, to) {
            0 => usage.ri_phys_footprint,
            _ => 0,
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn used() -> u64 {
    let pages = std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|text| text.split_whitespace().nth(1)?.parse::<u64>().ok());
    // SAFETY: only reads a constant of the system.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    pages.unwrap_or(0) * page.max(0) as u64
}

/// How much memory the computer has, in bytes. 0 when it cannot be read.
#[cfg_attr(not(feature = "demo"), allow(dead_code))]
#[cfg(target_os = "macos")]
pub fn installed() -> u64 {
    let (mut bytes, mut size) = (0u64, std::mem::size_of::<u64>());
    // SAFETY: the number is ours, and its size is passed along.
    let read = unsafe {
        let to = (&mut bytes as *mut u64).cast();
        libc::sysctlbyname(
            c"hw.memsize".as_ptr(),
            to,
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if read == 0 {
        bytes
    } else {
        0
    }
}

#[cfg_attr(not(feature = "demo"), allow(dead_code))]
#[cfg(not(target_os = "macos"))]
pub fn installed() -> u64 {
    // SAFETY: only reads constants of the system.
    let (pages, page) = unsafe {
        (
            libc::sysconf(libc::_SC_PHYS_PAGES),
            libc::sysconf(libc::_SC_PAGESIZE),
        )
    };
    pages.max(0) as u64 * page.max(0) as u64
}

/// For a test that looks at the memory of its process: the others, at the same
/// time in the same one, take some as well. The test, by its full name, is done
/// once more in a process of its own. True: this is that one.
#[cfg(test)]
pub(crate) fn alone(test: &str) -> bool {
    const ENV: &str = "PLAYDOWN_TEST_ALONE";
    if std::env::var_os(ENV).is_some() {
        return true;
    }
    let done = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test])
        .env(ENV, "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&done.stdout);
    assert!(done.status.success(), "{said}");
    assert!(said.contains("1 passed"), "no test {test}: {said}");
    false
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_grows_with_what_is_kept() {
        if !super::alone("memory::tests::it_grows_with_what_is_kept") {
            return;
        }
        let before = super::used();
        assert!((500_000..2_000_000_000).contains(&before), "{before}");
        let kept = vec![7u8; 64 << 20];
        let after = super::used();
        assert!(after > before + (50 << 20), "{before} {after}");
        assert_eq!(kept[kept.len() - 1], 7);
        assert!(super::installed() > after);
    }
}
