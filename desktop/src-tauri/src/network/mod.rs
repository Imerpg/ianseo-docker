use serde::{Deserialize, Serialize};
use std::io::ErrorKind as IoErrorKind;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PortCheckResult {
    pub port: u16,
    pub available: bool,
    pub permission_denied: bool,
    pub suggested_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LanAddress {
    pub interface_name: String,
    pub ip: String,
    pub url: String,
}

pub fn format_ianseo_url(host: &str, port: u16) -> String {
    if port == 80 {
        format!("http://{host}/ianseo/")
    } else {
        format!("http://{host}:{port}/ianseo/")
    }
}

fn try_bind(ip: IpAddr, port: u16) -> Result<(), IoErrorKind> {
    let addr = SocketAddr::new(ip, port);
    TcpListener::bind(addr).map(|_| ()).map_err(|e| e.kind())
}

pub fn is_port_free(bind_address: &str, port: u16) -> Result<(), IoErrorKind> {
    if port == 0 {
        return Err(IoErrorKind::InvalidInput);
    }
    let ip: IpAddr = bind_address
        .parse()
        .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    try_bind(ip, port)?;
    // When binding 0.0.0.0, also ensure 127.0.0.1 isn't already taken by a loopback-only service.
    if ip.is_unspecified() {
        try_bind(IpAddr::V4(Ipv4Addr::LOCALHOST), port)?;
    }
    Ok(())
}

pub fn find_first_free_port(bind_address: &str, start_from: u16) -> u16 {
    let candidates = [start_from, 8080, 8081, 8082, 8088, 8090, 8888, 8000];
    for &p in &candidates {
        if p >= 1024 && is_port_free(bind_address, p).is_ok() {
            return p;
        }
    }
    for p in 8080..=8180 {
        if is_port_free(bind_address, p).is_ok() {
            return p;
        }
    }
    8080
}

pub fn check_port(bind_address: &str, port: u16) -> PortCheckResult {
    match is_port_free(bind_address, port) {
        Ok(()) => PortCheckResult {
            port,
            available: true,
            permission_denied: false,
            suggested_port: port,
        },
        Err(IoErrorKind::PermissionDenied) => PortCheckResult {
            port,
            available: false,
            permission_denied: true,
            suggested_port: find_first_free_port(bind_address, 8080),
        },
        Err(_) => PortCheckResult {
            port,
            available: false,
            permission_denied: false,
            suggested_port: find_first_free_port(bind_address, 8080),
        },
    }
}

/// Suggest the best initial port for the first-launch wizard:
/// port 80 if available without privilege issues, otherwise the first free port >= 8080.
pub fn recommend_initial_port(bind_address: &str) -> u16 {
    if is_port_free(bind_address, 80).is_ok() {
        80
    } else {
        find_first_free_port(bind_address, 8080)
    }
}

fn is_virtual_interface_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let prefixes = [
        "lo",
        "docker",
        "br-",
        "veth",
        "virbr",
        "cni",
        "flannel",
        "kube",
        "podman",
        "utun",
        "awdl",
        "llw",
        "vmnet",
        "vboxnet",
        "wsl",
        "vethernet (wsl",
        "vethernet (default switch",
    ];
    prefixes.iter().any(|p| lower.starts_with(p))
}

fn is_private_lan_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    // 192.168.0.0/16, 10.0.0.0/8, 172.16.0.0/12
    (octets[0] == 192 && octets[1] == 168)
        || octets[0] == 10
        || (octets[0] == 172 && (16..=31).contains(&octets[1]))
}

/// Detect active local network IPv4 addresses suitable for sharing Ianseo with
/// tablets and referee devices on the competition Wi-Fi/LAN.
pub fn detect_lan_addresses(port: u16) -> Vec<LanAddress> {
    let Ok(ifaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };

    let mut results: Vec<(u8, LanAddress)> = Vec::new();
    for iface in ifaces {
        if iface.is_loopback() || is_virtual_interface_name(&iface.name) {
            continue;
        }
        if let IpAddr::V4(v4) = iface.ip() {
            if v4.is_loopback() || v4.is_link_local() || v4.is_unspecified() {
                continue;
            }
            let ip_str = v4.to_string();
            if results.iter().any(|(_, existing)| existing.ip == ip_str) {
                continue;
            }
            // Prefer 192.168.* and 10.* over 172.* (often virtual bridges)
            let priority = match v4.octets()[0] {
                192 => 0,
                10 => 1,
                _ if is_private_lan_ipv4(v4) => 2,
                _ => 3,
            };
            results.push((
                priority,
                LanAddress {
                    interface_name: iface.name,
                    ip: ip_str.clone(),
                    url: format_ianseo_url(&ip_str, port),
                },
            ));
        }
    }

    results.sort_by_key(|(prio, item)| (*prio, item.ip.clone()));
    results.into_iter().map(|(_, item)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_urls_cleanly() {
        assert_eq!(format_ianseo_url("localhost", 80), "http://localhost/ianseo/");
        assert_eq!(
            format_ianseo_url("192.168.1.25", 8080),
            "http://192.168.1.25:8080/ianseo/"
        );
    }

    #[test]
    fn detects_busy_port_and_suggests_free_alternative() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let busy_port = listener.local_addr().unwrap().port();

        let res = check_port("127.0.0.1", busy_port);
        assert!(!res.available);
        assert!(!res.permission_denied);
        assert_ne!(res.suggested_port, busy_port);
        assert!(res.suggested_port >= 1024);
    }

    #[test]
    fn filters_virtual_interfaces() {
        assert!(is_virtual_interface_name("docker0"));
        assert!(is_virtual_interface_name("br-1a2b3c4d"));
        assert!(is_virtual_interface_name("veth98a76b"));
        assert!(!is_virtual_interface_name("wlan0"));
        assert!(!is_virtual_interface_name("en0"));
        assert!(!is_virtual_interface_name("eth0"));
    }
}
