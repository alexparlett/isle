//! `org.freedesktop.NetworkManager`: a wired device, a Wi-Fi device with networks in range,
//! saved connections, and VPNs, enough for what Isle reads and asks.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use zbus::{
    Connection,
    object_server::SignalEmitter,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

const NM: &str = "/org/freedesktop/NetworkManager";
const WIRED: &str = "/org/freedesktop/NetworkManager/Devices/1";
const WIFI: &str = "/org/freedesktop/NetworkManager/Devices/2";

/// A network in range.
#[derive(Clone, Debug)]
pub struct Ap {
    pub ssid: String,
    pub strength: u8,
    pub secured: bool,
}

/// A saved connection: Wi-Fi by its SSID, a Wi-Fi profile in full, a VPN, a wired
/// profile by its name, or a connection a program made of a type and on a device.
#[derive(Clone, Debug)]
pub enum Saved {
    Wifi(String),
    Profile(Profile),
    Vpn(String),
    Wired(String),
    Other(Other),
}

/// A connection by its type and device: Proton's `wireguard` tunnel on `proton0`, or its kill
/// switch's `dummy`.
#[derive(Clone, Debug)]
pub struct Other {
    pub id: String,
    pub kind: String,
    pub interface: String,
}

/// A saved Wi-Fi profile with where it keeps its password.
#[derive(Clone, Debug)]
pub struct Profile {
    pub id: String,
    pub uuid: String,
    pub ssid: String,
    /// `key-mgmt`: `wpa-psk`, `sae`, `wpa-eap`, `none` for WEP; empty for an open network.
    pub key_mgmt: String,
    /// The password's secret flags: 0 kept by NetworkManager, 1 by the agent, 2 not saved.
    pub flags: u32,
    pub password: String,
    pub identity: Option<String>,
}

#[derive(Default)]
struct Model {
    wifi_enabled: bool,
    wired_state: u32,
    wifi_state: u32,
    aps: Vec<Ap>,
    current: Option<usize>,
    saved: Vec<Saved>,
    /// Active connections by saved index.
    active: Vec<usize>,
    scans: u32,
    /// The secret agent's unique name, once one registers.
    agent: Option<String>,
    /// What a secured network takes.
    password: String,
    /// Saved connections deleted, by index.
    deleted: Vec<usize>,
    /// Saved connections set not to join by themselves, by index.
    manual: Vec<usize>,
    /// The settings each Update carried, by index, secrets included.
    updates: Vec<(usize, HashMap<String, HashMap<String, OwnedValue>>)>,
    /// `GetSecrets` refuses, as NetworkManager's polkit check does when the user says no.
    refuse_secrets: bool,
    secrets_asked: u32,
    /// Wired and Wi-Fi profiles' `wake-on-lan` or `wake-on-wlan`, by index; absent is the
    /// default, `0x1`.
    wake: HashMap<usize, u32>,
    /// Active connections' states by saved index, where not activated (2).
    activation: HashMap<usize, u32>,
    /// What each `AddConnection2` carried, with its flags, by saved index.
    added: Vec<(usize, u32, HashMap<String, HashMap<String, OwnedValue>>)>,
}

/// The setting and key a saved connection keeps its wake flags in.
fn wake_key(saved: &Saved) -> Option<(&'static str, &'static str)> {
    match saved {
        Saved::Wired(_) => Some(("802-3-ethernet", "wake-on-lan")),
        Saved::Wifi(_) | Saved::Profile(_) => Some(("802-11-wireless", "wake-on-wlan")),
        Saved::Vpn(_) | Saved::Other(_) => None,
    }
}

/// The settings a secured network's request carries, as NetworkManager sends them.
fn wifi_settings(ssid: &str) -> HashMap<String, HashMap<String, OwnedValue>> {
    let mut connection = HashMap::new();
    connection.insert("id".to_owned(), OwnedValue::from(zbus::zvariant::Str::from(ssid.to_owned())));
    connection.insert("uuid".to_owned(), OwnedValue::from(zbus::zvariant::Str::from("0f3e-test")));
    connection.insert("type".to_owned(), OwnedValue::from(zbus::zvariant::Str::from("802-11-wireless")));
    let mut wireless = HashMap::new();
    wireless.insert(
        "ssid".to_owned(),
        OwnedValue::try_from(Value::from(ssid.as_bytes().to_vec())).unwrap(),
    );
    let mut security = HashMap::new();
    security.insert("key-mgmt".to_owned(), OwnedValue::from(zbus::zvariant::Str::from("wpa-psk")));
    HashMap::from([
        ("connection".to_owned(), connection),
        ("802-11-wireless".to_owned(), wireless),
        ("802-11-wireless-security".to_owned(), security),
    ])
}

/// Asks the agent `agent` for a setting's secrets, as NetworkManager does.
async fn get_secrets(
    conn: &Connection,
    agent: &str,
    settings: HashMap<String, HashMap<String, OwnedValue>>,
    setting: &str,
    hints: Vec<String>,
    flags: u32,
) -> Result<HashMap<String, HashMap<String, OwnedValue>>, String> {
    let path = ObjectPath::try_from(format!("{NM}/Settings/99")).unwrap();
    let reply = conn
        .call_method(
            Some(agent),
            "/org/freedesktop/NetworkManager/SecretAgent",
            Some("org.freedesktop.NetworkManager.SecretAgent"),
            "GetSecrets",
            &(settings, path, setting, hints, flags),
        )
        .await
        .map_err(|e| e.to_string())?;
    reply.body().deserialize().map_err(|e| e.to_string())
}

struct AgentManager(Shared);

#[zbus::interface(name = "org.freedesktop.NetworkManager.AgentManager")]
impl AgentManager {
    fn register_with_capabilities(
        &self,
        _identifier: String,
        _capabilities: u32,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) {
        self.0.lock().unwrap().agent = header.sender().map(|s| s.to_string());
    }

    fn unregister(&self) {
        self.0.lock().unwrap().agent = None;
    }
}

type Shared = Arc<Mutex<Model>>;

fn op(path: String) -> OwnedObjectPath {
    OwnedObjectPath::try_from(path).unwrap()
}

fn ap_path(i: usize) -> OwnedObjectPath {
    op(format!("{NM}/AccessPoint/{i}"))
}

fn saved_path(i: usize) -> OwnedObjectPath {
    op(format!("{NM}/Settings/{i}"))
}

fn active_path(i: usize) -> OwnedObjectPath {
    op(format!("{NM}/ActiveConnection/{i}"))
}

fn index(path: &ObjectPath<'_>) -> Option<usize> {
    path.as_str().rsplit('/').next()?.parse().ok()
}

struct Manager(Shared);

#[zbus::interface(name = "org.freedesktop.NetworkManager")]
impl Manager {
    #[zbus(property)]
    fn wireless_enabled(&self) -> bool {
        self.0.lock().unwrap().wifi_enabled
    }

    #[zbus(property)]
    async fn set_wireless_enabled(&mut self, on: bool) {
        let mut m = self.0.lock().unwrap();
        m.wifi_enabled = on;
        m.wifi_state = if on { 30 } else { 20 };
        if !on {
            m.current = None;
        }
    }

    #[zbus(property)]
    fn devices(&self) -> Vec<OwnedObjectPath> {
        vec![op(WIRED.into()), op(WIFI.into())]
    }

    #[zbus(property)]
    fn active_connections(&self) -> Vec<OwnedObjectPath> {
        self.0
            .lock()
            .unwrap()
            .active
            .iter()
            .map(|i| active_path(*i))
            .collect()
    }

    async fn activate_connection(
        &mut self,
        connection: ObjectPath<'_>,
        _device: ObjectPath<'_>,
        _object: ObjectPath<'_>,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let i = index(&connection).ok_or(zbus::fdo::Error::InvalidArgs("no such".into()))?;
        let saved = self.0.lock().unwrap().saved.get(i).cloned();
        match saved {
            Some(Saved::Wifi(ssid)) => {
                let mut m = self.0.lock().unwrap();
                m.current = m.aps.iter().position(|a| a.ssid == ssid);
                m.wifi_state = 100;
                let saved = m.saved.clone();
                m.active
                    .retain(|a| !matches!(saved.get(*a), Some(Saved::Wifi(_))));
                m.active.push(i);
                drop(m);
            }
            Some(Saved::Vpn(_) | Saved::Profile(_) | Saved::Wired(_) | Saved::Other(_)) => {
                self.0.lock().unwrap().active.push(i)
            }
            None => return Err(zbus::fdo::Error::InvalidArgs("no such".into())),
        }
        server
            .at(active_path(i), Active(self.0.clone(), i))
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        let _ = Self::state_changed(&emitter, 70).await;
        Ok(active_path(i))
    }

    async fn add_and_activate_connection2(
        &mut self,
        _settings: HashMap<String, HashMap<String, OwnedValue>>,
        _device: ObjectPath<'_>,
        object: ObjectPath<'_>,
        #[zbus(connection)] conn: &Connection,
        _options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<(
        OwnedObjectPath,
        OwnedObjectPath,
        HashMap<String, OwnedValue>,
    )> {
        let ap = index(&object).ok_or(zbus::fdo::Error::InvalidArgs("no such".into()))?;
        // A secured network's password comes from the agent, asked again once if wrong.
        let (secured, agent, ssid, password) = {
            let m = self.0.lock().unwrap();
            let network = m.aps.get(ap).cloned();
            (
                network.as_ref().is_some_and(|n| n.secured),
                m.agent.clone(),
                network.map(|n| n.ssid).unwrap_or_default(),
                m.password.clone(),
            )
        };
        let mut joined = !secured;
        if let (true, Some(agent)) = (secured, agent) {
            for flags in [0x1 | 0x4, 0x1 | 0x2 | 0x4] {
                let secrets = get_secrets(
                    conn,
                    &agent,
                    wifi_settings(&ssid),
                    "802-11-wireless-security",
                    Vec::new(),
                    flags,
                )
                .await;
                let given = secrets
                    .ok()
                    .and_then(|s| s.get("802-11-wireless-security")?.get("psk").cloned())
                    .and_then(|v| String::try_from(v).ok());
                match given {
                    Some(given) if given == password => {
                        joined = true;
                        break;
                    }
                    Some(_) => continue,
                    None => break,
                }
            }
        }
        let i = {
            let mut m = self.0.lock().unwrap();
            let network = m
                .aps
                .get(ap)
                .cloned()
                .ok_or(zbus::fdo::Error::InvalidArgs("no such".into()))?;
            if !joined {
                return Err(zbus::fdo::Error::Failed(
                    "Secrets were required, but not provided".into(),
                ));
            }
            m.saved.push(Saved::Wifi(network.ssid.clone()));
            let i = m.saved.len() - 1;
            m.current = Some(ap);
            m.wifi_state = 100;
            m.active.push(i);
            i
        };
        let _ = server
            .at(saved_path(i), SavedIface(self.0.clone(), i))
            .await;
        let _ = server.at(active_path(i), Active(self.0.clone(), i)).await;
        let _ = Self::state_changed(&emitter, 70).await;
        Ok((saved_path(i), active_path(i), HashMap::new()))
    }

    async fn deactivate_connection(
        &mut self,
        active: ObjectPath<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        if let Some(i) = index(&active) {
            let mut m = self.0.lock().unwrap();
            m.active.retain(|a| *a != i);
            if matches!(m.saved.get(i), Some(Saved::Wifi(_))) {
                m.current = None;
                m.wifi_state = 30;
            }
        };
        let _ = Self::state_changed(&emitter, 70).await;
    }

    #[zbus(signal)]
    async fn state_changed(emitter: &SignalEmitter<'_>, state: u32) -> zbus::Result<()>;
}

struct Settings(Shared);

#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings")]
impl Settings {
    fn list_connections(&self) -> Vec<OwnedObjectPath> {
        let m = self.0.lock().unwrap();
        (0..m.saved.len())
            .filter(|i| !m.deleted.contains(i))
            .map(saved_path)
            .collect()
    }

    /// Saves a connection as a `wireguard` or other one on its interface; NetworkManager's
    /// checks are not made.
    async fn add_connection2(
        &self,
        settings: HashMap<String, HashMap<String, OwnedValue>>,
        flags: u32,
        _args: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> (OwnedObjectPath, HashMap<String, OwnedValue>) {
        let text = |key: &str| {
            settings
                .get("connection")
                .and_then(|c| c.get(key))
                .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
                .unwrap_or_default()
        };
        let auto = settings
            .get("connection")
            .and_then(|c| c.get("autoconnect"))
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(true);
        let i = {
            let mut m = self.0.lock().unwrap();
            m.saved.push(Saved::Other(Other {
                id: text("id"),
                kind: text("type"),
                interface: text("interface-name"),
            }));
            let i = m.saved.len() - 1;
            if !auto {
                m.manual.push(i);
            }
            m.added.push((i, flags, settings));
            i
        };
        let _ = server.at(saved_path(i), SavedIface(self.0.clone(), i)).await;
        let _ = Self::new_connection(&emitter, saved_path(i).as_ref()).await;
        (saved_path(i), HashMap::new())
    }

    #[zbus(signal)]
    async fn new_connection(
        emitter: &SignalEmitter<'_>,
        connection: ObjectPath<'_>,
    ) -> zbus::Result<()>;
}

fn profile_settings(p: &Profile) -> HashMap<String, HashMap<String, OwnedValue>> {
    let value = |v: Value<'_>| OwnedValue::try_from(v).unwrap();
    let mut out = HashMap::from([
        (
            "connection".to_owned(),
            HashMap::from([
                ("type".to_owned(), value(Value::from("802-11-wireless"))),
                ("id".to_owned(), value(Value::from(p.id.clone()))),
                ("uuid".to_owned(), value(Value::from(p.uuid.clone()))),
            ]),
        ),
        (
            "802-11-wireless".to_owned(),
            HashMap::from([("ssid".to_owned(), value(Value::from(p.ssid.clone().into_bytes())))]),
        ),
    ]);
    if p.key_mgmt.is_empty() {
        return out;
    }
    let mut security = HashMap::from([("key-mgmt".to_owned(), value(Value::from(p.key_mgmt.clone())))]);
    match p.key_mgmt.as_str() {
        "wpa-eap" | "ieee8021x" => {
            let mut x = HashMap::from([("password-flags".to_owned(), OwnedValue::from(p.flags))]);
            if let Some(identity) = &p.identity {
                x.insert("identity".to_owned(), value(Value::from(identity.clone())));
            }
            out.insert("802-1x".to_owned(), x);
        }
        "none" => {
            security.insert("wep-key-flags".to_owned(), OwnedValue::from(p.flags));
        }
        _ => {
            security.insert("psk-flags".to_owned(), OwnedValue::from(p.flags));
        }
    }
    out.insert("802-11-wireless-security".to_owned(), security);
    out
}

struct SavedIface(Shared, usize);

impl SavedIface {
    /// Its settings without its wake flags.
    fn settings(&self, saved: &Saved) -> HashMap<String, HashMap<String, OwnedValue>> {
        let value = |v: Value<'_>| OwnedValue::try_from(v).unwrap();
        let (kind, id) = match saved {
            Saved::Wifi(ssid) => ("802-11-wireless", ssid.clone()),
            Saved::Vpn(name) => ("vpn", name.clone()),
            Saved::Wired(name) => ("802-3-ethernet", name.clone()),
            Saved::Profile(p) => return profile_settings(p),
            Saved::Other(o) => {
                let value = |v: Value<'_>| OwnedValue::try_from(v).unwrap();
                return HashMap::from([(
                    "connection".to_owned(),
                    HashMap::from([
                        ("type".to_owned(), value(Value::from(o.kind.clone()))),
                        ("id".to_owned(), value(Value::from(o.id.clone()))),
                        ("interface-name".to_owned(), value(Value::from(o.interface.clone()))),
                    ]),
                )]);
            }
        };
        let manual = self.0.lock().unwrap().manual.contains(&self.1);
        let mut out = HashMap::from([(
            "connection".to_owned(),
            HashMap::from([
                ("type".to_owned(), value(Value::from(kind))),
                ("id".to_owned(), value(Value::from(id))),
                ("autoconnect".to_owned(), value(Value::from(!manual))),
            ]),
        )]);
        match saved {
            Saved::Wifi(ssid) => {
                out.insert(
                    "802-11-wireless".to_owned(),
                    HashMap::from([(
                        "ssid".to_owned(),
                        value(Value::from(ssid.clone().into_bytes())),
                    )]),
                );
                out.insert(
                    "802-11-wireless-security".to_owned(),
                    HashMap::from([("key-mgmt".to_owned(), value(Value::from("wpa-psk")))]),
                );
            }
            Saved::Wired(_) => {
                out.insert("802-3-ethernet".to_owned(), HashMap::new());
            }
            Saved::Vpn(_) => {
                out.insert(
                    "vpn".to_owned(),
                    HashMap::from([(
                        "service-type".to_owned(),
                        value(Value::from("org.freedesktop.NetworkManager.openvpn")),
                    )]),
                );
            }
            _ => {}
        }
        out
    }
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl SavedIface {
    fn get_settings(&self) -> HashMap<String, HashMap<String, OwnedValue>> {
        let (saved, wake) = {
            let m = self.0.lock().unwrap();
            (m.saved[self.1].clone(), m.wake.get(&self.1).copied())
        };
        let mut out = self.settings(&saved);
        // NetworkManager leaves out a value at its default.
        if let (Some((setting, key)), Some(wake)) = (wake_key(&saved), wake) {
            out.entry(setting.to_owned())
                .or_default()
                .insert(key.to_owned(), OwnedValue::from(wake));
        }
        out
    }

    fn get_secrets(&self, setting: String) -> zbus::fdo::Result<HashMap<String, HashMap<String, OwnedValue>>> {
        let mut m = self.0.lock().unwrap();
        m.secrets_asked += 1;
        if m.refuse_secrets {
            return Err(zbus::fdo::Error::AccessDenied("not authorized".into()));
        }
        let value = |s: String| OwnedValue::try_from(Value::from(s)).unwrap();
        Ok(match m.saved[self.1].clone() {
            Saved::Profile(p) => {
                let key = match p.key_mgmt.as_str() {
                    "wpa-eap" | "ieee8021x" => "password",
                    "none" => "wep-key0",
                    _ => "psk",
                };
                let held = if p.flags == 0 { p.password } else { String::new() };
                let mut out = HashMap::new();
                if !held.is_empty() {
                    out.insert(setting, HashMap::from([(key.to_owned(), value(held))]));
                }
                out
            }
            _ => HashMap::from([(
                setting,
                HashMap::from([("psk".to_owned(), value(m.password.clone()))]),
            )]),
        })
    }

    async fn update(
        &mut self,
        settings: HashMap<String, HashMap<String, OwnedValue>>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        {
            let mut m = self.0.lock().unwrap();
            let auto = settings
                .get("connection")
                .and_then(|c| c.get("autoconnect"))
                .and_then(|v| bool::try_from(v).ok())
                .unwrap_or(true);
            m.manual.retain(|i| *i != self.1);
            if !auto {
                m.manual.push(self.1);
            }
            let wake = wake_key(&m.saved[self.1])
                .and_then(|(setting, key)| settings.get(setting)?.get(key))
                .and_then(|v| u32::try_from(v).ok());
            match wake {
                Some(wake) => m.wake.insert(self.1, wake),
                None => m.wake.remove(&self.1),
            };
            m.updates.push((self.1, settings));
        }
        let _ = Self::updated(&emitter).await;
    }

    #[zbus(signal)]
    async fn updated(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    async fn delete(&mut self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        self.0.lock().unwrap().deleted.push(self.1);
        let _ = Manager::state_changed(&emitter, 70).await;
    }
}

struct Ip4Config;

#[zbus::interface(name = "org.freedesktop.NetworkManager.IP4Config")]
impl Ip4Config {
    #[zbus(property)]
    fn address_data(&self) -> Vec<HashMap<String, OwnedValue>> {
        vec![HashMap::from([
            ("address".to_owned(), OwnedValue::try_from(Value::from("192.168.1.20")).unwrap()),
            ("prefix".to_owned(), OwnedValue::from(24u32)),
        ])]
    }
    #[zbus(property)]
    fn gateway(&self) -> String {
        "192.168.1.1".into()
    }
    #[zbus(property)]
    fn nameserver_data(&self) -> Vec<HashMap<String, OwnedValue>> {
        vec![HashMap::from([(
            "address".to_owned(),
            OwnedValue::try_from(Value::from("192.168.1.1")).unwrap(),
        )])]
    }
}

struct Device(Shared, bool);

#[zbus::interface(name = "org.freedesktop.NetworkManager.Device")]
impl Device {
    #[zbus(property)]
    fn device_type(&self) -> u32 {
        if self.1 { 2 } else { 1 }
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        let m = self.0.lock().unwrap();
        if self.1 { m.wifi_state } else { m.wired_state }
    }

    #[zbus(property)]
    fn ip4_config(&self) -> OwnedObjectPath {
        op(format!("{NM}/IP4Config/1"))
    }

    #[zbus(property)]
    fn interface(&self) -> String {
        if self.1 { "wlan0" } else { "eth0" }.into()
    }

    #[zbus(property)]
    fn hw_address(&self) -> String {
        if self.1 { "aa:bb:cc:dd:ee:02" } else { "aa:bb:cc:dd:ee:01" }.into()
    }

    async fn disconnect(&mut self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        if self.1 {
            let mut m = self.0.lock().unwrap();
            m.current = None;
            m.wifi_state = 30;
            let saved = m.saved.clone();
            m.active
                .retain(|a| !matches!(saved.get(*a), Some(Saved::Wifi(_))));
        };
        let _ = Manager::state_changed(&emitter, 70).await;
    }
}

struct Wireless(Shared);

#[zbus::interface(name = "org.freedesktop.NetworkManager.Device.Wireless")]
impl Wireless {
    #[zbus(property)]
    fn access_points(&self) -> Vec<OwnedObjectPath> {
        let m = self.0.lock().unwrap();
        if !m.wifi_enabled {
            return Vec::new();
        }
        (0..m.aps.len()).map(ap_path).collect()
    }

    #[zbus(property)]
    fn active_access_point(&self) -> OwnedObjectPath {
        self.0
            .lock()
            .unwrap()
            .current
            .map_or_else(|| op("/".into()), ap_path)
    }

    fn request_scan(&mut self, _options: HashMap<String, OwnedValue>) {
        self.0.lock().unwrap().scans += 1;
    }
}

struct AccessPoint(Shared, usize);

#[zbus::interface(name = "org.freedesktop.NetworkManager.AccessPoint")]
impl AccessPoint {
    #[zbus(property)]
    fn ssid(&self) -> Vec<u8> {
        self.0.lock().unwrap().aps[self.1].ssid.clone().into_bytes()
    }
    #[zbus(property)]
    fn strength(&self) -> u8 {
        self.0.lock().unwrap().aps[self.1].strength
    }
    #[zbus(property)]
    fn flags(&self) -> u32 {
        u32::from(self.0.lock().unwrap().aps[self.1].secured)
    }
    #[zbus(property)]
    fn rsn_flags(&self) -> u32 {
        if self.0.lock().unwrap().aps[self.1].secured {
            0x188
        } else {
            0
        }
    }
    #[zbus(property)]
    fn wpa_flags(&self) -> u32 {
        0
    }
}

struct Active(Shared, usize);

impl Active {
    fn saved(&self) -> Option<Saved> {
        self.0.lock().unwrap().saved.get(self.1).cloned()
    }
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.Connection.Active")]
impl Active {
    #[zbus(property)]
    fn state(&self) -> u32 {
        self.0.lock().unwrap().activation.get(&self.1).copied().unwrap_or(2)
    }
    #[zbus(property)]
    fn connection(&self) -> OwnedObjectPath {
        saved_path(self.1)
    }
    #[zbus(property)]
    fn id(&self) -> String {
        match self.saved() {
            Some(Saved::Wifi(n) | Saved::Vpn(n) | Saved::Wired(n)) => n,
            Some(Saved::Profile(p)) => p.id,
            Some(Saved::Other(o)) => o.id,
            None => String::new(),
        }
    }
    #[zbus(property, name = "Type")]
    fn kind(&self) -> String {
        match self.saved() {
            Some(Saved::Wifi(_) | Saved::Profile(_)) => "802-11-wireless".into(),
            Some(Saved::Vpn(_)) => "vpn".into(),
            Some(Saved::Wired(_)) => "802-3-ethernet".into(),
            Some(Saved::Other(o)) => o.kind,
            None => String::new(),
        }
    }
}

/// What a fake VPN tool calls to bring its tunnel up or down, as its own NetworkManager
/// client would: `dbus-send --system … io.isle.Fake.NetworkManager.Tunnel string:id boolean:up`.
struct Fake(Shared);

#[zbus::interface(name = "io.isle.Fake.NetworkManager")]
impl Fake {
    async fn tunnel(
        &self,
        id: String,
        up: bool,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        tunnel(&self.0, server, &id, up).await;
        let _ = Manager::state_changed(&emitter, 70).await;
    }
}

/// Proton's way: up adds a `wireguard` connection on `proton0` and activates it; down
/// deletes every such connection, as a disconnect by hand does.
async fn tunnel(model: &Shared, server: &zbus::ObjectServer, id: &str, up: bool) {
    let added = {
        let mut m = model.lock().unwrap();
        let tunnels: Vec<usize> = (0..m.saved.len())
            .filter(|i| !m.deleted.contains(i))
            .filter(|i| matches!(&m.saved[*i], Saved::Other(o) if o.interface == "proton0"))
            .collect();
        for i in &tunnels {
            m.active.retain(|a| a != i);
            m.deleted.push(*i);
        }
        up.then(|| {
            m.saved.push(Saved::Other(Other {
                id: id.to_owned(),
                kind: "wireguard".into(),
                interface: "proton0".into(),
            }));
            let i = m.saved.len() - 1;
            m.active.push(i);
            i
        })
    };
    if let Some(i) = added {
        let _ = server.at(saved_path(i), SavedIface(model.clone(), i)).await;
        let _ = server.at(active_path(i), Active(model.clone(), i)).await;
    }
}

/// NetworkManager on the bus at an address.
pub struct NetworkManager {
    model: Shared,
    conn: Connection,
}

impl NetworkManager {
    /// Wi-Fi on and joined to the first known network in range, if any; a wire unplugged.
    pub async fn start(address: &str, aps: Vec<Ap>, saved: Vec<Saved>) -> zbus::Result<Self> {
        let current = aps.iter().position(|a| {
            saved
                .iter()
                .any(|s| matches!(s, Saved::Wifi(ssid) if *ssid == a.ssid))
        });
        let active: Vec<usize> = current
            .and_then(|c| {
                saved
                    .iter()
                    .position(|s| matches!(s, Saved::Wifi(ssid) if *ssid == aps[c].ssid))
            })
            .into_iter()
            .collect();
        let model: Shared = Arc::new(Mutex::new(Model {
            wifi_enabled: true,
            wired_state: 20,
            wifi_state: if current.is_some() { 100 } else { 30 },
            aps,
            current,
            saved,
            active,
            scans: 0,
            agent: None,
            password: "password".into(),
            deleted: Vec::new(),
            manual: Vec::new(),
            updates: Vec::new(),
            refuse_secrets: false,
            secrets_asked: 0,
            wake: HashMap::new(),
            activation: HashMap::new(),
            added: Vec::new(),
        }));
        let m = model.lock().unwrap();
        let mut builder = zbus::connection::Builder::address(address)?
            .serve_at(NM, Manager(model.clone()))?
            .serve_at(format!("{NM}/Settings"), Settings(model.clone()))?
            .serve_at(WIRED, Device(model.clone(), false))?
            .serve_at(WIFI, Device(model.clone(), true))?
            .serve_at(WIFI, Wireless(model.clone()))?
            .serve_at(format!("{NM}/AgentManager"), AgentManager(model.clone()))?
            .serve_at(NM, Fake(model.clone()))?
            .serve_at(format!("{NM}/IP4Config/1"), Ip4Config)?;
        for i in 0..m.aps.len() {
            builder = builder.serve_at(ap_path(i), AccessPoint(model.clone(), i))?;
        }
        for i in 0..m.saved.len() {
            builder = builder.serve_at(saved_path(i), SavedIface(model.clone(), i))?;
        }
        for i in &m.active {
            builder = builder.serve_at(active_path(*i), Active(model.clone(), *i))?;
        }
        drop(m);
        let conn = builder
            .name("org.freedesktop.NetworkManager")?
            .build()
            .await?;
        Ok(Self { model, conn })
    }

    /// Whether a secret agent has registered.
    pub fn agent_registered(&self) -> bool {
        self.model.lock().unwrap().agent.is_some()
    }

    /// What secured networks take; `password` until set.
    pub fn set_password(&self, password: &str) {
        self.model.lock().unwrap().password = password.to_owned();
    }

    /// Asks the agent for a setting's secrets in a connection of `settings`, as
    /// NetworkManager does; its reply, or its error's text.
    pub async fn ask_agent(
        &self,
        settings: HashMap<String, HashMap<String, OwnedValue>>,
        setting: &str,
        hints: Vec<String>,
        flags: u32,
    ) -> Result<HashMap<String, HashMap<String, OwnedValue>>, String> {
        let agent = self
            .model
            .lock()
            .unwrap()
            .agent
            .clone()
            .ok_or("no agent")?;
        get_secrets(&self.conn, &agent, settings, setting, hints, flags).await
    }

    /// Announces a change, as NetworkManager's signals do, so readers look again.
    pub async fn changed(&self) -> zbus::Result<()> {
        let iface = self
            .conn
            .object_server()
            .interface::<_, Manager>(NM)
            .await?;
        Manager::state_changed(iface.signal_emitter(), 70).await
    }

    /// Whether saved connection `i` is deleted.
    pub fn deleted(&self, i: usize) -> bool {
        self.model.lock().unwrap().deleted.contains(&i)
    }

    /// The last settings saved connection `i` was updated with.
    pub fn updated(&self, i: usize) -> Option<HashMap<String, HashMap<String, OwnedValue>>> {
        let m = self.model.lock().unwrap();
        m.updates.iter().rev().find(|(at, _)| *at == i).map(|(_, s)| s.clone())
    }

    /// Saved connection `i`'s `wake-on-lan` or `wake-on-wlan`; `0x1`, the default, until set.
    pub fn wake(&self, i: usize) -> u32 {
        self.model.lock().unwrap().wake.get(&i).copied().unwrap_or(0x1)
    }

    /// Sets saved connection `i`'s wake flags as if saved so, without an update.
    pub fn set_wake(&self, i: usize, flags: u32) {
        self.model.lock().unwrap().wake.insert(i, flags);
    }

    /// Connections added through `AddConnection2`: each's index, flags and settings.
    pub fn added(&self) -> Vec<(usize, u32, HashMap<String, HashMap<String, OwnedValue>>)> {
        self.model.lock().unwrap().added.clone()
    }

    /// Updates saved so far, of any connection.
    pub fn updates(&self) -> usize {
        self.model.lock().unwrap().updates.len()
    }

    /// Saves a new connection and announces it, as NetworkManager's `NewConnection` does;
    /// its index.
    pub async fn add(&self, saved: Saved) -> zbus::Result<usize> {
        let i = {
            let mut m = self.model.lock().unwrap();
            m.saved.push(saved);
            m.saved.len() - 1
        };
        let server = self.conn.object_server();
        server.at(saved_path(i), SavedIface(self.model.clone(), i)).await?;
        let settings = server
            .interface::<_, Settings>(format!("{NM}/Settings"))
            .await?;
        Settings::new_connection(settings.signal_emitter(), saved_path(i).as_ref()).await?;
        Ok(i)
    }

    /// Whether `GetSecrets` refuses from now on.
    pub fn refuse_secrets(&self, refuse: bool) {
        self.model.lock().unwrap().refuse_secrets = refuse;
    }

    /// `GetSecrets` calls so far.
    pub fn secrets_asked(&self) -> u32 {
        self.model.lock().unwrap().secrets_asked
    }

    pub fn scans(&self) -> u32 {
        self.model.lock().unwrap().scans
    }

    pub fn current(&self) -> Option<String> {
        let m = self.model.lock().unwrap();
        m.current.map(|c| m.aps[c].ssid.clone())
    }

    pub fn wifi_enabled(&self) -> bool {
        self.model.lock().unwrap().wifi_enabled
    }

    pub fn vpn_active(&self) -> bool {
        let m = self.model.lock().unwrap();
        m.active
            .iter()
            .any(|a| matches!(m.saved.get(*a), Some(Saved::Vpn(_))))
    }

    /// Proton's tunnel up as "ProtonVPN {server}", or gone, as its tool leaves it.
    pub async fn tunnel(&self, server: &str, up: bool) -> zbus::Result<()> {
        tunnel(&self.model, self.conn.object_server(), &format!("ProtonVPN {server}"), up).await;
        self.changed().await
    }

    /// Proton's tunnel dropped: kept, no longer active, as NetworkManager leaves it.
    pub async fn drop_tunnel(&self) -> zbus::Result<()> {
        {
            let mut m = self.model.lock().unwrap();
            let saved = m.saved.clone();
            m.active
                .retain(|a| !matches!(saved.get(*a), Some(Saved::Other(o)) if o.interface == "proton0"));
        }
        self.changed().await
    }

    /// The saved VPN named `name` activated or deactivated outside Isle, as Settings does.
    pub async fn set_vpn(&self, name: &str, up: bool) -> zbus::Result<()> {
        let i = {
            let mut m = self.model.lock().unwrap();
            let i = m
                .saved
                .iter()
                .position(|s| matches!(s, Saved::Vpn(n) if n == name))
                .expect("no such VPN");
            m.active.retain(|a| *a != i);
            if up {
                m.active.push(i);
            }
            i
        };
        if up {
            let server = self.conn.object_server();
            let _ = server.at(active_path(i), Active(self.model.clone(), i)).await;
        }
        self.changed().await
    }

    /// Active connection `i` reports `state`: 1 activating, 2 activated.
    pub async fn set_activation(&self, i: usize, state: u32) -> zbus::Result<()> {
        self.model.lock().unwrap().activation.insert(i, state);
        self.changed().await
    }

    /// The index of the live connection named `id`.
    pub fn index_of(&self, id: &str) -> Option<usize> {
        let m = self.model.lock().unwrap();
        (0..m.saved.len()).rev().find(|i| {
            !m.deleted.contains(i)
                && matches!(&m.saved[*i], Saved::Other(o) if o.id == id)
        })
    }

    /// Proton's kill switch: its `dummy` connection saved and active, or gone.
    pub async fn kill_switch(&self, on: bool) -> zbus::Result<()> {
        if on {
            let i = self
                .add(Saved::Other(Other {
                    id: "pvpn-killswitch".into(),
                    kind: "dummy".into(),
                    interface: "pvpnksintrf0".into(),
                }))
                .await?;
            self.model.lock().unwrap().active.push(i);
            self.conn
                .object_server()
                .at(active_path(i), Active(self.model.clone(), i))
                .await?;
        } else {
            let mut m = self.model.lock().unwrap();
            let gone: Vec<usize> = (0..m.saved.len())
                .filter(|i| matches!(&m.saved[*i], Saved::Other(o) if o.kind == "dummy"))
                .collect();
            for i in gone {
                m.active.retain(|a| *a != i);
                m.deleted.push(i);
            }
        }
        self.changed().await
    }

    pub async fn plug_cable(&self) -> zbus::Result<()> {
        self.model.lock().unwrap().wired_state = 100;
        self.changed().await
    }

    pub async fn unplug_cable(&self) -> zbus::Result<()> {
        self.model.lock().unwrap().wired_state = 20;
        self.changed().await
    }

    /// Wi-Fi joined to the network in range named `ssid`, or to none.
    pub async fn join_wifi(&self, ssid: Option<&str>) -> zbus::Result<()> {
        {
            let mut m = self.model.lock().unwrap();
            m.current = ssid.and_then(|ssid| m.aps.iter().position(|a| a.ssid == ssid));
            m.wifi_state = if m.current.is_some() { 100 } else { 30 };
        }
        self.changed().await
    }

    pub async fn vanish(self) {
        let _ = self.conn.close().await;
    }
}
