//! Everything that talks to phones, tablets and browsers: `playdown-remote`
//! 0.12.1, moved into the engine. The engine's own socket (`local.rs`) uses the
//! same connection code, so Playdown Desktop and a phone cannot be served
//! differently.
//!
//! Until Playdown 2.0 replaces the version before it, a fix here is made in the
//! `playdown-remote` repo first and brought over (README, "Fixes in `remote`").
//! For that the files keep their names, and their lines are not reformatted.
//!
//! No port is opened yet: that starts with the stage that brings the first real
//! sessions. Until then only the engine's socket is served, and the parts for the
//! network (pairing over HTTP, Tailscale Serve, Telegram, tunnel, files, the Web
//! tab) are built and tested but not started.

pub(crate) mod bridge;
pub(crate) mod control;
pub(crate) mod devices;
mod download;
pub(crate) mod https;
mod listing;
pub(crate) mod pairing;
mod parts;
mod proxy;
mod quiet;
mod redact;
mod shape;
mod telegram;
mod tunnel;
pub(crate) mod web;
mod webmarks;
pub(crate) mod webtab;

use std::net::IpAddr;

/// The addresses of this computer, loopback left out, with whether each belongs
/// to a point-to-point link (a VPN) rather than a network.
///
/// Read with `if-addrs`: `local-ip-address`, which `playdown-remote` 0.12.1
/// uses, never gives back the list it gets from macOS. Asked every few seconds,
/// that was some 400 MB a day.
fn own_addrs() -> Vec<(IpAddr, bool)> {
    let all = if_addrs::get_if_addrs().unwrap_or_default();
    all.into_iter().filter(|i| !i.is_loopback()).map(|i| (i.ip(), i.is_p2p)).collect()
}

/// This computer's IPv4 address on its network, if it is on one.
pub(crate) fn local_ip() -> Option<IpAddr> {
    on_a_network(&own_addrs())
}

fn on_a_network(addrs: &[(IpAddr, bool)]) -> Option<IpAddr> {
    addrs.iter().find(|(ip, p2p)| !p2p && matches!(ip, IpAddr::V4(v4) if !v4.is_link_local())).map(|(ip, _)| *ip)
}

/// This machine's Tailscale IPv4 addresses (100.x.y.z), if any.
pub(crate) fn tailscale_ips() -> Vec<IpAddr> {
    own_addrs().into_iter().map(|(ip, _)| ip).filter(|ip| ip.is_ipv4() && ip.to_string().starts_with("100.")).collect()
}

/// Where an app finds this computer, as (`ip:port`, "tailscale" | "lan").
/// Tailscale first: it works away from home too, and an app tries them in
/// this order. None at all with port 0: this engine has no port open.
pub(crate) fn app_addrs(port: u16) -> Vec<(String, &'static str)> {
    if port == 0 {
        return Vec::new();
    }
    let mut addrs: Vec<(String, &'static str)> =
        tailscale_ips().into_iter().map(|ip| (format!("{ip}:{port}"), "tailscale")).collect();
    if let Some(ip) = local_ip() {
        let addr = format!("{ip}:{port}");
        if ip.is_ipv4() && !addrs.iter().any(|(known, _)| *known == addr) {
            addrs.push((addr, "lan"));
        }
    }
    addrs.truncate(6);
    addrs
}

/// The name given with `--name`, kept as `computer_name` gives it out.
static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// This computer's name, as an app lists it: the one given with `--name`, or
/// else the host name without its domain ("zicos-mac" for "zicos-mac.local").
pub(crate) fn computer_name() -> String {
    if let Some(name) = NAME.get() {
        return name.clone();
    }
    host_name()
}

/// Engine only: the name of the demo, which does not show the computer's own.
#[cfg(feature = "demo")]
pub(crate) fn set_name(name: &str) {
    let _ = NAME.set(name.to_string());
}

/// What `--name` gives: cleaned as a device name is (one line, 40 characters
/// at most). `None` for a name with nothing left once cleaned: the host name
/// is used then.
fn given_name(raw: &str) -> Option<String> {
    let plain: String = raw.chars().filter(|c| !c.is_control()).collect();
    (!plain.trim().is_empty()).then(|| devices::clean_name(raw))
}

fn host_name() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: the buffer is ours and its length is passed along; the name is
    // cut off (and may then lack its final zero) when it does not fit.
    let ok = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0;
    let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
    let full = if ok { String::from_utf8_lossy(&buf[..end]).into_owned() } else { String::new() };
    let short = devices::clean_name(full.split('.').next().unwrap_or(""));
    if short == "Device" {
        "Computer".to_string()
    } else {
        short
    }
}

pub(crate) fn qr_art(url: &str) -> Option<String> {
    qrcode::QrCode::new(url.as_bytes()).ok().map(|code| {
        code.render::<qrcode::render::unicode::Dense1x2>()
            .quiet_zone(true)
            .build()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_network_address_is_no_vpn_and_no_made_up_one() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        let addrs = [
            (ip("fe80::1"), false),
            (ip("169.254.7.7"), false),
            (ip("100.101.102.103"), true),
            (ip("192.168.1.20"), false),
            (ip("10.0.0.5"), false),
        ];
        assert_eq!(on_a_network(&addrs), Some(ip("192.168.1.20")));
        assert_eq!(on_a_network(&addrs[..3]), None);
    }

    #[test]
    fn without_a_port_there_is_no_address_to_give() {
        assert!(app_addrs(0).is_empty());
    }

    #[test]
    fn a_given_name_is_cleaned_and_an_empty_one_is_no_name() {
        assert_eq!(given_name("Office Mac").as_deref(), Some("Office Mac"));
        assert_eq!(given_name("  Studio\n").as_deref(), Some("Studio"));
        assert_eq!(given_name(&"x".repeat(60)).map(|n| n.chars().count()), Some(40));
        assert_eq!(given_name("Device").as_deref(), Some("Device"));
        for nothing in ["", "   ", "\n\t"] {
            assert_eq!(given_name(nothing), None, "{nothing:?}");
        }
    }
}
