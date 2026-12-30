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

#[cfg(test)]
mod tests {
    #[test]
    fn it_grows_with_what_is_kept() {
        let before = super::used();
        assert!((500_000..2_000_000_000).contains(&before), "{before}");
        let kept = vec![7u8; 64 << 20];
        let after = super::used();
        assert!(after > before + (50 << 20), "{before} {after}");
        assert_eq!(kept[kept.len() - 1], 7);
    }
}
