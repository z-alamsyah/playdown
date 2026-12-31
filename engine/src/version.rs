//! Which engine this is.

use ring::digest::{Context, SHA256};
use std::fs::File;
use std::io::{self, Read};
use std::sync::OnceLock;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Tells two builds of the same version apart: from the bytes of the program. An
/// engine goes on after an update, and it has to be seen that it is the old one.
/// Asked for first when an engine starts: later there can be another program at
/// that path.
pub fn build() -> &'static str {
    static BUILD: OnceLock<String> = OnceLock::new();
    BUILD.get_or_init(|| of_this_program().unwrap_or_default())
}

fn of_this_program() -> io::Result<String> {
    let mut file = File::open(std::env::current_exe()?)?;
    let (mut sum, mut part) = (Context::new(&SHA256), vec![0; 64 * 1024]);
    loop {
        match file.read(&mut part)? {
            0 => break,
            n => sum.update(&part[..n]),
        }
    }
    let sum = sum.finish();
    Ok(sum.as_ref()[..6]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Is version `a` newer than `b`? Numbers compared as numbers: 0.10.0 is newer
/// than 0.9.9. What follows a "-" or "+" does not count, and a missing part is 0.
pub fn is_newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| {
        let core = v.trim().trim_start_matches('v');
        let core = core.split(['-', '+']).next().unwrap_or_default();
        let mut parts = core.split('.').map(|part| part.parse().unwrap_or(0));
        [(); 4].map(|()| parts.next().unwrap_or(0u64))
    };
    parts(a) > parts(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        for (a, b) in [
            ("0.3.0", "0.2.9"),
            ("0.10.0", "0.9.9"),
            ("1.0.0", "0.99.99"),
            ("v0.3.1", "0.3"),
        ] {
            assert!(is_newer(a, b) && !is_newer(b, a), "{a} {b}");
        }
        for (a, b) in [
            ("v0.3.0", "0.3.0"),
            ("0.3", "0.3.0"),
            ("0.3.0-rc.1", "0.3.0"),
        ] {
            assert!(!is_newer(a, b) && !is_newer(b, a), "{a} {b}");
        }
    }

    #[test]
    fn a_build_has_a_short_name() {
        assert_eq!(build().len(), 12);
        assert!(build().bytes().all(|b| b.is_ascii_hexdigit()));
    }
}
