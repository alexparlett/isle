//! The daemons and compositor state the panes follow, and the changes they ask of them.

use std::collections::BTreeSet;

use freya::prelude::*;
use futures_util::StreamExt;
use isle_bus::{Publisher, Snapshot};
use isle_ipc::{DesktopInfo, DisplayInfo, KeyboardInfo};
use tracing::warn;

/// A Control Centre module as `Island1.Modules` gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Module {
    pub id: String,
    pub name: String,
    pub glyph: String,
    pub sizes: Vec<String>,
}

/// An installed app as the panes list it.
#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon: Option<std::path::PathBuf>,
    /// Launchers list it.
    pub listed: bool,
    /// A library game, by the app id its windows carry.
    pub game: bool,
}

/// An app's remembered permission in a portal table.
#[derive(Clone, Debug, PartialEq)]
pub struct Permission {
    pub table: String,
    pub app: String,
}

/// What a pane follows; each is started the first time a pane asks for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Follow {
    Apps,
    Network,
    /// VPN services: each one's account, places and options.
    Vpn,
    Bluetooth,
    Audio,
    Profiles,
    Power,
    Keychron,
    Tray,
    Displays,
    Keyboards,
    Pointers,
    NotifyApps,
    Modules,
    Permissions,
    NightLight,
    Focus,
    Desktops,
    LoginItems,
    Holds,
    Updates,
    Passwords,
}

/// Something a pane asks a daemon or the compositor to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    SetWifi(bool),
    Scan(String),
    /// A network in range, by its saved connection when it has one.
    Join {
        device: String,
        network: isle_network::Network,
    },
    JoinHidden {
        device: String,
        ssid: String,
        secured: bool,
    },
    Activate(String),
    Deactivate(String),
    Forget(String),
    /// A WireGuard or OpenVPN file made a connection; the outcome lands in `imported`.
    Import(std::path::PathBuf),
    /// A VPN service's sign-in, by its id, in the user's terminal.
    VpnSignIn(String),
    VpnSignOut(String),
    /// One of a VPN service's options, by the tool's names for it and its value.
    VpnSet {
        service: String,
        key: String,
        value: String,
    },
    AutoJoin {
        saved: String,
        on: bool,
    },
    SetBluetooth {
        adapter: String,
        on: bool,
    },
    /// Looking for devices and letting them find this computer, while the pane is shown.
    Discover {
        adapter: String,
        on: bool,
    },
    BtConnect(String),
    BtDisconnect(String),
    BtPair(String),
    BtForget {
        adapter: String,
        device: String,
    },
    BtRename {
        device: String,
        name: String,
    },
    SetDefaultOutput(String),
    SetDefaultInput(String),
    /// A device's level, its balance kept.
    Volume {
        output: bool,
        device: isle_audio::Device,
        value: f32,
    },
    Mute {
        output: bool,
        device: String,
        on: bool,
    },
    Balance {
        device: isle_audio::Device,
        value: f32,
    },
    PlaySound(String),
    Profile(String),
    /// Monitor opened, from a hold's menu.
    ShowMonitor,
    Configure(String),
    Keep(u64),
    Revert(u64),
    Brightness {
        display: String,
        level: f64,
    },
    Redetect,
    Identify,
    ToggleNightLight,
    EditControls,
    /// The widgets dashboard, open in edit mode.
    EditWidgets,
    Revoke(Permission),
    Hostname(String),
    /// The user's tokens file at `path` in the text editor, or with `shipped` a read-only
    /// copy of the shipped tokens; Settings never writes the user's file (B10).
    EditTokens {
        path: String,
        shipped: bool,
    },
    /// Stage Manager on or off for a desktop, by its output and its place from 1.
    SetStage {
        output: String,
        index: u32,
        on: bool,
    },
    /// An app added to Open at Login, or removed.
    OpenAtLogin {
        app: String,
        on: bool,
    },
    /// A background item's switch: an autostart entry, or a user unit.
    LoginItem {
        id: String,
        unit: bool,
        on: bool,
    },
    CheckUpdates,
    /// A run of "system", "isle", or everything waiting with "".
    InstallUpdates(String),
    StopUpdates,
    /// The session dialog's restart, to finish an update.
    RestartForUpdates,
    Passwords(PasswordAct),
}

/// What General › Passwords asks of its sources.
#[derive(Clone, Debug, PartialEq)]
pub enum PasswordAct {
    /// A keyring collection by its path, locked or unlocked.
    Keyring { path: String, lock: bool },
    ProtonLock,
    ProtonUnlock(isle_ui::field::Secret),
    ProtonSignOut,
    /// `pass-cli login` in the user's terminal.
    ProtonSignIn,
}

/// A keyring collection as Passwords lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Collection {
    pub path: String,
    pub label: String,
    pub locked: bool,
    pub items: usize,
}

/// The sources' state, as General › Passwords shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Passwords {
    /// False until the first read.
    pub read: bool,
    /// `None` without a Secret Service.
    pub keyring: Option<Vec<Collection>>,
    pub proton: Option<isle_vault::State>,
    /// Whether Proton Pass is locked because the login keyring is.
    pub proton_by_keyring: bool,
    pub proton_vaults: usize,
    pub proton_items: usize,
    /// Why the last lock code was refused.
    pub refused: Option<String>,
}

/// The last import's outcome: the connection's name, or why the file was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum Imported {
    Added(String),
    Refused(isle_network::import::Refused),
}

/// The followed state, shared by every pane.
#[derive(Clone, Copy)]
pub struct Services {
    pub apps: State<Snapshot<Vec<App>>>,
    pub network: State<Snapshot<isle_network::State>>,
    pub vpn: State<Snapshot<isle_network::services::Services>>,
    pub bluetooth: State<Snapshot<isle_bluetooth::Bluetooth>>,
    pub audio: State<Snapshot<isle_audio::Audio>>,
    pub profiles: State<Snapshot<isle_power::Profiles>>,
    pub power: State<Snapshot<isle_power::Power>>,
    pub keychron: State<Snapshot<Vec<isle_keychron::Peripheral>>>,
    /// The tray's items now, by id and title.
    pub tray: State<Snapshot<Vec<(String, String)>>>,
    pub displays: State<Snapshot<Vec<DisplayInfo>>>,
    pub keyboards: State<Snapshot<Vec<KeyboardInfo>>>,
    pub pointers: State<Snapshot<Vec<String>>>,
    pub notify_apps: State<Snapshot<Vec<(String, String)>>>,
    pub modules: State<Snapshot<Vec<Module>>>,
    pub permissions: State<Snapshot<Vec<Permission>>>,
    pub focus: State<Snapshot<FocusState>>,
    /// Night light's state as `Displays1.NightLight` gives it.
    pub night_light: State<Snapshot<serde_json::Value>>,
    pub desktops: State<Snapshot<Vec<DesktopInfo>>>,
    pub login_items: State<Snapshot<isle_apps::autostart::LoginItems>>,
    /// What keeps the computer awake now.
    pub holds: State<Snapshot<Vec<isle_ipc::Hold>>>,
    /// Software Update's state as `Updates1.Status` gives it.
    pub updates: State<Snapshot<serde_json::Value>>,
    pub passwords: State<Snapshot<Passwords>>,
    /// The display change in force and not yet kept, by its id.
    pub display_change: State<Option<u64>>,
    pub imported: State<Option<Imported>>,
    /// Changes asked for and not yet sent, oldest first.
    pub acts: State<Vec<Act>>,
    started: State<BTreeSet<Follow>>,
    /// Where following runs: the worker and the session bus; none in a test.
    runtime: State<Option<(isle_app::Worker, Option<zbus::Connection>)>>,
}

impl Services {
    /// Followed for real: each source starts when first asked for.
    pub fn live(worker: isle_app::Worker, bus: Option<zbus::Connection>) -> Self {
        Self::new(Some((worker, bus)))
    }

    /// Nothing followed: a test sets the state and reads the acts.
    #[cfg(test)]
    pub fn still() -> Self {
        Self::new(None)
    }

    fn new(runtime: Option<(isle_app::Worker, Option<zbus::Connection>)>) -> Self {
        Self {
            apps: State::create(Snapshot::default()),
            network: State::create(Snapshot::default()),
            vpn: State::create(Snapshot::default()),
            bluetooth: State::create(Snapshot::default()),
            audio: State::create(Snapshot::default()),
            profiles: State::create(Snapshot::default()),
            power: State::create(Snapshot::default()),
            keychron: State::create(Snapshot::default()),
            tray: State::create(Snapshot::default()),
            displays: State::create(Snapshot::default()),
            keyboards: State::create(Snapshot::default()),
            pointers: State::create(Snapshot::default()),
            notify_apps: State::create(Snapshot::default()),
            modules: State::create(Snapshot::default()),
            permissions: State::create(Snapshot::default()),
            focus: State::create(Snapshot::default()),
            night_light: State::create(Snapshot::default()),
            desktops: State::create(Snapshot::default()),
            login_items: State::create(Snapshot::default()),
            holds: State::create(Snapshot::default()),
            updates: State::create(Snapshot::default()),
            passwords: State::create(Snapshot::default()),
            display_change: State::create(None),
            imported: State::create(None),
            acts: State::create(Vec::new()),
            started: State::create(BTreeSet::new()),
            runtime: State::create(runtime),
        }
    }

    pub fn get() -> Self {
        use_consume::<Services>()
    }

    pub fn act(&self, act: Act) {
        let mut acts = self.acts;
        acts.write().push(act);
    }

    /// Starts following `what` if nothing has yet.
    pub fn want(&self, what: Follow) {
        let Some((worker, bus)) = self.runtime.peek().clone() else {
            return;
        };
        if self.started.peek().contains(&what) {
            return;
        }
        let mut started = self.started;
        started.write().insert(what);
        match what {
            Follow::Apps => {
                let (publisher, rx) = isle_bus::snapshot::<Vec<App>>();
                worker.spawn(async move { publisher.publish(scan_apps()) });
                forward(rx, self.apps);
            }
            Follow::Network => system(&worker, self.network, isle_network::watch),
            Follow::Vpn => system(&worker, self.vpn, isle_network::services::watch),
            Follow::Bluetooth => system(&worker, self.bluetooth, isle_bluetooth::watch),
            Follow::Audio => system(&worker, self.audio, isle_audio::watch),
            Follow::Profiles => system(&worker, self.profiles, isle_power::watch_profiles),
            Follow::Power => system(&worker, self.power, isle_power::watch_batteries),
            // The headless tests' machine has its own receivers plugged in.
            Follow::Keychron if std::env::var("ISLE_NO_HIDRAW").as_deref() == Ok("1") => {}
            Follow::Keychron => system(&worker, self.keychron, isle_keychron::watch),
            Follow::Tray => session(&worker, bus, self.tray, tray),
            Follow::Displays => session(&worker, bus, self.displays, displays),
            Follow::Keyboards => session(&worker, bus, self.keyboards, keyboards),
            Follow::Pointers => session(&worker, bus, self.pointers, pointers),
            Follow::NotifyApps => session(&worker, bus, self.notify_apps, notify_apps),
            Follow::Modules => session(&worker, bus, self.modules, modules),
            Follow::Permissions => session(&worker, bus, self.permissions, permissions),
            Follow::NightLight => session(&worker, bus, self.night_light, night_light),
            Follow::Focus => session(&worker, bus, self.focus, focus),
            Follow::Desktops => session(&worker, bus, self.desktops, desktops),
            Follow::Holds => session(&worker, bus, self.holds, holds),
            Follow::Updates => session(&worker, bus, self.updates, updates),
            Follow::Passwords => {
                let (publisher, rx) = isle_bus::snapshot();
                worker.spawn(watch_passwords(bus, publisher));
                forward(rx, self.passwords);
            }
            Follow::LoginItems => {
                let (publisher, rx) = isle_bus::snapshot();
                worker.spawn(watch_login_items(publisher));
                forward(rx, self.login_items);
            }
        }
    }
}

/// Where Passwords' acts go: the watcher that reads the sources again after each.
static PASSWORD_ACTS: std::sync::OnceLock<tokio::sync::mpsc::UnboundedSender<PasswordAct>> =
    std::sync::OnceLock::new();

/// The keyring's collections and Proton Pass read now and after each act; the keyring
/// every few seconds, Proton Pass when the login keyring's lock changes.
async fn watch_passwords(bus: Option<zbus::Connection>, publisher: Publisher<Passwords>) {
    use isle_vault::{SourceId, State as SourceState};
    let (tx, mut acts) = tokio::sync::mpsc::unbounded_channel();
    if PASSWORD_ACTS.set(tx).is_err() {
        return;
    }
    let keyring = match bus {
        Some(bus) => isle_vault::keyring::Keyring::open(bus).await.ok(),
        None => None,
    };
    let mut vault = isle_vault::vault::Vault::new(keyring, isle_vault::proton::ProtonPass::installed());
    let mut now = Passwords { read: true, ..Passwords::default() };
    let mut proton_due = true;
    loop {
        let sources = match vault.keyring() {
            Some(k) => k.service().list().await.ok(),
            None => None,
        };
        let default_locked = sources
            .as_ref()
            .and_then(|s| s.iter().find(|c| c.default).or(s.first()))
            .map(|c| c.locked);
        now.keyring = sources.map(|s| {
            s.into_iter()
                .map(|c| Collection {
                    path: c.path.to_string(),
                    label: c.label,
                    locked: c.locked,
                    items: c.items.len(),
                })
                .collect()
        });
        if (default_locked == Some(true)) != now.proton_by_keyring {
            proton_due = true;
        }
        if proton_due {
            proton_due = false;
            vault.refresh_source(SourceId::ProtonPass, std::time::Instant::now()).await;
            let state = vault.list.state(SourceId::ProtonPass).unwrap_or(SourceState::Absent);
            let entries: Vec<_> = vault
                .list
                .entries()
                .filter(|e| e.id.source == SourceId::ProtonPass)
                .collect();
            let vaults: BTreeSet<&str> = entries.iter().map(|e| e.vault.as_str()).collect();
            now.proton = Some(state);
            now.proton_by_keyring = default_locked == Some(true);
            now.proton_vaults = vaults.len();
            now.proton_items = entries.len();
        }
        publisher.publish(now.clone());
        let act = tokio::select! {
            act = acts.recv() => act,
            () = tokio::time::sleep(std::time::Duration::from_secs(3)) => continue,
        };
        let Some(act) = act else {
            return;
        };
        let proton = vault.proton();
        let done = match act {
            PasswordAct::Keyring { path, lock } => match vault.keyring() {
                Some(k) => match zbus::zvariant::ObjectPath::try_from(path.as_str()) {
                    Ok(path) if lock => k.service().lock(&path).await.map_err(|e| e.to_string()),
                    Ok(path) => k.service().unlock(&path).await.map_err(|e| e.to_string()),
                    Err(e) => Err(e.to_string()),
                },
                None => Ok(()),
            },
            PasswordAct::ProtonLock => proton.lock().await.map_err(|e| e.to_string()),
            PasswordAct::ProtonSignOut => proton.sign_out().await.map_err(|e| e.to_string()),
            PasswordAct::ProtonUnlock(code) => {
                let done = proton.unlock(code.expose()).await;
                now.refused = done.as_ref().err().map(|_| "That lock code isn't right.".to_owned());
                done.map_err(|e| e.to_string())
            }
            PasswordAct::ProtonSignIn => {
                if let Some(command) = proton.sign_in_command() {
                    let started = std::process::Command::new("systemd-run")
                        .args(["--user", "--scope", "--collect", "--quiet", "--", "xdg-terminal-exec"])
                        .args(command)
                        .stdin(std::process::Stdio::null())
                        .spawn();
                    if let Err(e) = started {
                        warn!("no terminal for pass-cli login: {e}");
                    }
                }
                Ok(())
            }
        };
        if let Err(e) = done {
            warn!("passwords: {e}");
        }
        proton_due = true;
    }
}

/// The units switched off in Login Items, listed while their files remain.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct UnitsOff {
    pub units: Vec<String>,
}

impl isle_state::Domain for UnitsOff {
    const NAME: &'static str = "login-items";
    const VERSION: u32 = 1;
}

fn units_off() -> isle_state::StateDir {
    isle_state::StateDir::new(isle_state::StateDir::default_dir())
}

fn read_login_items() -> isle_apps::autostart::LoginItems {
    let places = isle_apps::autostart::Places::session();
    let apps = isle_apps::Index::scan(&isle_apps::Index::data_dirs());
    let (off, _) = units_off().load::<UnitsOff>();
    isle_apps::autostart::login_items(&places, &apps, "Isle", &off.units)
}

/// Login Items read again whenever their folders change, while Settings runs.
async fn watch_login_items(publisher: Publisher<isle_apps::autostart::LoginItems>) {
    use notify::Watcher;
    let places = isle_apps::autostart::Places::session();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if event.is_ok_and(|e| !matches!(e.kind, notify::EventKind::Access(_))) {
            let _ = tx.send(());
        }
    });
    let mut watcher = watcher.ok();
    let watched = places.watched();
    let last = watched.len() - 1;
    for (i, dir) in watched.into_iter().enumerate() {
        // The user's own folders, first and last, are made so the first item added is seen.
        if i == 0 || i == last {
            let _ = std::fs::create_dir_all(&dir);
        }
        if let Some(w) = &mut watcher {
            let _ = w.watch(&dir, notify::RecursiveMode::Recursive);
        }
    }
    loop {
        let items = tokio::task::spawn_blocking(read_login_items)
            .await
            .unwrap_or_default();
        publisher.publish(items);
        if rx.recv().await.is_none() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        while rx.try_recv().is_ok() {}
    }
}

/// A unit enabled or disabled through the user manager, remembered when off.
async fn switch_unit(bus: zbus::Connection, unit: String, on: bool) -> Result<(), String> {
    let err = |e: &dyn std::fmt::Display| e.to_string();
    let dir = units_off();
    let (mut off, _) = dir.load::<UnitsOff>();
    off.units.retain(|u| *u != unit);
    if !on {
        off.units.push(unit.clone());
    }
    dir.save(&off).map_err(|e| err(&e))?;
    let manager = zbus::Proxy::new(
        &bus,
        "org.freedesktop.systemd1",
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
    )
    .await
    .map_err(|e| err(&e))?;
    let files = vec![unit.as_str()];
    let changed = if on {
        manager
            .call_method("EnableUnitFiles", &(files, false, false))
            .await
    } else {
        manager.call_method("DisableUnitFiles", &(files, false)).await
    };
    changed.map_err(|e| err(&e))?;
    manager
        .call_method("Reload", &())
        .await
        .map(|_| ())
        .map_err(|e| err(&e))
}

/// Every app with a desktop entry, A to Z, with its icon.
fn scan_apps() -> Vec<App> {
    let index = isle_apps::Index::scan(&isle_apps::Index::data_dirs());
    let mut icons = isle_apps::icons::Icons::papirus(true);
    let mut apps: Vec<App> = index
        .entries()
        .iter()
        .filter(|e| !e.missing)
        .map(|e| App {
            id: e.id.clone(),
            name: e.name.clone(),
            icon: e.icon.as_deref().and_then(|i| icons.lookup(i, 32)),
            listed: e.listed(),
            game: false,
        })
        .collect();
    let library = isle_games::Library::read(&isle_games::Roots::find());
    for game in library.games() {
        if let isle_games::GameId::Steam(id) = &game.id {
            apps.push(App {
                id: format!("steam_app_{id}"),
                name: game.name.clone(),
                icon: None,
                listed: false,
                game: true,
            });
        }
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

impl Services {
    /// An app's name and icon by its id, as far as the index knows it.
    pub fn app(&self, id: &str) -> Option<App> {
        self.apps.read().state.iter().find(|a| a.id == id).cloned()
    }
}

/// Follows a source while the component is shown.
pub fn use_follow(what: &[Follow]) -> Services {
    let services = Services::get();
    let what = what.to_vec();
    use_hook(move || {
        for w in what {
            services.want(w);
        }
    });
    services
}

/// Copies a snapshot channel into a state the panes read, for as long as the app runs: the
/// pane that first asked may close before the next one reads it.
fn forward<T>(mut rx: tokio::sync::watch::Receiver<Snapshot<T>>, mut into: State<Snapshot<T>>)
where
    T: Clone + PartialEq + Send + Sync + 'static,
{
    spawn_global(async move {
        loop {
            let snapshot = rx.borrow_and_update().clone();
            if *into.peek() != snapshot {
                into.set(snapshot);
            }
            if rx.changed().await.is_err() {
                return;
            }
        }
    });
}

/// A system daemon's service crate watching on the worker.
fn system<T, F, Fut>(worker: &isle_app::Worker, into: State<Snapshot<T>>, watch: F)
where
    T: Clone + Default + PartialEq + Send + Sync + 'static,
    F: Fn(Publisher<T>) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<(), isle_bus::Error>> + Send + 'static,
{
    let (publisher, rx) = isle_bus::snapshot::<T>();
    worker.spawn(async move {
        loop {
            if let Err(err) = watch(publisher.clone()).await {
                warn!("a daemon is not followed: {err}");
            }
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });
    forward(rx, into);
}

type Read<T> = fn(
    zbus::Connection,
    Publisher<T>,
) -> futures_util::future::BoxFuture<'static, zbus::Result<()>>;

/// A compositor source on the session bus, read again on each change.
fn session<T>(
    worker: &isle_app::Worker,
    bus: Option<zbus::Connection>,
    into: State<Snapshot<T>>,
    read: Read<T>,
) where
    T: Clone + Default + PartialEq + Send + Sync + 'static,
{
    let Some(bus) = bus else {
        return;
    };
    let (publisher, rx) = isle_bus::snapshot::<T>();
    worker.spawn(async move {
        loop {
            if let Err(err) = read(bus.clone(), publisher.clone()).await {
                warn!("the compositor's state is not followed: {err}");
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    });
    forward(rx, into);
}

/// Reads with `read`, then again each time `changed` fires.
async fn each_change<T, S, R, Fut>(
    publisher: &Publisher<T>,
    mut changed: S,
    read: R,
) -> zbus::Result<()>
where
    T: Clone + PartialEq,
    S: futures_util::Stream + Unpin,
    R: Fn() -> Fut,
    Fut: std::future::Future<Output = zbus::Result<T>>,
{
    loop {
        publisher.publish(read().await?);
        if changed.next().await.is_none() {
            return Ok(());
        }
    }
}

fn displays(
    bus: zbus::Connection,
    publisher: Publisher<Vec<DisplayInfo>>,
) -> futures_util::future::BoxFuture<'static, zbus::Result<()>> {
    Box::pin(async move {
        let proxy = isle_ipc::displays::DisplaysProxy::new(&bus).await?;
        let changed = proxy.receive_changed().await?;
        each_change(&publisher, changed, || proxy.list()).await
    })
}

fn night_light(
    bus: zbus::Connection,
    publisher: Publisher<serde_json::Value>,
) -> futures_util::future::BoxFuture<'static, zbus::Result<()>> {
    Box::pin(async move {
        let proxy = isle_ipc::displays::DisplaysProxy::new(&bus).await?;
        let changed = proxy.receive_changed().await?;
        each_change(&publisher, changed, || async {
            let json = proxy.night_light().await?;
            Ok(serde_json::from_str(&json).unwrap_or_default())
        })
        .await
    })
}

/// Focus as `Focus1.Status` gives it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FocusState {
    /// The Focus in force, by its name.
    pub active: Option<String>,
    /// The apps Game Mode holds back now, and how: `pause` or `slow-down`.
    pub held_back: Vec<(String, String)>,
    /// Apps on While playing running with no scope of Isle's, so not held back.
    pub outside: Vec<String>,
}

fn focus(
    bus: zbus::Connection,
    publisher: Publisher<FocusState>,
) -> futures_util::future::BoxFuture<'static, zbus::Result<()>> {
    Box::pin(async move {
        let proxy = isle_ipc::focus::FocusProxy::new(&bus).await?;
        let windows = isle_ipc::windows::WindowsProxy::new(&bus).await?;
        // An app opening or quitting moves it in or out of `outside`.
        let changed = futures_util::stream::select(
            proxy.receive_changed().await?.map(|_| ()),
            windows.receive_changed().await?.map(|_| ()),
        );
        each_change(&publisher, changed, || async {
            let status: serde_json::Value =
                serde_json::from_str(&proxy.status().await?).unwrap_or_default();
            let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
            Ok(FocusState {
                active: status["active"].as_str().map(str::to_owned),
                held_back: status["held-back"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|h| (text(&h["app"]), text(&h["how"])))
                    .collect(),
                outside: status["outside"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(text)
                    .collect(),
            })
        })
        .await
    })
}

fn holds(
    bus: zbus::Connection,
    publisher: Publisher<Vec<isle_ipc::Hold>>,
) -> futures_util::future::BoxFuture<'static, zbus::Result<()>> {
    Box::pin(async move {
        let proxy = isle_ipc::session::SessionProxy::new(&bus).await?;
        let changed = proxy.receive_holds_changed().await?;
        each_change(&publisher, changed, || proxy.holds()).await
    })
}

fn updates(
    bus: zbus::Connection,
    publisher: Publisher<serde_json::Value>,
) -> futures_util::future::BoxFuture<'static, zbus::Result<()>> {
    Box::pin(async move {
        let proxy = isle_ipc::updates::UpdatesProxy::new(&bus).await?;
        let changed = proxy.receive_changed().await?;
        each_change(&publisher, changed, || async {
            Ok(serde_json::from_str(&proxy.status().await?).unwrap_or_default())
        })
        .await
    })
}

fn desktops(
    bus: zbus::Connection,
    publisher: Publisher<Vec<DesktopInfo>>,
) -> futures_util::future::BoxFuture<'static, zbus::Result<()>> {
    Box::pin(async move {
        let proxy = isle_ipc::desktops::DesktopsProxy::new(&bus).await?;
        let changed = proxy.receive_changed().await?;
        each_change(&publisher, changed, || proxy.list()).await
    })
}

fn keyboards(
    bus: zbus::Connection,
    publisher: Publisher<Vec<KeyboardInfo>>,
) -> futures_util::future::BoxFuture<'static, zbus::Result<()>> {
    Box::pin(async move {
        let proxy = isle_ipc::keyboard::KeyboardProxy::new(&bus).await?;
        let changed = proxy.receive_changed().await?;
        each_change(&publisher, changed, || proxy.list()).await
    })
}

fn pointers(
    bus: zbus::Connection,
    publisher: Publisher<Vec<String>>,
) -> futures_util::future::BoxFuture<'static, zbus::Result<()>> {
    Box::pin(async move {
        let proxy = isle_ipc::keyboard::KeyboardProxy::new(&bus).await?;
        let changed = proxy.receive_changed().await?;
        each_change(&publisher, changed, || proxy.pointers()).await
    })
}

fn tray(
    bus: zbus::Connection,
    publisher: Publisher<Vec<(String, String)>>,
) -> futures_util::future::BoxFuture<'static, zbus::Result<()>> {
    Box::pin(async move {
        let proxy = isle_ipc::services::ServicesProxy::new(&bus).await?;
        loop {
            let status: serde_json::Value =
                serde_json::from_str(&proxy.status().await?).unwrap_or_default();
            let items = status["tray"]["state"]["items"]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .map(|i| {
                            (
                                i["id"].as_str().unwrap_or_default().to_owned(),
                                i["title"].as_str().unwrap_or_default().to_owned(),
                            )
                        })
                        .filter(|(id, _)| !id.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            publisher.publish(items);
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        }
    })
}

fn notify_apps(
    bus: zbus::Connection,
    publisher: Publisher<Vec<(String, String)>>,
) -> futures_util::future::BoxFuture<'static, zbus::Result<()>> {
    Box::pin(async move {
        let proxy = isle_ipc::notifications::NotificationsProxy::new(&bus).await?;
        let changed = proxy.receive_changed().await?;
        each_change(&publisher, changed, || proxy.apps()).await
    })
}

fn modules(
    bus: zbus::Connection,
    publisher: Publisher<Vec<Module>>,
) -> futures_util::future::BoxFuture<'static, zbus::Result<()>> {
    Box::pin(async move {
        let proxy = isle_ipc::island::IslandProxy::new(&bus).await?;
        let list = proxy.modules().await?;
        publisher.publish(
            list.into_iter()
                .map(|(id, name, glyph, _, sizes, _)| Module {
                    id,
                    name,
                    glyph,
                    sizes,
                })
                .collect(),
        );
        std::future::pending().await
    })
}

const PERMISSIONS: &str = "org.freedesktop.impl.portal.PermissionStore";
const PERMISSIONS_PATH: &str = "/org/freedesktop/impl/portal/PermissionStore";
const TABLES: [&str; 2] = ["screencast", "screenshot"];

fn permissions(
    bus: zbus::Connection,
    publisher: Publisher<Vec<Permission>>,
) -> futures_util::future::BoxFuture<'static, zbus::Result<()>> {
    Box::pin(async move {
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(PERMISSIONS)?
            .member("Changed")?
            .build();
        let changed = zbus::MessageStream::for_match_rule(rule, &bus, None).await?;
        each_change(&publisher, changed, || read_permissions(&bus)).await
    })
}

async fn read_permissions(bus: &zbus::Connection) -> zbus::Result<Vec<Permission>> {
    let mut all = BTreeSet::new();
    for table in TABLES {
        let ids: Vec<String> = match bus
            .call_method(
                Some(PERMISSIONS),
                PERMISSIONS_PATH,
                Some(PERMISSIONS),
                "List",
                &(table,),
            )
            .await
        {
            Ok(reply) => reply.body().deserialize()?,
            Err(_) => continue,
        };
        for id in ids {
            let (apps, _): (
                std::collections::HashMap<String, Vec<String>>,
                zvariant::OwnedValue,
            ) = bus
                .call_method(
                    Some(PERMISSIONS),
                    PERMISSIONS_PATH,
                    Some(PERMISSIONS),
                    "Lookup",
                    &(table, id.as_str()),
                )
                .await?
                .body()
                .deserialize()?;
            for (app, grants) in apps {
                if grants.iter().any(|g| g == "yes") && !app.is_empty() {
                    all.insert((table.to_owned(), app));
                }
            }
        }
    }
    Ok(all
        .into_iter()
        .map(|(table, app)| Permission { table, app })
        .collect())
}

/// Carries out an act on the worker; a display change answers with its id.
pub async fn run(bus: Option<zbus::Connection>, act: Act) -> Result<Option<u64>, String> {
    if let Act::Configure(changes) = &act {
        let bus = bus.ok_or_else(|| "not on the bus".to_owned())?;
        let proxy = isle_ipc::displays::DisplaysProxy::new(&bus)
            .await
            .map_err(|e| e.to_string())?;
        return proxy
            .configure(changes)
            .await
            .map(Some)
            .map_err(|e| e.to_string());
    }
    act_on(bus, act).await.map(|()| None)
}

/// The desktop id of the app that opens plain text, as `xdg-mime` has it.
async fn text_editor() -> Option<String> {
    let out = tokio::process::Command::new("xdg-mime")
        .args(["query", "default", "text/plain"])
        .output()
        .await
        .ok()?;
    let id = String::from_utf8(out.stdout).ok()?;
    let id = id.trim().trim_end_matches(".desktop");
    (!id.is_empty()).then(|| id.to_owned())
}

/// The shipped tokens written read-only under the cache, to read beside the user's own file.
fn shipped_copy() -> std::io::Result<String> {
    use std::os::unix::fs::PermissionsExt;
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))
        .ok_or_else(|| std::io::Error::other("no home folder"))?
        .join("isle");
    std::fs::create_dir_all(&cache)?;
    let path = cache.join("tokens-shipped.kdl");
    if path.exists() {
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))?;
    }
    let text = format!(
        "// The tokens Isle ships, for reading: a change here does nothing. A token copied into\n\
         // ~/.config/isle/tokens.kdl and changed there replaces this value.\n\n{}",
        isle_tokens::SHIPPED
    );
    std::fs::write(&path, text)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444))?;
    Ok(path.display().to_string())
}

async fn act_on(bus: Option<zbus::Connection>, act: Act) -> Result<(), String> {
    use isle_audio::Target;
    let err = |e: &dyn std::fmt::Display| e.to_string();
    let session = || bus.clone().ok_or_else(|| "not on the bus".to_owned());
    match act {
        Act::SetWifi(on) => isle_network::set_wifi(on).await.map_err(|e| err(&e)),
        Act::Scan(device) => isle_network::scan(&device).await.map_err(|e| err(&e)),
        Act::Join { device, network } => isle_network::join(&device, &network)
            .await
            .map_err(|e| err(&e)),
        Act::JoinHidden {
            device,
            ssid,
            secured,
        } => isle_network::join_hidden(&device, &ssid, secured)
            .await
            .map_err(|e| err(&e)),
        Act::Activate(saved) => isle_network::activate(&saved).await.map_err(|e| err(&e)),
        Act::Deactivate(active) => isle_network::deactivate(&active).await.map_err(|e| err(&e)),
        Act::Forget(saved) => isle_network::forget(&saved).await.map_err(|e| err(&e)),
        Act::Import(file) => isle_network::import::import(&file)
            .await
            .map(drop)
            .map_err(|e| e.to_string()),
        Act::VpnSignIn(service) => {
            let p = isle_network::services::provider(&service).ok_or("No such VPN service")?;
            let command = p
                .sign_in_command()
                .ok_or_else(|| format!("{} isn't installed", p.name()))?;
            tokio::process::Command::new("xdg-terminal-exec")
                .args(command)
                .spawn()
                .map_err(|e| err(&e))?;
            isle_network::services::signing_in(&service);
            Ok(())
        }
        Act::VpnSignOut(service) => match isle_network::services::provider(&service) {
            Some(p) => p.sign_out().await,
            None => Err("No such VPN service".into()),
        },
        Act::VpnSet { service, key, value } => match isle_network::services::provider(&service) {
            Some(p) => p.set(&key, &value).await,
            None => Err("No such VPN service".into()),
        },
        Act::AutoJoin { saved, on } => isle_network::set_auto_join(&saved, on)
            .await
            .map_err(|e| err(&e)),
        Act::SetBluetooth { adapter, on } => isle_bluetooth::set_powered(&adapter, on)
            .await
            .map_err(|e| err(&e)),
        Act::Discover { adapter, on } => {
            let _ = isle_bluetooth::set_discoverable(&adapter, on).await;
            if on {
                isle_bluetooth::start_discovery(&adapter).await
            } else {
                isle_bluetooth::stop_discovery(&adapter).await
            }
            .map_err(|e| err(&e))
        }
        Act::BtConnect(device) => isle_bluetooth::connect(&device).await.map_err(|e| err(&e)),
        Act::BtDisconnect(device) => isle_bluetooth::disconnect(&device)
            .await
            .map_err(|e| err(&e)),
        Act::BtPair(device) => isle_bluetooth::pair(&device).await.map_err(|e| err(&e)),
        Act::BtForget { adapter, device } => isle_bluetooth::forget(&adapter, &device)
            .await
            .map_err(|e| err(&e)),
        Act::BtRename { device, name } => isle_bluetooth::rename(&device, &name)
            .await
            .map_err(|e| err(&e)),
        Act::SetDefaultOutput(name) => isle_audio::set_default_output(name)
            .await
            .map_err(|e| err(&e)),
        Act::SetDefaultInput(name) => isle_audio::set_default_input(name)
            .await
            .map_err(|e| err(&e)),
        Act::Volume {
            output,
            mut device,
            value,
        } => {
            device.volume = value;
            let balance = device.balance;
            isle_audio::set_balance(&device, output, balance)
                .await
                .map_err(|e| err(&e))
        }
        Act::Mute { output, device, on } => {
            let target = if output {
                Target::Output(device)
            } else {
                Target::Input(device)
            };
            isle_audio::set_mute(target, on).await.map_err(|e| err(&e))
        }
        Act::Balance { device, value } => isle_audio::set_balance(&device, true, value)
            .await
            .map_err(|e| err(&e)),
        Act::PlaySound(name) => match isle_audio::sounds::lookup(&name, "freedesktop") {
            Some(path) => isle_audio::sounds::play(&path).await.map_err(|e| err(&e)),
            None => Err(format!("no sound is called {name}")),
        },
        Act::Profile(profile) => isle_power::set_profile(&profile).await.map_err(|e| err(&e)),
        Act::ShowMonitor => isle_ipc::windows::WindowsProxy::new(&session()?)
            .await
            .map_err(|e| err(&e))?
            .launch("io.github.alexparlett.Isle.Monitor", "", &[])
            .await
            .map(|_| ())
            .map_err(|e| err(&e)),
        Act::Configure(_) => Ok(()),
        Act::Keep(id) => {
            let proxy = isle_ipc::displays::DisplaysProxy::new(&session()?)
                .await
                .map_err(|e| err(&e))?;
            proxy.keep(id).await.map(|_| ()).map_err(|e| err(&e))
        }
        Act::Revert(id) => {
            let proxy = isle_ipc::displays::DisplaysProxy::new(&session()?)
                .await
                .map_err(|e| err(&e))?;
            proxy.revert(id).await.map(|_| ()).map_err(|e| err(&e))
        }
        Act::Brightness { display, level } => {
            let proxy = isle_ipc::displays::DisplaysProxy::new(&session()?)
                .await
                .map_err(|e| err(&e))?;
            proxy
                .set_brightness(&display, level)
                .await
                .map(|_| ())
                .map_err(|e| err(&e))
        }
        Act::Redetect => {
            let proxy = isle_ipc::displays::DisplaysProxy::new(&session()?)
                .await
                .map_err(|e| err(&e))?;
            proxy.redetect().await.map_err(|e| err(&e))
        }
        Act::Identify => {
            let proxy = isle_ipc::displays::DisplaysProxy::new(&session()?)
                .await
                .map_err(|e| err(&e))?;
            proxy.identify().await.map_err(|e| err(&e))
        }
        Act::ToggleNightLight => {
            let proxy = isle_ipc::displays::DisplaysProxy::new(&session()?)
                .await
                .map_err(|e| err(&e))?;
            proxy
                .toggle_night_light()
                .await
                .map(|_| ())
                .map_err(|e| err(&e))
        }
        Act::EditWidgets => {
            let proxy = isle_ipc::shell::ShellProxy::new(&session()?)
                .await
                .map_err(|e| err(&e))?;
            proxy.widgets("edit").await.map(|_| ()).map_err(|e| err(&e))
        }
        Act::EditControls => {
            let proxy = isle_ipc::island::IslandProxy::new(&session()?)
                .await
                .map_err(|e| err(&e))?;
            proxy.edit_controls().await.map_err(|e| err(&e))
        }
        Act::Revoke(Permission { table, app }) => {
            let bus = session()?;
            let ids: Vec<String> = bus
                .call_method(
                    Some(PERMISSIONS),
                    PERMISSIONS_PATH,
                    Some(PERMISSIONS),
                    "List",
                    &(table.as_str(),),
                )
                .await
                .map_err(|e| err(&e))?
                .body()
                .deserialize()
                .map_err(|e| err(&e))?;
            for id in ids {
                let _ = bus
                    .call_method(
                        Some(PERMISSIONS),
                        PERMISSIONS_PATH,
                        Some(PERMISSIONS),
                        "DeletePermission",
                        &(table.as_str(), id.as_str(), app.as_str()),
                    )
                    .await;
            }
            Ok(())
        }
        Act::EditTokens { path, shipped } => {
            let path = if shipped {
                shipped_copy().map_err(|e| err(&e))?
            } else {
                path
            };
            let windows = isle_ipc::windows::WindowsProxy::new(&session()?)
                .await
                .map_err(|e| err(&e))?;
            let uri = format!("file://{}", path.replace('%', "%25").replace(' ', "%20"));
            let launched = match text_editor().await {
                Some(app) => windows
                    .launch(&app, "", &[uri.as_str()])
                    .await
                    .map_err(|e| err(&e))?,
                None => false,
            };
            if launched {
                Ok(())
            } else {
                windows.open(&path).await.map(|_| ()).map_err(|e| err(&e))
            }
        }
        Act::SetStage { output, index, on } => {
            isle_ipc::desktops::DesktopsProxy::new(&session()?)
                .await
                .map_err(|e| err(&e))?
                .set_stage(&output, index, on)
                .await
                .map(|_| ())
                .map_err(|e| err(&e))
        }
        Act::OpenAtLogin { app, on } => tokio::task::spawn_blocking(move || {
            let places = isle_apps::autostart::Places::session();
            if on {
                let apps = isle_apps::Index::scan(&isle_apps::Index::data_dirs());
                let entry = apps.get(&app).ok_or_else(|| format!("no app {app}"))?;
                isle_apps::autostart::add(&places, entry).map_err(|e| e.to_string())
            } else {
                isle_apps::autostart::remove(&places, &app).map_err(|e| e.to_string())
            }
        })
        .await
        .map_err(|e| err(&e))?,
        Act::LoginItem { id, unit: false, on } => tokio::task::spawn_blocking(move || {
            let places = isle_apps::autostart::Places::session();
            isle_apps::autostart::set_on(&places, &id, on).map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| err(&e))?,
        Act::LoginItem { id, unit: true, on } => switch_unit(session()?, id, on).await,
        Act::CheckUpdates | Act::InstallUpdates(_) | Act::StopUpdates | Act::RestartForUpdates => {
            let proxy = isle_ipc::updates::UpdatesProxy::new(&session()?)
                .await
                .map_err(|e| err(&e))?;
            let why = match act {
                Act::CheckUpdates => proxy.check().await.map(|()| String::new()),
                Act::InstallUpdates(part) => proxy.install(&part).await,
                Act::StopUpdates => proxy.stop().await,
                _ => proxy.restart().await.map(|()| String::new()),
            }
            .map_err(|e| err(&e))?;
            if why.is_empty() { Ok(()) } else { Err(why) }
        }
        Act::Passwords(act) => {
            if let Some(acts) = PASSWORD_ACTS.get() {
                let _ = acts.send(act);
            }
            Ok(())
        }
        Act::Hostname(name) => {
            let system = zbus::Connection::system().await.map_err(|e| err(&e))?;
            system
                .call_method(
                    Some("org.freedesktop.hostname1"),
                    "/org/freedesktop/hostname1",
                    Some("org.freedesktop.hostname1"),
                    "SetStaticHostname",
                    &(name.as_str(), true),
                )
                .await
                .map(|_| ())
                .map_err(|e| err(&e))
        }
    }
}
