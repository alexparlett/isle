//! VPN: Proton VPN's places beside NetworkManager's own connections in Control Centre, the
//! island's glyph, the lapsed sign-in's notice and Spotlight's actions (`p20k-vpn.md`).

use isle_bus::Snapshot;
use isle_network::{
    Link, Vpn,
    services::{Account, Place, Services, proton},
};
use isle_search::sources::actions::Action;
use isle_shell::island::{
    grid::TileSize,
    model::Glyph,
    panel::{Module, PanelAction},
    rows::{Choice, Lead, PageRow},
};
use isle_state::{Domain, Loaded, StateDir};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::{
    desktop_notes::Note,
    launch::Launch,
    state::{Isle, State},
    state_writer::Saver,
};

/// How many of Proton's places the page lists as recent.
const RECENT: usize = 3;
/// The countries sub-page.
pub const COUNTRIES: &str = "vpn/countries";

/// The VPN connected last, which the module's switch connects again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Last {
    Proton(Place),
    /// A NetworkManager connection, by its name.
    Connection(String),
}

/// What the VPN module remembers across sessions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub last: Option<Last>,
    /// Proton's places connected to, latest first; Fastest is not one.
    pub recent: Vec<Place>,
}

impl Domain for Memory {
    const NAME: &'static str = "vpn";
    const VERSION: u32 = 1;
}

#[derive(Default)]
pub struct VpnState {
    pub services: Snapshot<Services>,
    pub memory: Memory,
    saver: Option<Saver<Memory>>,
    /// A Proton place being connected, until its connect returns.
    pub connecting: Option<Place>,
    /// The countries sub-page's search.
    pub search: String,
    /// The lapse was said; not again until a sign-in succeeds.
    lapse_noted: bool,
    pub demand: Demand,
}

/// The network the computer is on, as on demand tells them apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Joined {
    Wire,
    WiFi(String),
}

/// On demand's memory: the network last seen and what it connected there.
#[derive(Default)]
pub struct Demand {
    /// `None` until the first network state is seen; then the network, or none.
    seen: Option<Option<Joined>>,
    /// What on demand connected, to disconnect on a trusted network.
    started: Option<Last>,
}

/// How Proton's tunnel stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tunnel {
    Down,
    Connecting,
    Up,
    /// Dropped with the kill switch on: no traffic until it reconnects or is disconnected.
    Blocked,
}

/// A place's short name: "Zürich", "Switzerland", "Fastest".
fn short(place: &Place) -> String {
    match place {
        Place::City { name, .. } | Place::Country { name, .. } => name.clone(),
        other => other.label(),
    }
}

fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

impl Isle {
    pub fn load_vpn(&mut self, runtime: &tokio::runtime::Handle) {
        let dir = StateDir::new(StateDir::default_dir());
        let (memory, loaded) = dir.load::<Memory>();
        if !matches!(loaded, Loaded::Read | Loaded::Missing) {
            warn!(?loaded, "vpn");
        }
        self.services.vpn.memory = memory;
        self.services.vpn.saver = Some(Saver::spawn(runtime, dir));
    }

    fn remember_vpn(&mut self, last: Last) {
        let memory = &mut self.services.vpn.memory;
        if let Last::Proton(place) = &last
            && *place != Place::Fastest
        {
            memory.recent.retain(|p| p != place);
            memory.recent.insert(0, place.clone());
            memory.recent.truncate(RECENT);
        }
        memory.last = Some(last);
        if let Some(saver) = &self.services.vpn.saver {
            saver.save(memory.clone());
        }
    }

    /// The VPN up, remembered as the last used however it was connected: from Settings,
    /// on demand or Proton's own tool as much as from Control Centre or Spotlight.
    pub fn vpn_remember_live(&mut self) {
        let last = &self.services.vpn.memory.last;
        let live = if self.proton_tunnel() == Tunnel::Up {
            if matches!(last, Some(Last::Proton(_))) {
                return;
            }
            // Its server comes with Proton's status, which runs this again.
            let Some(server) = &self.services.vpn.services.state.proton.server else {
                return;
            };
            Last::Proton(Place::Server(server.name.clone()))
        } else {
            let Some(vpn) = self.own_vpns().find(|v| v.link == Link::Connected) else {
                return;
            };
            if matches!(last, Some(Last::Connection(name)) if *name == vpn.name) {
                return;
            }
            Last::Connection(vpn.name.clone())
        };
        self.remember_vpn(live);
    }

    /// Proton's tunnel: the live one where a dropped one is still kept beside it.
    fn proton_vpn(&self) -> Option<&Vpn> {
        let rank = |v: &&Vpn| match v.link {
            Link::Connected => 0,
            Link::Connecting => 1,
            _ => 2,
        };
        self.services
            .network
            .state
            .vpns
            .iter()
            .filter(|v| v.service.as_deref() == Some("proton"))
            .min_by_key(rank)
    }

    /// NetworkManager's own VPN connections, Proton's tunnel not among them.
    fn own_vpns(&self) -> impl Iterator<Item = &Vpn> {
        self.services
            .network
            .state
            .vpns
            .iter()
            .filter(|v| v.service.is_none())
    }

    fn proton_tunnel(&self) -> Tunnel {
        let link = self.proton_vpn().map(|v| v.link);
        match link {
            Some(Link::Connected) => Tunnel::Up,
            Some(Link::Connecting) => Tunnel::Connecting,
            _ if self.services.vpn.connecting.is_some() => Tunnel::Connecting,
            _ if self.services.network.state.kill_switch => Tunnel::Blocked,
            _ => Tunnel::Down,
        }
    }

    /// The Proton place connected to, as the module remembers it.
    fn proton_at(&self) -> Option<&Place> {
        match (&self.services.vpn.memory.last, self.proton_tunnel()) {
            (Some(Last::Proton(place)), Tunnel::Up) => Some(place),
            _ => None,
        }
    }

    fn proton_account(&self) -> &Account {
        &self.services.vpn.services.state.proton.account
    }

    /// Where the service and place are: "Proton, Zürich", or a connection's name.
    fn vpn_where(&self) -> Option<String> {
        if self.proton_tunnel() == Tunnel::Up {
            let server = &self.services.vpn.services.state.proton.server;
            return Some(match server {
                Some(s) => format!("Proton, {}", s.place()),
                None => "Proton".into(),
            });
        }
        self.own_vpns()
            .find(|v| v.link == Link::Connected)
            .map(|v| v.name.clone())
    }

    fn vpn_connecting(&self) -> bool {
        self.proton_tunnel() == Tunnel::Connecting
            || self.own_vpns().any(|v| v.link == Link::Connecting)
    }

    /// The VPN glyph: a VPN connected or connecting, or the kill switch holding.
    pub fn vpn_glyph(&self) -> Option<Glyph> {
        if !self.services.network.available {
            return None;
        }
        let alt = if let Some(at) = self.vpn_where() {
            format!("VPN: {at}")
        } else if self.vpn_connecting() {
            "VPN: connecting".into()
        } else if self.proton_tunnel() == Tunnel::Blocked {
            "VPN: the kill switch is blocking the internet".into()
        } else {
            return None;
        };
        Some(Glyph {
            active: true,
            symbol: "isle-vpn".into(),
            alt,
            ..Default::default()
        })
    }

    /// The module shows while there is a connection, or Proton's tool to sign in to.
    fn vpn_shown(&self) -> bool {
        self.own_vpns().next().is_some()
            || self.proton_vpn().is_some()
            || matches!(
                self.proton_account(),
                Account::SignedIn(_) | Account::Lapsed(_) | Account::SignedOut
            )
    }

    pub fn vpn_module(&self, size: TileSize) -> Option<Module> {
        if !self.vpn_shown() {
            return None;
        }
        let net = &self.services.network;
        let tunnel = self.proton_tunnel();
        let connecting = self.vpn_connecting();
        let state = if !net.available {
            "Not available".to_owned()
        } else if let Some(at) = self.vpn_where() {
            at.replacen(", ", " · ", 1)
        } else if connecting {
            "Connecting…".into()
        } else if tunnel == Tunnel::Blocked {
            "Kill switch on".into()
        } else {
            "Not connected".into()
        };
        let on = self.vpn_where().is_some() || connecting || tunnel == Tunnel::Blocked;
        let page = self.island.panel.as_ref().and_then(|p| p.page.as_deref());
        let (rows, title) = if page == Some(COUNTRIES) {
            (self.countries_rows(), Some("All Countries".to_owned()))
        } else {
            (self.vpn_rows(), None)
        };
        Some(Module {
            id: "vpn".into(),
            size,
            name: "VPN".into(),
            state,
            glyph: "isle-vpn".into(),
            on,
            toggles: net.available,
            page: Some(rows),
            page_title: title,
            pane: "VPN".into(),
            ..Default::default()
        })
    }

    /// Proton's head row: its state, and Sign In… or Reconnect where one is wanted.
    fn proton_head(&self) -> Option<PageRow> {
        let account = self.proton_account();
        let tunnel = self.proton_tunnel();
        let (detail, button) = match account {
            Account::Absent => return None,
            Account::Reading if self.proton_vpn().is_none() => (None, None),
            Account::SignedOut => (Some("Sign in to connect.".to_owned()), Some("Sign In…")),
            Account::Lapsed(_) => (
                Some("Your sign-in has lapsed.".to_owned()),
                Some("Sign In…"),
            ),
            _ => match tunnel {
                Tunnel::Blocked => (
                    Some("Dropped. The internet is blocked.".into()),
                    Some("Reconnect"),
                ),
                Tunnel::Connecting => (
                    Some(match &self.services.vpn.connecting {
                        Some(place) => format!("Connecting to {}…", place.label()),
                        None => "Connecting…".into(),
                    }),
                    None,
                ),
                Tunnel::Up => (
                    Some(match &self.services.vpn.services.state.proton.server {
                        Some(s) => match s.load {
                            Some(load) => {
                                format!("Connected to {}, {} · {load}% load", s.name, s.place())
                            }
                            None => format!("Connected to {}, {}", s.name, s.place()),
                        },
                        None => "Connected".into(),
                    }),
                    None,
                ),
                Tunnel::Down => (
                    Some(match &self.services.vpn.memory.last {
                        Some(Last::Proton(place)) => {
                            format!("Not connected · last used {}", short(place))
                        }
                        _ => "Not connected".into(),
                    }),
                    None,
                ),
            },
        };
        Some(PageRow::Choice(Choice {
            id: "proton".into(),
            label: "Proton VPN".into(),
            lead: Lead::Glyph("shield".into()),
            detail,
            button: button.map(str::to_owned),
            enabled: button.is_some() && self.services.network.available,
            title: true,
            ..Default::default()
        }))
    }

    fn place_row(&self, id: String, place: &Place, lead: Lead, label: String) -> PageRow {
        PageRow::Choice(Choice {
            id,
            label,
            lead,
            checked: self.proton_at() == Some(place),
            busy: self.services.vpn.connecting.as_ref() == Some(place),
            enabled: self.services.network.available,
            ..Default::default()
        })
    }

    fn vpn_rows(&self) -> Vec<PageRow> {
        let mut rows = Vec::new();
        rows.extend(self.proton_head());
        if self.proton_account().signed_in() {
            rows.push(self.place_row(
                "fastest".into(),
                &Place::Fastest,
                Lead::Glyph("lightning".into()),
                "Fastest".into(),
            ));
            let recent = &self.services.vpn.memory.recent;
            if !recent.is_empty() {
                rows.push(PageRow::Heading("Recent".into()));
                for (i, place) in recent.iter().enumerate() {
                    let lead = place
                        .code()
                        .map_or(Lead::None, |c| Lead::Code(c.to_owned()));
                    rows.push(self.place_row(format!("recent:{i}"), place, lead, place.label()));
                }
            }
            rows.push(PageRow::Choice(Choice {
                id: "countries".into(),
                label: "All Countries".into(),
                lead: Lead::Glyph("globe".into()),
                sub_page: true,
                enabled: true,
                ..Default::default()
            }));
        }
        let own: Vec<&Vpn> = self.own_vpns().collect();
        if !own.is_empty() {
            rows.push(PageRow::Heading("Connections".into()));
            rows.extend(own.into_iter().map(|v| {
                PageRow::Choice(Choice {
                    id: v.path.clone(),
                    label: v.name.clone(),
                    detail: Some(v.kind.clone()),
                    lead: Lead::Glyph("isle-vpn".into()),
                    checked: v.link == Link::Connected,
                    busy: v.link == Link::Connecting,
                    enabled: self.services.network.available,
                    ..Default::default()
                })
            }));
        }
        if let Some(error) = self.services.errors.get("vpn") {
            rows.push(PageRow::Status(error.clone()));
        }
        rows
    }

    /// Every country, each folding its fastest server and its cities, narrowed by the search.
    fn countries_rows(&self) -> Vec<PageRow> {
        let search = &self.services.vpn.search;
        let mut rows = vec![PageRow::Search {
            id: "search".into(),
            text: search.clone(),
            placeholder: "Search countries and cities".into(),
        }];
        let query = search.trim().to_lowercase();
        let countries = &self.services.vpn.services.state.proton.countries;
        let mut any = false;
        for country in countries {
            let named = query.is_empty()
                || country.name.to_lowercase().contains(&query)
                || country.code.to_lowercase() == query;
            let cities: Vec<&String> = country
                .cities
                .iter()
                .flatten()
                .filter(|c| named || c.to_lowercase().contains(&query))
                .collect();
            if !named && cities.is_empty() {
                continue;
            }
            any = true;
            let code = country.code.clone();
            let open = !named
                || self
                    .services
                    .expanded
                    .contains(&format!("vpn/country:{code}"));
            let mut inner = Vec::new();
            if named {
                inner.push(self.place_row(
                    format!("in:{code}"),
                    &Place::Country {
                        code: code.clone(),
                        name: country.name.clone(),
                    },
                    Lead::Glyph("lightning".into()),
                    format!("Fastest in {}", country.name),
                ));
            }
            match &country.cities {
                None => inner.push(PageRow::Status("Reading cities…".into())),
                Some(_) => inner.extend(cities.iter().map(|city| {
                    self.place_row(
                        format!("city:{code}:{city}"),
                        &Place::City {
                            name: (*city).clone(),
                            code: code.clone(),
                            country: country.name.clone(),
                        },
                        Lead::Glyph("push-pin".into()),
                        (*city).clone(),
                    )
                })),
            }
            rows.push(PageRow::Group {
                id: format!("country:{code}"),
                label: country.name.clone(),
                lead: Lead::Code(code.clone()),
                note: country.cities.as_ref().map(|c| match c.len() {
                    1 => "1 city".to_owned(),
                    n => format!("{n} cities"),
                }),
                open,
                rows: inner,
            });
        }
        if !any {
            rows.push(PageRow::Status(if query.is_empty() {
                "No countries".into()
            } else {
                format!("No results for “{}”", search.trim())
            }));
        }
        rows
    }

    /// Spotlight's VPN actions: connect the last used or a country, or disconnect.
    pub fn vpn_actions(&self) -> Vec<Action> {
        if !self.vpn_shown() || !self.services.network.available {
            return Vec::new();
        }
        let action = |id: String, title: String, detail: Option<String>, also: &[&str]| Action {
            id,
            title,
            glyph: "isle-vpn",
            also: also.iter().map(|s| (*s).to_owned()).collect(),
            chord: None,
            detail,
        };
        let mut out = Vec::new();
        let tunnel = self.proton_tunnel();
        if let Some(at) = self.vpn_where() {
            let detail = match (tunnel, &self.services.vpn.services.state.proton.server) {
                (Tunnel::Up, Some(s)) => format!("Proton VPN · {}, {}", s.name, s.place()),
                (Tunnel::Up, None) => "Proton VPN".into(),
                _ => at,
            };
            out.push(action(
                "vpn:disconnect".into(),
                "Disconnect VPN".into(),
                Some(detail),
                &["vpn", "proton"],
            ));
        } else if tunnel == Tunnel::Blocked || self.vpn_connecting() {
            out.push(action(
                "vpn:disconnect".into(),
                "Disconnect VPN".into(),
                Some("Proton VPN".into()),
                &["vpn", "proton"],
            ));
        } else if let Some(detail) = self.vpn_last_label() {
            out.push(action(
                "vpn:connect".into(),
                "Connect VPN".into(),
                Some(detail),
                &["vpn", "proton"],
            ));
        }
        if self.proton_account().signed_in() {
            for c in &self.services.vpn.services.state.proton.countries {
                out.push(action(
                    format!("vpn:country:{}", c.code),
                    format!("Connect VPN to {}", c.name),
                    Some("Proton VPN · fastest server there".into()),
                    &["vpn", "proton", &c.code],
                ));
            }
        }
        out
    }

    /// What the switch would connect, as a line names it.
    fn vpn_last_label(&self) -> Option<String> {
        match self.vpn_reconnect()? {
            Last::Proton(place) => Some(format!("Proton VPN · {}", place.label())),
            Last::Connection(name) => Some(name),
        }
    }

    /// What the switch connects: the last used while it can be, else Proton's Fastest, else
    /// the first connection.
    fn vpn_reconnect(&self) -> Option<Last> {
        let signed_in = self.proton_account().signed_in();
        match &self.services.vpn.memory.last {
            Some(Last::Proton(place)) if signed_in => return Some(Last::Proton(place.clone())),
            Some(Last::Connection(name)) if self.own_vpns().any(|v| &v.name == name) => {
                return Some(Last::Connection(name.clone()));
            }
            _ => {}
        }
        if signed_in {
            return Some(Last::Proton(Place::Fastest));
        }
        self.own_vpns()
            .next()
            .map(|v| Last::Connection(v.name.clone()))
    }
}

impl State {
    pub fn vpn_services_changed(&mut self, snapshot: Snapshot<Services>) {
        self.isle.services.vpn.services = snapshot;
        match self.isle.proton_account().clone() {
            Account::Lapsed(_) if !self.isle.services.vpn.lapse_noted => {
                self.isle.services.vpn.lapse_noted = true;
                self.post_desktop(
                    "",
                    "Proton VPN",
                    "Proton VPN needs you to sign in".into(),
                    "Your sign-in has lapsed. Sign in to connect to Proton's servers.".into(),
                    vec![("default", "Sign In…"), ("sign-in", "Sign In…")],
                    Note::VpnSignIn,
                );
            }
            Account::SignedIn(_) => self.isle.services.vpn.lapse_noted = false,
            _ => {}
        }
        self.isle.vpn_remember_live();
        self.isle.services_changed();
    }

    pub fn vpn_action(&mut self, action: PanelAction) {
        match action {
            PanelAction::Toggle(_) => self.vpn_toggle(),
            PanelAction::Expand { row, .. } => {
                let Some(code) = row.strip_prefix("country:") else {
                    return;
                };
                let key = format!("vpn/{row}");
                if !self.isle.services.expanded.remove(&key) {
                    self.isle.services.expanded.insert(key);
                    let unread = self
                        .isle
                        .services
                        .vpn
                        .services
                        .state
                        .proton
                        .countries
                        .iter()
                        .any(|c| c.code == code && c.cities.is_none());
                    if unread {
                        isle_network::services::want_cities(code);
                    }
                }
            }
            PanelAction::Type { row, text, .. } if row == "search" => {
                // A search finds cities too: every country's are read, one at a time.
                if self.isle.services.vpn.search.is_empty() && !text.trim().is_empty() {
                    let proton = &self.isle.services.vpn.services.state.proton;
                    for country in proton.countries.iter().filter(|c| c.cities.is_none()) {
                        isle_network::services::want_cities(&country.code);
                    }
                }
                self.isle.services.vpn.search = text;
            }
            PanelAction::Choose { row, .. } => self.vpn_choose(&row),
            _ => {}
        }
    }

    fn vpn_choose(&mut self, row: &str) {
        let proton = &self.isle.services.vpn.services.state.proton;
        let country = |code: &str| proton.countries.iter().find(|c| c.code == code);
        let place = if row == "fastest" {
            Some(Place::Fastest)
        } else if let Some(i) = row
            .strip_prefix("recent:")
            .and_then(|i| i.parse::<usize>().ok())
        {
            self.isle.services.vpn.memory.recent.get(i).cloned()
        } else if let Some(code) = row.strip_prefix("in:") {
            country(code).map(|c| Place::Country {
                code: c.code.clone(),
                name: c.name.clone(),
            })
        } else if let Some((code, city)) = row.strip_prefix("city:").and_then(|r| r.split_once(':'))
        {
            country(code).map(|c| Place::City {
                name: city.to_owned(),
                code: c.code.clone(),
                country: c.name.clone(),
            })
        } else {
            None
        };
        if let Some(place) = place {
            if self.isle.proton_at() != Some(&place) {
                self.proton_connect(place);
            }
            return;
        }
        if row == "proton" {
            match self.isle.proton_account() {
                Account::SignedOut | Account::Lapsed(_) => self.proton_sign_in(),
                _ if self.isle.proton_tunnel() == Tunnel::Blocked => {
                    let place = match &self.isle.services.vpn.memory.last {
                        Some(Last::Proton(place)) => place.clone(),
                        _ => Place::Fastest,
                    };
                    self.proton_connect(place);
                }
                _ => {}
            }
            return;
        }
        let Some(vpn) = self.isle.own_vpns().find(|v| v.path == row).cloned() else {
            return;
        };
        self.own_vpn_toggle(vpn);
    }

    /// The module's switch: off disconnects what is on; on connects the last used.
    fn vpn_toggle(&mut self) {
        let tunnel = self.isle.proton_tunnel();
        if tunnel != Tunnel::Down {
            self.proton_disconnect();
            return;
        }
        let live = self
            .isle
            .own_vpns()
            .find(|v| matches!(v.link, Link::Connected | Link::Connecting))
            .cloned();
        if let Some(vpn) = live {
            self.own_vpn_toggle(vpn);
            return;
        }
        match self.isle.vpn_reconnect() {
            Some(Last::Proton(place)) => self.proton_connect(place),
            Some(Last::Connection(name)) => {
                let vpn = self.isle.own_vpns().find(|v| v.name == name).cloned();
                if let Some(vpn) = vpn {
                    self.own_vpn_toggle(vpn);
                }
            }
            None => {}
        }
    }

    /// A NetworkManager connection started, or stopped while active.
    fn own_vpn_toggle(&mut self, vpn: Vpn) {
        self.isle.services.errors.remove("vpn");
        let name = vpn.name.clone();
        let command = match vpn.active.clone() {
            Some(active) => Box::pin(async move { isle_network::deactivate(&active).await })
                as std::pin::Pin<Box<dyn Future<Output = Result<(), isle_bus::Error>> + Send>>,
            None => {
                self.isle.remember_vpn(Last::Connection(name.clone()));
                let path = vpn.path.clone();
                Box::pin(async move { isle_network::activate(&path).await })
            }
        };
        self.isle.run_service(command, move |state, result| {
            state
                .isle
                .service_error("vpn", result, &format!("Couldn't connect to {name}"));
        });
    }

    fn proton_connect(&mut self, place: Place) {
        self.isle.services.errors.remove("vpn");
        self.isle.services.vpn.connecting = Some(place.clone());
        self.isle.remember_vpn(Last::Proton(place.clone()));
        let label = place.label();
        self.isle.run_service(
            async move { proton::connect(&place).await.map_err(Into::into) },
            move |state, result| {
                state.isle.services.vpn.connecting = None;
                // A refused session is the head's Sign In…, not an error of its own.
                let result = result.or_else(|e| {
                    if proton::wants_sign_in(&e) {
                        Ok(())
                    } else {
                        Err(e)
                    }
                });
                state
                    .isle
                    .service_error("vpn", result, &format!("Couldn't connect to {label}"));
            },
        );
        self.isle.refresh_island();
    }

    /// On demand, as the network changes: an untrusted Wi-Fi network connects the chosen VPN
    /// unless one is up; a trusted one or a wire disconnects what on demand connected. Only a
    /// change acts, so a VPN ended by hand stays ended until the next.
    pub fn vpn_on_demand(&mut self) {
        let net = &self.isle.services.network;
        if !net.available {
            return;
        }
        let wired = net
            .state
            .wired
            .as_ref()
            .is_some_and(|w| w.link == Link::Connected);
        let wifi = net
            .state
            .wifi
            .as_ref()
            .filter(|w| w.link == Link::Connected)
            .and_then(|w| w.current.as_ref())
            .map(|c| Joined::WiFi(c.ssid.clone()));
        let now = if wired { Some(Joined::Wire) } else { wifi };
        let demand = &mut self.isle.services.vpn.demand;
        if demand.seen.as_ref() == Some(&now) {
            return;
        }
        demand.seen = Some(now.clone());
        let settings = self.isle.settings.vpn.clone();
        let Some(now) = now else { return };
        if !settings.on_demand {
            return;
        }
        let trusted = match &now {
            Joined::Wire => true,
            Joined::WiFi(ssid) => settings.trusted_networks.contains(ssid),
        };
        if trusted {
            match self.isle.services.vpn.demand.started.take() {
                Some(Last::Proton(_)) if self.isle.proton_tunnel() != Tunnel::Down => {
                    self.proton_disconnect()
                }
                Some(Last::Connection(name)) => {
                    let vpn = self
                        .isle
                        .own_vpns()
                        .find(|v| v.name == name && v.active.is_some())
                        .cloned();
                    if let Some(vpn) = vpn {
                        self.own_vpn_toggle(vpn);
                    }
                }
                _ => {}
            }
            return;
        }
        let up = self.isle.proton_tunnel() != Tunnel::Down
            || self
                .isle
                .own_vpns()
                .any(|v| matches!(v.link, Link::Connected | Link::Connecting));
        if up {
            return;
        }
        let chosen = settings.on_demand_vpn.as_str();
        if let Some(name) = chosen.strip_prefix("connection:") {
            let vpn = self.isle.own_vpns().find(|v| v.name == name).cloned();
            if let Some(vpn) = vpn {
                self.isle.services.vpn.demand.started = Some(Last::Connection(vpn.name.clone()));
                self.own_vpn_toggle(vpn);
            }
        } else if self.isle.proton_account().signed_in() {
            let place = match chosen.strip_prefix("proton:") {
                Some(code) if code != "fastest" => {
                    let code = code.to_uppercase();
                    let name = self
                        .isle
                        .services
                        .vpn
                        .services
                        .state
                        .proton
                        .countries
                        .iter()
                        .find(|c| c.code == code)
                        .map_or_else(|| code.clone(), |c| c.name.clone());
                    Place::Country { code, name }
                }
                _ => Place::Fastest,
            };
            self.isle.services.vpn.demand.started = Some(Last::Proton(place.clone()));
            self.proton_connect(place);
        }
    }

    /// On demand turned on or changed: the network is judged again as if just joined.
    pub fn vpn_on_demand_changed(&mut self) {
        self.isle.services.vpn.demand.seen = None;
        self.vpn_on_demand();
    }

    fn proton_disconnect(&mut self) {
        self.isle.services.errors.remove("vpn");
        self.isle.run_service(
            async move { proton::disconnect().await.map_err(Into::into) },
            |state, result| {
                state
                    .isle
                    .service_error("vpn", result, "Couldn't disconnect Proton VPN");
            },
        );
    }

    /// Proton's sign-in in the user's terminal; the account is read again as it goes.
    pub fn proton_sign_in(&mut self) {
        let Some(command) = proton::sign_in_command() else {
            return;
        };
        let line = command
            .iter()
            .map(|c| shell_quote(c))
            .collect::<Vec<_>>()
            .join(" ");
        self.launch(Launch::Command(format!("xdg-terminal-exec {line}")));
        isle_network::services::signing_in();
    }

    /// One of Spotlight's VPN actions.
    pub fn vpn_spotlight(&mut self, id: &str) {
        match id {
            "vpn:connect" | "vpn:disconnect" => self.vpn_toggle(),
            _ => {
                let Some(code) = id.strip_prefix("vpn:country:") else {
                    return;
                };
                let place = self
                    .isle
                    .services
                    .vpn
                    .services
                    .state
                    .proton
                    .countries
                    .iter()
                    .find(|c| c.code == code)
                    .map(|c| Place::Country {
                        code: c.code.clone(),
                        name: c.name.clone(),
                    });
                if let Some(place) = place {
                    self.proton_connect(place);
                }
            }
        }
    }
}
