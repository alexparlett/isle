//! Proton VPN through its command-line tool `protonvpn`, its tunnel read from NetworkManager.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::LazyLock,
    time::Duration,
};

use futures_util::StreamExt;
use isle_bus::{Error, Props};
use tokio::{process::Command, sync::Mutex};
use zbus::Connection;

use super::{Account, Country, Done, OptionDef, Place, Provider, Server, Service, Setting};

const ID: &str = "proton";
const PROGRAM: &str = "protonvpn";
/// What NetworkManager's connection for Proton's tunnel is named: "ProtonVPN CH#12".
const TUNNEL_PREFIX: &str = "ProtonVPN ";
/// The device Proton's tunnels use.
const TUNNEL_DEVICE: &str = "proton0";
/// Proton's kill switch connections: "pvpn-killswitch", "pvpn-killswitch-ipv6".
const KILL_SWITCH_PREFIX: &str = "pvpn-killswitch";
/// A read reaches Proton's servers when its server list is stale.
const READ_TIMEOUT: Duration = Duration::from_secs(45);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(90);
/// How often the server's load is read while connected (choice 5).
const STATUS_EVERY: Duration = Duration::from_secs(60);
/// How often the account is read while a sign-in is under way, and for how long at most.
const SIGN_IN_POLL: Duration = Duration::from_secs(3);
const SIGN_IN_FOR: Duration = Duration::from_secs(300);

/// Proton's options in the order its card lists them.
const OPTIONS: &[OptionDef] = &[
    OptionDef {
        key: "kill-switch",
        label: "Kill switch",
        help: Some("Blocks the internet if the VPN drops, until you disconnect."),
        values: &[("off", "Off"), ("standard", "On")],
        keywords: Some(&[]),
    },
    OptionDef {
        key: "netshield",
        label: "NetShield",
        help: Some("Blocks harmful sites, and ads and trackers if chosen."),
        values: &[
            ("off", "Off"),
            ("malware-only", "Malware"),
            ("malware-ads-trackers", "Malware, ads and trackers"),
        ],
        keywords: Some(&["ad blocker", "trackers"]),
    },
    OptionDef {
        key: "vpn-accelerator",
        label: "VPN Accelerator",
        help: None,
        values: super::OFF_ON,
        keywords: None,
    },
    OptionDef {
        key: "moderate-nat",
        label: "Moderate NAT",
        help: Some("Lets games and peer-to-peer apps reach you more easily."),
        values: super::OFF_ON,
        keywords: None,
    },
    OptionDef {
        key: "port-forwarding",
        label: "Port forwarding",
        help: None,
        values: super::OFF_ON,
        keywords: None,
    },
    OptionDef {
        key: "ipv6",
        label: "IPv6",
        help: None,
        values: super::OFF_ON,
        keywords: None,
    },
    OptionDef {
        key: "custom-dns",
        label: "Custom DNS",
        help: None,
        values: super::OFF_ON,
        keywords: None,
    },
    OptionDef {
        key: "anonymous-crash-reports",
        label: "Send anonymous crash reports",
        help: None,
        values: super::OFF_ON,
        keywords: None,
    },
];

/// Proton VPN through `protonvpn` (B214).
pub struct Proton;

impl Provider for Proton {
    fn id(&self) -> &'static str {
        ID
    }

    fn name(&self) -> &'static str {
        "Proton VPN"
    }

    fn short(&self) -> &'static str {
        "Proton"
    }

    fn keywords(&self) -> &'static [&'static str] {
        &["proton", "sign in", "sign out"]
    }

    fn options(&self) -> &'static [OptionDef] {
        OPTIONS
    }

    fn is_tunnel(&self, id: &str, interface: &str) -> bool {
        id.starts_with(TUNNEL_PREFIX) || interface == TUNNEL_DEVICE
    }

    fn is_kill_switch(&self, id: &str) -> bool {
        id.starts_with(KILL_SWITCH_PREFIX)
    }

    fn wants_sign_in(&self, error: &str) -> bool {
        wants_sign_in(error)
    }

    fn sign_in_command(&self) -> Option<Vec<String>> {
        sign_in_command()
    }

    fn connect<'a>(&'a self, place: &'a Place) -> Done<'a> {
        Box::pin(connect(place))
    }

    fn disconnect(&self) -> Done<'_> {
        Box::pin(disconnect())
    }

    fn sign_out(&self) -> Done<'_> {
        Box::pin(sign_out())
    }

    fn set<'a>(&'a self, key: &'a str, value: &'a str) -> Done<'a> {
        Box::pin(set(key, value))
    }

    fn watch<'a>(
        &'static self,
        emit: &'a (dyn Fn(Service) + Send + Sync),
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<(), Error>> + Send + 'a>> {
        Box::pin(watch(emit))
    }
}

/// One call of the tool at a time: it keeps its session and server list in files.
static CALLS: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

/// `ISLE_PROTONVPN` when set (empty for none), else `protonvpn` on `PATH`.
pub fn find() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ISLE_PROTONVPN") {
        return (!p.is_empty()).then(|| p.into());
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(PROGRAM))
        .find(|p| is_program(p))
}

fn is_program(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The tool's error: its last `Error:` line, else its last line.
pub fn error_line(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines
        .iter()
        .rev()
        .find_map(|l| l.strip_prefix("Error:"))
        .map(|l| l.trim().to_owned())
        .or_else(|| lines.last().map(|l| (*l).to_owned()))
        .unwrap_or_else(|| "Proton VPN did not answer".into())
}

/// The tool's words for a session Proton no longer accepts, or none at all.
pub fn wants_sign_in(text: &str) -> bool {
    let t = text.to_lowercase();
    t.contains("401")
        || t.contains("invalid access token")
        || t.contains("authentication required")
        || t.contains("sign in with")
}

/// Runs the tool with `args`; its output, or its error line.
async fn run(program: &Path, args: &[&str], limit: Duration) -> Result<String, String> {
    let _one = CALLS.lock().await;
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| e.to_string())?;
    let out = tokio::time::timeout(limit, child.wait_with_output())
        .await
        .map_err(|_| "Proton VPN did not answer in time".to_owned())?
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        return Ok(stdout);
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    Err(error_line(&format!("{stdout}\n{stderr}")))
}

/// `info`'s "Account: 'name'"; none while signed out.
pub fn parse_account(text: &str) -> Option<String> {
    let line = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("Account:"))?;
    let name = line.trim().trim_matches(|c| c == '\'' || c == '"').trim();
    (!name.is_empty() && name != "None").then(|| name.to_owned())
}

/// A table as `tabulate` draws it: a header, a line of dashes giving each column's start,
/// then the rows. The last column runs to the end of its line.
pub fn parse_table(text: &str) -> Vec<Vec<String>> {
    let lines: Vec<&str> = text.lines().collect();
    let Some(rule) = lines
        .iter()
        .position(|l| !l.trim().is_empty() && l.trim().chars().all(|c| c == '-' || c == ' '))
    else {
        return Vec::new();
    };
    let mut starts = Vec::new();
    let mut before = ' ';
    for (i, c) in lines[rule].char_indices() {
        if c == '-' && before == ' ' {
            starts.push(i);
        }
        before = c;
    }
    lines[rule + 1..]
        .iter()
        .take_while(|l| !l.trim().is_empty())
        .map(|line| {
            let chars: Vec<char> = line.chars().collect();
            let rule_chars: Vec<usize> = starts.clone();
            rule_chars
                .iter()
                .enumerate()
                .map(|(n, &at)| {
                    let end = rule_chars.get(n + 1).copied().unwrap_or(chars.len());
                    chars
                        .get(at.min(chars.len())..end.min(chars.len()))
                        .map(|c| c.iter().collect::<String>().trim().to_owned())
                        .unwrap_or_default()
                })
                .collect()
        })
        .collect()
}

/// `status` while connected: the server, where it is, its load and the protocol.
pub fn parse_status(text: &str) -> Option<Server> {
    let field = |key: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(key).map(|v| v.trim().to_owned()))
    };
    if !field("Status:")?.eq_ignore_ascii_case("connected") {
        return None;
    }
    let server = field("Server:")?;
    let (name, location) = match server.split_once(" in ") {
        Some((n, l)) => (n.trim().to_owned(), l.trim().to_owned()),
        None => (server.clone(), String::new()),
    };
    Some(Server {
        name,
        location,
        load: field("Load:").and_then(|l| l.trim_end_matches('%').trim().parse().ok()),
        protocol: field("Protocol:"),
    })
}

/// `config list`'s table as settings, in the card's order.
pub fn parse_settings(text: &str) -> Vec<Setting> {
    let mut settings: Vec<Setting> = parse_table(text)
        .into_iter()
        .filter_map(|row| {
            let key = row.first()?.clone();
            let value = row.get(1).cloned().unwrap_or_default();
            let locked = value.eq_ignore_ascii_case("Upgrade to enable");
            (!key.is_empty()).then(|| {
                let mut setting = super::setting(OPTIONS, &key, &value, locked);
                // Its servers are set with the tool's `--dns`; Isle shows them.
                if key == "custom-dns" {
                    let word = setting.word().to_owned();
                    let servers = value
                        .trim_start_matches(&word)
                        .trim()
                        .trim_matches(['[', ']'])
                        .to_owned();
                    setting.shown = Some(if word == "off" || servers.is_empty() {
                        if word == "off" { "Off" } else { "On" }.to_owned()
                    } else {
                        servers
                    });
                }
                setting
            })
        })
        .collect();
    super::in_order(OPTIONS, &mut settings);
    settings
}

/// `countries list`'s table as countries.
pub fn parse_countries(text: &str) -> Vec<Country> {
    parse_table(text)
        .into_iter()
        .filter_map(|row| {
            let (name, code) = (row.first()?.clone(), row.get(1)?.clone());
            (!name.is_empty() && code.len() == 2).then(|| Country {
                code: code.to_uppercase(),
                name,
                cities: None,
            })
        })
        .collect()
}

/// `cities list`'s table as city names.
pub fn parse_cities(text: &str) -> Vec<String> {
    parse_table(text)
        .into_iter()
        .filter_map(|row| row.into_iter().next().filter(|c| !c.is_empty()))
        .collect()
}

/// `connect`'s arguments for a place.
pub fn connect_args(place: &Place) -> Vec<String> {
    let mut args = vec!["connect".to_owned()];
    match place {
        Place::Fastest => {}
        Place::Country { code, .. } => args.extend(["--country".into(), code.clone()]),
        Place::City { name, .. } => args.extend(["--city".into(), name.clone()]),
        Place::Server(name) => args.push(name.clone()),
    }
    args
}

fn program() -> Result<PathBuf, String> {
    find().ok_or_else(|| "Proton VPN's command-line tool isn't installed.".to_owned())
}

/// Connects to a place; the tool's error line if it could not.
pub async fn connect(place: &Place) -> Result<(), String> {
    let args = connect_args(place);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = run(&program()?, &args, CONNECT_TIMEOUT).await.map(drop);
    super::slot(ID).reread();
    done
}

pub async fn disconnect() -> Result<(), String> {
    let done = run(&program()?, &["disconnect"], CONNECT_TIMEOUT)
        .await
        .map(drop);
    super::slot(ID).reread();
    done
}

/// Sets one of the tool's options to one of its values.
pub async fn set(key: &str, value: &str) -> Result<(), String> {
    let done = run(&program()?, &["config", "set", key, value], READ_TIMEOUT)
        .await
        .map(drop);
    super::slot(ID).reread();
    done
}

pub async fn sign_out() -> Result<(), String> {
    let done = run(&program()?, &["signout"], CONNECT_TIMEOUT)
        .await
        .map(drop);
    super::slot(ID).reread();
    done
}

/// What a terminal runs to sign in; the tool asks there itself.
pub fn sign_in_command() -> Option<Vec<String>> {
    Some(vec![
        find()?.to_string_lossy().into_owned(),
        "signin".into(),
    ])
}

/// Proton's tunnel as NetworkManager has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tunnel {
    Down,
    Connecting,
    Up,
}

/// Proton's tunnel among NetworkManager's active connections.
pub async fn tunnel(conn: &Connection) -> Tunnel {
    const NM: &str = "org.freedesktop.NetworkManager";
    let Ok(manager) = Props::read(conn, NM, "/org/freedesktop/NetworkManager", NM).await else {
        return Tunnel::Down;
    };
    for path in manager.paths("ActiveConnections") {
        let Ok(active) = Props::read(
            conn,
            NM,
            &path,
            "org.freedesktop.NetworkManager.Connection.Active",
        )
        .await
        else {
            continue;
        };
        if !active
            .str("Id")
            .unwrap_or_default()
            .starts_with(TUNNEL_PREFIX)
        {
            continue;
        }
        return match active.i64("State") {
            Some(1) => Tunnel::Connecting,
            Some(2) => Tunnel::Up,
            _ => Tunnel::Down,
        };
    }
    Tunnel::Down
}

/// Reads the account, then while signed in the options and places, and the server while
/// the tunnel is up.
async fn read_all(program: &Path, service: &mut Service, up: bool) {
    service.error = None;
    service.account = match run(program, &["info"], READ_TIMEOUT).await {
        Ok(text) => parse_account(&text).map_or(Account::SignedOut, Account::SignedIn),
        Err(e) if wants_sign_in(&e) => Account::SignedOut,
        Err(e) => {
            service.error = Some(e);
            Account::SignedOut
        }
    };
    let Account::SignedIn(name) = service.account.clone() else {
        service.countries.clear();
        service.settings.clear();
        service.server = None;
        return;
    };
    match run(program, &["countries", "list"], READ_TIMEOUT).await {
        Ok(text) => {
            let mut countries = parse_countries(&text);
            for c in &mut countries {
                c.cities = service
                    .countries
                    .iter()
                    .find(|o| o.code == c.code)
                    .and_then(|o| o.cities.clone());
            }
            service.countries = countries;
        }
        Err(e) if wants_sign_in(&e) => {
            service.account = Account::Lapsed(name);
            service.error = Some(e);
            return;
        }
        Err(e) => service.error = Some(e),
    }
    match run(program, &["config", "list"], READ_TIMEOUT).await {
        Ok(text) => service.settings = parse_settings(&text),
        Err(e) => service.error = Some(e),
    }
    read_status(program, service, up).await;
}

async fn read_status(program: &Path, service: &mut Service, up: bool) {
    if !up {
        service.server = None;
        return;
    }
    match run(program, &["status"], READ_TIMEOUT).await {
        Ok(text) => service.server = parse_status(&text),
        Err(e) if wants_sign_in(&e) => {
            if let Account::SignedIn(name) = &service.account {
                service.account = Account::Lapsed(name.clone());
            }
            service.error = Some(e);
        }
        Err(e) => service.error = Some(e),
    }
}

async fn read_cities(program: &Path, service: &mut Service, code: &str) {
    if !service.account.signed_in() {
        return;
    }
    match run(program, &["cities", "list", code], READ_TIMEOUT).await {
        Ok(text) => {
            let cities = parse_cities(&text);
            if let Some(c) = service.countries.iter_mut().find(|c| c.code == code) {
                c.cities = Some(cities);
            }
        }
        Err(e) => service.error = Some(e),
    }
}

/// Follows Proton VPN, calling `emit` with each state that differs from the last.
pub async fn watch(emit: &(dyn Fn(Service) + Send + Sync)) -> Result<(), Error> {
    let slot = super::slot(ID);
    let Some(program) = find() else {
        emit(Service {
            id: ID.into(),
            account: Account::Absent,
            ..Default::default()
        });
        return std::future::pending().await;
    };
    let conn = isle_bus::system().await?;
    let mut signals = isle_bus::signals_under(
        &conn,
        "org.freedesktop.NetworkManager",
        "/org/freedesktop/NetworkManager",
    )
    .await?;
    let mut rereads = isle_bus::Rereads::new(Duration::from_millis(200));
    let mut state = tunnel(&conn).await;
    let mut service = Service {
        id: ID.into(),
        ..Default::default()
    };
    read_all(&program, &mut service, state == Tunnel::Up).await;
    emit(service.clone());
    let mut tick = tokio::time::interval(STATUS_EVERY);
    tick.tick().await;
    let mut sign_in_until: Option<tokio::time::Instant> = None;
    let mut cities = std::collections::BTreeSet::<String>::new();
    let mut sign_in_poll = tokio::time::interval(SIGN_IN_POLL);
    loop {
        tokio::select! {
            _ = sign_in_poll.tick(), if sign_in_until.is_some() => {
                let before = service.account.clone();
                read_all(&program, &mut service, state == Tunnel::Up).await;
                let past = sign_in_until.is_some_and(|t| tokio::time::Instant::now() >= t);
                if service.account.signed_in() || past {
                    sign_in_until = None;
                }
                if service.account == before && sign_in_until.is_some() {
                    continue;
                }
            }
            _ = slot.woken.notified() => {
                let wants = slot.take();
                if wants.signing_in {
                    sign_in_until = Some(tokio::time::Instant::now() + SIGN_IN_FOR);
                    sign_in_poll.reset();
                }
                if wants.reread {
                    state = tunnel(&conn).await;
                    read_all(&program, &mut service, state == Tunnel::Up).await;
                }
                cities.extend(wants.cities);
            }
            // One country a turn, so a page shows each as it comes and a signal waits no longer.
            Some(code) = async { cities.pop_first() }, if !cities.is_empty() => {
                let known = service
                    .countries
                    .iter()
                    .any(|c| c.code == code && c.cities.is_some());
                if known {
                    continue;
                }
                read_cities(&program, &mut service, &code).await;
            }
            now = rereads.next(|| tunnel(&conn)) => {
                if now == state {
                    continue;
                }
                state = now;
                read_status(&program, &mut service, state == Tunnel::Up).await;
            }
            signal = signals.next() => {
                if signal.is_none() {
                    return Err("the bus connection ended".into());
                }
                rereads.changed();
                continue;
            }
            _ = tick.tick() => {
                if state != Tunnel::Up {
                    continue;
                }
                read_status(&program, &mut service, true).await;
            }
        }
        emit(service.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COUNTRIES: &str =
        "Country         Code\n--------------  ------\nSwitzerland     CH\nUnited States   US\n";

    #[test]
    fn a_table_splits_at_its_rule() {
        assert_eq!(
            parse_countries(COUNTRIES),
            [
                Country {
                    code: "CH".into(),
                    name: "Switzerland".into(),
                    cities: None
                },
                Country {
                    code: "US".into(),
                    name: "United States".into(),
                    cities: None
                },
            ]
        );
    }

    #[test]
    fn settings_keep_a_value_with_spaces() {
        let text = "\nCurrent configuration\nSetting                  Value\n-----------------------  -------\nnetshield                malware-only\nkill-switch              off\ncustom-dns               on  [1.1.1.1, 8.8.8.8]\nport-forwarding          Upgrade to enable\n\nUse 'protonvpn config set <setting> <value>' to change settings.\n";
        let s = parse_settings(text);
        let keys: Vec<&str> = s.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(
            keys,
            ["kill-switch", "netshield", "port-forwarding", "custom-dns"]
        );
        assert_eq!(s[1].values, ["off", "malware-only", "malware-ads-trackers"]);
        assert_eq!(s[1].labels, ["Off", "Malware", "Malware, ads and trackers"]);
        assert_eq!(s[3].value, "on  [1.1.1.1, 8.8.8.8]");
        assert_eq!(s[3].word(), "on");
        assert_eq!(s[3].shown.as_deref(), Some("1.1.1.1, 8.8.8.8"));
        assert!(s[2].locked);
    }

    #[test]
    fn the_account_is_named_or_none() {
        assert_eq!(
            parse_account("Account: 'alex@example.com'\n").as_deref(),
            Some("alex@example.com")
        );
        assert_eq!(parse_account("Account: 'None'\n"), None);
    }

    #[test]
    fn status_names_the_server_and_its_load() {
        let s = parse_status("Status: Connected\nServer: CH#12 in Zürich, Switzerland\nLoad: 23%\nProtocol: wireguard\n").unwrap();
        assert_eq!(s.name, "CH#12");
        assert_eq!(s.place(), "Zürich");
        assert_eq!(s.load, Some(23));
        assert_eq!(parse_status("Status: Disconnected\n"), None);
    }

    #[test]
    fn the_error_is_the_last_error_line() {
        let text = "Server list is outdated, updating... This may take a moment.\nError: [HTTP/401, 401] Invalid access token\n";
        assert_eq!(error_line(text), "[HTTP/401, 401] Invalid access token");
        assert!(wants_sign_in(text));
        assert!(!wants_sign_in(
            "Error: Invalid country code 'XX'. Please use a valid country code."
        ));
    }

    #[test]
    fn places_become_connect_arguments() {
        assert_eq!(connect_args(&Place::Fastest), ["connect"]);
        assert_eq!(
            connect_args(&Place::Country {
                code: "CH".into(),
                name: "Switzerland".into()
            }),
            ["connect", "--country", "CH"]
        );
        assert_eq!(
            connect_args(&Place::City {
                name: "New York".into(),
                code: "US".into(),
                country: "United States".into()
            }),
            ["connect", "--city", "New York"]
        );
    }
}
