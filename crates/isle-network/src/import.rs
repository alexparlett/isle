//! A WireGuard `.conf` or an OpenVPN `.ovpn` file made a NetworkManager connection, added
//! off and not joining by itself (`p20k-vpn.md` Finding 9).

use std::{collections::HashMap, net::IpAddr, path::Path};

use zbus::zvariant::Value;

use crate::{NM, SETTINGS_PATH};

/// The OpenVPN plugin's service file: `.ovpn` files are offered only with it installed.
const OPENVPN_PLUGIN: &str = "/usr/lib/NetworkManager/VPN/nm-openvpn-service.name";

/// Why a file was not imported, in words a sheet shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub file: String,
    pub why: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "“{}” can't be imported: {}", self.file, self.why)
    }
}

pub fn openvpn_available() -> bool {
    Path::new(OPENVPN_PLUGIN).exists()
}

/// Imports `file`; the new connection's name.
pub async fn import(file: &Path) -> Result<String, Refused> {
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let refuse = |why: &str| Refused {
        file: name.clone(),
        why: why.to_owned(),
    };
    let ext = file
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "conf" => {
            let text = std::fs::read_to_string(file).map_err(|e| refuse(&e.to_string()))?;
            let stem = file
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let wg = parse_wireguard(&text).map_err(|why| refuse(&why))?;
            if !interface_name(&stem) {
                return Err(refuse(
                    "A WireGuard file's name becomes its network's name, which can be at most 15 \
                     letters with no spaces. Rename the file and import it again.",
                ));
            }
            add_wireguard(&stem, &wg)
                .await
                .map_err(|why| refuse(&why))?;
            Ok(stem)
        }
        "ovpn" if openvpn_available() => import_openvpn(file).await.map_err(|why| refuse(&why)),
        "ovpn" => Err(refuse(
            "OpenVPN files need NetworkManager's OpenVPN plugin, which isn't installed.",
        )),
        _ => Err(refuse(
            "Only WireGuard (.conf) and OpenVPN (.ovpn) files can be imported.",
        )),
    }
}

/// A name the kernel takes for an interface, as NetworkManager checks it.
pub fn interface_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() < 16
        && name != "."
        && name != ".."
        && !name
            .chars()
            .any(|c| c == '/' || c == ':' || c.is_whitespace())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WireGuard {
    pub private_key: String,
    pub addresses: Vec<(IpAddr, u32)>,
    pub dns: Vec<IpAddr>,
    pub search: Vec<String>,
    pub listen_port: Option<u32>,
    pub mtu: Option<u32>,
    pub fwmark: Option<u32>,
    pub peers: Vec<Peer>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Peer {
    pub public_key: String,
    pub preshared_key: Option<String>,
    pub allowed_ips: Vec<String>,
    pub endpoint: Option<String>,
    pub keepalive: Option<u32>,
}

/// A WireGuard key: 32 bytes in base64.
fn is_key(text: &str) -> bool {
    let t = text.trim();
    t.len() == 44
        && t.ends_with('=')
        && !t[..43].ends_with('=')
        && t[..43]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/')
}

fn list(value: &str) -> impl Iterator<Item = &str> {
    value.split(',').map(str::trim).filter(|s| !s.is_empty())
}

fn cidr(text: &str) -> Option<(IpAddr, u32)> {
    let (ip, prefix) = match text.split_once('/') {
        Some((ip, p)) => (ip.parse::<IpAddr>().ok()?, Some(p.parse::<u32>().ok()?)),
        None => (text.parse::<IpAddr>().ok()?, None),
    };
    let most = if ip.is_ipv4() { 32 } else { 128 };
    let prefix = prefix.unwrap_or(most);
    (prefix <= most).then_some((ip, prefix))
}

/// `wg-quick`'s file; a refusal in words names the line at fault.
pub fn parse_wireguard(text: &str) -> Result<WireGuard, String> {
    let mut wg = WireGuard::default();
    let mut section = "";
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let at = n + 1;
        if line.starts_with('[') && line.ends_with(']') {
            section = match line[1..line.len() - 1].trim().to_lowercase().as_str() {
                "interface" => "interface",
                "peer" => {
                    wg.peers.push(Peer::default());
                    "peer"
                }
                _ => {
                    return Err(format!(
                        "Line {at} starts a section WireGuard doesn't have."
                    ));
                }
            };
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("Line {at} isn't a setting."));
        };
        let (key, value) = (key.trim().to_lowercase(), value.trim());
        let bad = |what: &str| format!("Line {at}'s {what} isn't valid.");
        match (section, key.as_str()) {
            ("interface", "privatekey") => {
                if !is_key(value) {
                    return Err("Its private key isn't a WireGuard key.".into());
                }
                wg.private_key = value.to_owned();
            }
            ("interface", "address") => {
                for a in list(value) {
                    wg.addresses.push(cidr(a).ok_or_else(|| bad("address"))?);
                }
            }
            ("interface", "dns") => {
                for d in list(value) {
                    match d.parse::<IpAddr>() {
                        Ok(ip) => wg.dns.push(ip),
                        Err(_) => wg.search.push(d.to_owned()),
                    }
                }
            }
            ("interface", "listenport") => {
                wg.listen_port = Some(value.parse().map_err(|_| bad("port"))?)
            }
            ("interface", "mtu") => wg.mtu = Some(value.parse().map_err(|_| bad("MTU"))?),
            ("interface", "fwmark") => {
                let mark = match value.strip_prefix("0x") {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None if value == "off" => Some(0),
                    None => value.parse().ok(),
                };
                wg.fwmark = Some(mark.ok_or_else(|| bad("mark"))?);
            }
            // wg-quick's own: scripts and routing tables NetworkManager does not run.
            ("interface", "table" | "preup" | "postup" | "predown" | "postdown" | "saveconfig") => {
            }
            ("peer", k) => {
                let peer = wg.peers.last_mut().unwrap();
                match k {
                    "publickey" if is_key(value) => peer.public_key = value.to_owned(),
                    "publickey" => return Err("A peer's public key isn't a WireGuard key.".into()),
                    "presharedkey" if is_key(value) => peer.preshared_key = Some(value.to_owned()),
                    "presharedkey" => {
                        return Err("A peer's preshared key isn't a WireGuard key.".into());
                    }
                    "allowedips" => {
                        for a in list(value) {
                            let (ip, prefix) = cidr(a).ok_or_else(|| bad("allowed IPs"))?;
                            peer.allowed_ips.push(format!("{ip}/{prefix}"));
                        }
                    }
                    "endpoint" => peer.endpoint = Some(value.to_owned()),
                    "persistentkeepalive" => {
                        peer.keepalive = Some(match value {
                            "off" => 0,
                            v => v.parse().map_err(|_| bad("keepalive"))?,
                        })
                    }
                    _ => return Err(format!("Line {at} isn't a WireGuard setting.")),
                }
            }
            ("", _) => return Err(format!("Line {at} is outside any section.")),
            _ => return Err(format!("Line {at} isn't a WireGuard setting.")),
        }
    }
    if wg.private_key.is_empty() {
        return Err("It has no private key.".into());
    }
    if wg.peers.iter().any(|p| p.public_key.is_empty()) {
        return Err("A peer has no public key.".into());
    }
    Ok(wg)
}

fn uuid() -> String {
    std::fs::read_to_string("/proc/sys/kernel/random/uuid")
        .map(|u| u.trim().to_owned())
        .unwrap_or_default()
}

type Section<'a> = HashMap<&'static str, Value<'a>>;

/// The connection's settings as `AddConnection2` takes them.
pub fn wireguard_settings(name: &str, wg: &WireGuard) -> HashMap<&'static str, Section<'static>> {
    let mut connection: Section = HashMap::from([
        ("id", Value::from(name.to_owned())),
        ("type", Value::from("wireguard")),
        ("interface-name", Value::from(name.to_owned())),
        ("autoconnect", Value::from(false)),
    ]);
    let id = uuid();
    if !id.is_empty() {
        connection.insert("uuid", Value::from(id));
    }
    let mut wireguard: Section = HashMap::from([
        ("private-key", Value::from(wg.private_key.clone())),
        ("private-key-flags", Value::from(0u32)),
    ]);
    if let Some(port) = wg.listen_port {
        wireguard.insert("listen-port", Value::from(port));
    }
    if let Some(mtu) = wg.mtu {
        wireguard.insert("mtu", Value::from(mtu));
    }
    if let Some(mark) = wg.fwmark {
        wireguard.insert("fwmark", Value::from(mark));
    }
    let peers: Vec<HashMap<&str, Value>> = wg
        .peers
        .iter()
        .map(|p| {
            let mut peer: HashMap<&str, Value> = HashMap::from([
                ("public-key", Value::from(p.public_key.clone())),
                ("allowed-ips", Value::from(p.allowed_ips.clone())),
            ]);
            if let Some(endpoint) = &p.endpoint {
                peer.insert("endpoint", Value::from(endpoint.clone()));
            }
            if let Some(psk) = &p.preshared_key {
                peer.insert("preshared-key", Value::from(psk.clone()));
                peer.insert("preshared-key-flags", Value::from(0u32));
            }
            if let Some(keepalive) = p.keepalive {
                peer.insert("persistent-keepalive", Value::from(keepalive));
            }
            peer
        })
        .collect();
    wireguard.insert("peers", Value::from(peers));
    let ip = |v6: bool| -> Section<'static> {
        let addresses: Vec<HashMap<&str, Value>> = wg
            .addresses
            .iter()
            .filter(|(a, _)| a.is_ipv6() == v6)
            .map(|(a, p)| {
                HashMap::from([
                    ("address", Value::from(a.to_string())),
                    ("prefix", Value::from(*p)),
                ])
            })
            .collect();
        let mut section: Section = HashMap::from([(
            "method",
            Value::from(if addresses.is_empty() {
                "disabled"
            } else {
                "manual"
            }),
        )]);
        if !addresses.is_empty() {
            section.insert("address-data", Value::from(addresses));
        }
        let dns: Vec<IpAddr> = wg
            .dns
            .iter()
            .copied()
            .filter(|d| d.is_ipv6() == v6)
            .collect();
        if !dns.is_empty() {
            if v6 {
                let dns: Vec<Vec<u8>> = dns
                    .iter()
                    .filter_map(|d| match d {
                        IpAddr::V6(d) => Some(d.octets().to_vec()),
                        _ => None,
                    })
                    .collect();
                section.insert("dns", Value::from(dns));
            } else {
                // NetworkManager's IPv4 DNS: each address's bytes in network order as a u32.
                let dns: Vec<u32> = dns
                    .iter()
                    .filter_map(|d| match d {
                        IpAddr::V4(d) => Some(u32::from_ne_bytes(d.octets())),
                        _ => None,
                    })
                    .collect();
                section.insert("dns", Value::from(dns));
            }
        }
        if !wg.search.is_empty() {
            section.insert("dns-search", Value::from(wg.search.clone()));
        }
        section
    };
    HashMap::from([
        ("connection", connection),
        ("wireguard", wireguard),
        ("ipv4", ip(false)),
        ("ipv6", ip(true)),
    ])
}

async fn add_wireguard(name: &str, wg: &WireGuard) -> Result<(), String> {
    let conn = isle_bus::system().await.map_err(|e| e.to_string())?;
    let settings = wireguard_settings(name, wg);
    // Saved to disk, and not joined by itself.
    let flags: u32 = 0x1 | 0x20;
    let options: HashMap<&str, Value> = HashMap::new();
    let proxy = zbus::Proxy::new(
        &conn,
        NM,
        SETTINGS_PATH,
        "org.freedesktop.NetworkManager.Settings",
    )
    .await
    .map_err(|e| e.to_string())?;
    // Interactive, so polkit may ask for a password where its rules want one.
    proxy
        .call_with_flags::<_, _, (
            zbus::zvariant::OwnedObjectPath,
            HashMap<String, zbus::zvariant::OwnedValue>,
        )>(
            "AddConnection2",
            zbus::proxy::MethodFlags::AllowInteractiveAuth.into(),
            &(settings, flags, options),
        )
        .await
        .map_err(|e| match e {
            zbus::Error::MethodError(name, ..) if name.as_str().ends_with("PermissionDenied") => {
                "You aren't allowed to add network connections.".to_owned()
            }
            e => e.to_string(),
        })?;
    Ok(())
}

/// The OpenVPN plugin reads the file through `nmcli`; the connection is then set not to join
/// by itself, as it would.
async fn import_openvpn(file: &Path) -> Result<String, String> {
    let out = tokio::process::Command::new("nmcli")
        .args(["connection", "import", "type", "openvpn", "file"])
        .arg(file)
        .output()
        .await
        .map_err(|e| e.to_string())?;
    let said =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        let line = said
            .lines()
            .map(str::trim)
            .rfind(|l| !l.is_empty())
            .unwrap_or("NetworkManager refused it.");
        let line = line.strip_prefix("Error: ").unwrap_or(line);
        return Err(match line {
            l if l.contains("valid OpenVPN") => {
                let reason = l
                    .rsplit_once('(')
                    .and_then(|(_, r)| r.split_once(')'))
                    .map(|(r, _)| format!(" ({r})"))
                    .unwrap_or_default();
                format!("It isn't an OpenVPN client configuration{reason}.")
            }
            l => l.to_owned(),
        });
    }
    // "Connection 'office' (uuid) successfully added."
    let name = said
        .split('\'')
        .nth(1)
        .map(str::to_owned)
        .unwrap_or_default();
    let uuid = said
        .split('(')
        .nth(1)
        .and_then(|s| s.split(')').next())
        .unwrap_or_default()
        .to_owned();
    if let Ok(conn) = isle_bus::system().await
        && let Ok(reply) = conn
            .call_method(
                Some(NM),
                SETTINGS_PATH,
                Some("org.freedesktop.NetworkManager.Settings"),
                "GetConnectionByUuid",
                &(uuid.as_str(),),
            )
            .await
        && let Ok(path) = reply
            .body()
            .deserialize::<zbus::zvariant::OwnedObjectPath>()
        && let Err(e) = crate::set_auto_join(path.as_str(), false).await
    {
        tracing::warn!("{name}: not set to stay off: {e}");
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
    const PEER: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";

    #[test]
    fn a_wg_quick_file_reads_into_its_settings() {
        let text = format!(
            "[Interface]\n# home\nPrivateKey = {KEY}\nAddress = 10.2.0.2/32, fd00::2/128\n\
             DNS = 10.2.0.1, home.lan\nPostUp = iptables -A x\n\n[Peer]\nPublicKey = {PEER}\n\
             AllowedIPs = 0.0.0.0/0, ::/0\nEndpoint = 203.0.113.4:51820\nPersistentKeepalive = 25\n"
        );
        let wg = parse_wireguard(&text).unwrap();
        assert_eq!(wg.private_key, KEY);
        assert_eq!(wg.addresses.len(), 2);
        assert_eq!(wg.dns, vec!["10.2.0.1".parse::<IpAddr>().unwrap()]);
        assert_eq!(wg.search, vec!["home.lan"]);
        let peer = &wg.peers[0];
        assert_eq!(peer.allowed_ips, vec!["0.0.0.0/0", "::/0"]);
        assert_eq!(peer.endpoint.as_deref(), Some("203.0.113.4:51820"));
        assert_eq!(peer.keepalive, Some(25));
        let settings = wireguard_settings("home", &wg);
        assert_eq!(settings["connection"]["autoconnect"], Value::from(false));
        assert_eq!(settings["ipv4"]["method"], Value::from("manual"));
        assert_eq!(
            settings["ipv4"]["dns"],
            Value::from(vec![u32::from_ne_bytes([10, 2, 0, 1])])
        );
    }

    #[test]
    fn a_refusal_says_why_in_words() {
        assert_eq!(
            parse_wireguard("[Interface]\nPrivateKey = nope\n").unwrap_err(),
            "Its private key isn't a WireGuard key."
        );
        assert_eq!(
            parse_wireguard("hello\n").unwrap_err(),
            "Line 1 isn't a setting."
        );
        assert_eq!(
            parse_wireguard(&format!("[Interface]\nPrivateKey = {KEY}\nColour = red\n"))
                .unwrap_err(),
            "Line 3 isn't a WireGuard setting."
        );
        assert_eq!(
            parse_wireguard("[Peer]\n").unwrap_err(),
            "It has no private key."
        );
    }

    #[test]
    fn a_name_must_be_an_interface_name() {
        assert!(interface_name("travel"));
        assert!(!interface_name("my-travel-tunnel"));
        assert!(!interface_name("my travel"));
    }
}
