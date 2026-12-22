//! VPN: each VPN service's places beside NetworkManager's own connections in Control Centre,
//! the island's glyph, a lapsed sign-in's notice and Spotlight's actions (`p20k-vpn.md`).

use std::collections::{BTreeMap, BTreeSet};

use isle_bus::Snapshot;
use isle_network::{
    Link, Vpn,
    services::{Account, PROVIDERS, Place, Provider, Service, Services, provider},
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

/// How many of a service's places the page lists as recent.
const RECENT: usize = 3;
/// A service's countries sub-page is `vpn/{service}:countries`.
const COUNTRIES: &str = ":countries";

/// The VPN connected last, which the module's switch connects again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Last {
    /// A place of a VPN service, by the service's id.
    Service { service: String, place: Place },
    /// A NetworkManager connection, by its name.
    Connection(String),
}

/// What the VPN module remembers across sessions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub last: Option<Last>,
    /// Each service's places connected to, latest first; Fastest is not one.
    pub recent: BTreeMap<String, Vec<Place>>,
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
    /// A service's place being connected, until its connect returns.
    pub connecting: Option<(String, Place)>,
    /// The countries sub-page's search.
    pub search: String,
    /// Services whose lapse was said; not again until a sign-in succeeds.
    lapse_noted: BTreeSet<String>,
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

/// How a service's tunnel stands.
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

static UNREAD: Account = Account::Reading;

/// The service a row of the page is, and the rest of its id: `proton:fastest`.
fn row_service(row: &str) -> Option<(&'static dyn Provider, &str)> {
    let (id, rest) = row.split_once(':')?;
    Some((provider(id)?, rest))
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
        if let Last::Service { service, place } = &last
            && *place != Place::Fastest
        {
            let recent = memory.recent.entry(service.clone()).or_default();
            recent.retain(|p| p != place);
            recent.insert(0, place.clone());
            recent.truncate(RECENT);
        }
        memory.last = Some(last);
        if let Some(saver) = &self.services.vpn.saver {
            saver.save(memory.clone());
        }
    }

    /// The VPN up, remembered as the last used however it was connected: from Settings,
    /// on demand or a service's own tool as much as from Control Centre or Spotlight.
    pub fn vpn_remember_live(&mut self) {
        let last = &self.services.vpn.memory.last;
        let up = PROVIDERS.iter().find(|p| self.tunnel(p.id()) == Tunnel::Up);
        let live = if let Some(p) = up {
            if matches!(last, Some(Last::Service { service, .. }) if service == p.id()) {
                return;
            }
            // Its server comes with the service's status, which runs this again.
            let Some(server) = self.service(p.id()).and_then(|s| s.server.as_ref()) else {
                return;
            };
            Last::Service {
                service: p.id().to_owned(),
                place: Place::Server(server.name.clone()),
            }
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

    fn service(&self, id: &str) -> Option<&Service> {
        self.services.vpn.services.state.get(id)
    }

    fn account(&self, id: &str) -> &Account {
        self.service(id).map_or(&UNREAD, |s| &s.account)
    }

    /// A service's tunnel: the live one where a dropped one is still kept beside it.
    fn service_vpn(&self, id: &str) -> Option<&Vpn> {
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
            .filter(|v| v.service.as_deref() == Some(id))
            .min_by_key(rank)
    }

    /// NetworkManager's own VPN connections, no service's tunnel among them.
    fn own_vpns(&self) -> impl Iterator<Item = &Vpn> {
        self.services
            .network
            .state
            .vpns
            .iter()
            .filter(|v| v.service.is_none())
    }

    fn tunnel(&self, id: &str) -> Tunnel {
        let link = self.service_vpn(id).map(|v| v.link);
        let connecting = self
            .services
            .vpn
            .connecting
            .as_ref()
            .is_some_and(|(s, _)| s == id);
        match link {
            Some(Link::Connected) => Tunnel::Up,
            Some(Link::Connecting) => Tunnel::Connecting,
            _ if connecting => Tunnel::Connecting,
            _ if self.services.network.state.kill_switch.as_deref() == Some(id) => Tunnel::Blocked,
            _ => Tunnel::Down,
        }
    }

    /// The service whose tunnel is up, connecting or holding its kill switch.
    fn live_service(&self) -> Option<&'static dyn Provider> {
        PROVIDERS
            .iter()
            .copied()
            .find(|p| self.tunnel(p.id()) != Tunnel::Down)
    }

    /// The place a service is connected to, as the module remembers it.
    fn service_at(&self, id: &str) -> Option<&Place> {
        match &self.services.vpn.memory.last {
            Some(Last::Service { service, place })
                if service == id && self.tunnel(id) == Tunnel::Up =>
            {
                Some(place)
            }
            _ => None,
        }
    }

    /// Where the service and place are: "Proton, Zürich", or a connection's name.
    fn vpn_where(&self) -> Option<String> {
        for p in PROVIDERS {
            if self.tunnel(p.id()) == Tunnel::Up {
                return Some(match self.service(p.id()).and_then(|s| s.server.as_ref()) {
                    Some(s) => format!("{}, {}", p.short(), s.place()),
                    None => p.short().into(),
                });
            }
        }
        self.own_vpns()
            .find(|v| v.link == Link::Connected)
            .map(|v| v.name.clone())
    }

    fn vpn_connecting(&self) -> bool {
        PROVIDERS
            .iter()
            .any(|p| self.tunnel(p.id()) == Tunnel::Connecting)
            || self.own_vpns().any(|v| v.link == Link::Connecting)
    }

    fn vpn_blocked(&self) -> bool {
        PROVIDERS
            .iter()
            .any(|p| self.tunnel(p.id()) == Tunnel::Blocked)
    }

    /// The VPN glyph: a VPN connected or connecting, or a kill switch holding.
    pub fn vpn_glyph(&self) -> Option<Glyph> {
        if !self.services.network.available {
            return None;
        }
        let alt = if let Some(at) = self.vpn_where() {
            format!("VPN: {at}")
        } else if self.vpn_connecting() {
            "VPN: connecting".into()
        } else if self.vpn_blocked() {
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

    /// Whether a service has a head row: its tunnel is kept, or its tool is there to sign in
    /// to.
    fn service_shown(&self, id: &str) -> bool {
        self.service_vpn(id).is_some()
            || matches!(
                self.account(id),
                Account::SignedIn(_) | Account::Lapsed(_) | Account::SignedOut
            )
    }

    /// The module shows while there is a connection, or a service's tool to sign in to.
    fn vpn_shown(&self) -> bool {
        self.own_vpns().next().is_some() || PROVIDERS.iter().any(|p| self.service_shown(p.id()))
    }

    /// The service whose countries the panel shows.
    fn countries_page(&self) -> Option<&'static dyn Provider> {
        let page = self.island.panel.as_ref()?.page.as_deref()?;
        provider(page.strip_prefix("vpn/")?.strip_suffix(COUNTRIES)?)
    }

    pub fn vpn_module(&self, size: TileSize) -> Option<Module> {
        if !self.vpn_shown() {
            return None;
        }
        let net = &self.services.network;
        let connecting = self.vpn_connecting();
        let blocked = self.vpn_blocked();
        let state = if !net.available {
            "Not available".to_owned()
        } else if let Some(at) = self.vpn_where() {
            at.replacen(", ", " · ", 1)
        } else if connecting {
            "Connecting…".into()
        } else if blocked {
            "Kill switch on".into()
        } else {
            "Not connected".into()
        };
        let on = self.vpn_where().is_some() || connecting || blocked;
        let (rows, title) = match self.countries_page() {
            Some(p) => (self.countries_rows(p), Some("All Countries".to_owned())),
            None => (self.vpn_rows(), None),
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

    /// A service's head row: its state, and Sign In… or Reconnect where one is wanted.
    fn service_head(&self, p: &dyn Provider) -> Option<PageRow> {
        let id = p.id();
        let (detail, button) = match self.account(id) {
            Account::Absent => return None,
            Account::Reading if self.service_vpn(id).is_none() => (None, None),
            Account::SignedOut => (Some("Sign in to connect.".to_owned()), Some("Sign In…")),
            Account::Lapsed(_) => (
                Some("Your sign-in has lapsed.".to_owned()),
                Some("Sign In…"),
            ),
            _ => match self.tunnel(id) {
                Tunnel::Blocked => (
                    Some("Dropped. The internet is blocked.".into()),
                    Some("Reconnect"),
                ),
                Tunnel::Connecting => (
                    Some(match &self.services.vpn.connecting {
                        Some((s, place)) if s == id => format!("Connecting to {}…", place.label()),
                        _ => "Connecting…".into(),
                    }),
                    None,
                ),
                Tunnel::Up => (
                    Some(match self.service(id).and_then(|s| s.server.as_ref()) {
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
                        Some(Last::Service { service, place }) if service == id => {
                            format!("Not connected · last used {}", short(place))
                        }
                        _ => "Not connected".into(),
                    }),
                    None,
                ),
            },
        };
        Some(PageRow::Choice(Choice {
            id: id.into(),
            label: p.name().into(),
            lead: Lead::Glyph("shield".into()),
            detail,
            button: button.map(str::to_owned),
            enabled: button.is_some() && self.services.network.available,
            title: true,
            ..Default::default()
        }))
    }

    /// A place of a service's, its row id `{service}:{row}`.
    fn place_row(
        &self,
        service: &str,
        row: String,
        place: &Place,
        lead: Lead,
        label: String,
    ) -> PageRow {
        let busy =
            matches!(&self.services.vpn.connecting, Some((s, p)) if s == service && p == place);
        PageRow::Choice(Choice {
            id: format!("{service}:{row}"),
            label,
            lead,
            checked: self.service_at(service) == Some(place),
            busy,
            enabled: self.services.network.available,
            ..Default::default()
        })
    }

    fn vpn_rows(&self) -> Vec<PageRow> {
        let mut rows = Vec::new();
        for p in PROVIDERS {
            let id = p.id();
            rows.extend(self.service_head(*p));
            if !self.account(id).signed_in() {
                continue;
            }
            rows.push(self.place_row(
                id,
                "fastest".into(),
                &Place::Fastest,
                Lead::Glyph("lightning".into()),
                "Fastest".into(),
            ));
            let recent = self.services.vpn.memory.recent.get(id);
            if let Some(recent) = recent.filter(|r| !r.is_empty()) {
                rows.push(PageRow::Heading("Recent".into()));
                for (i, place) in recent.iter().enumerate() {
                    let lead = place
                        .code()
                        .map_or(Lead::None, |c| Lead::Code(c.to_owned()));
                    rows.push(self.place_row(
                        id,
                        format!("recent:{i}"),
                        place,
                        lead,
                        place.label(),
                    ));
                }
            }
            rows.push(PageRow::Choice(Choice {
                id: format!("{id}{COUNTRIES}"),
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

    /// A service's every country, each folding its fastest server and its cities, narrowed
    /// by the search.
    fn countries_rows(&self, p: &dyn Provider) -> Vec<PageRow> {
        let id = p.id();
        let search = &self.services.vpn.search;
        let mut rows = vec![PageRow::Search {
            id: "search".into(),
            text: search.clone(),
            placeholder: "Search countries and cities".into(),
        }];
        let query = search.trim().to_lowercase();
        let countries = self.service(id).map_or(&[][..], |s| &s.countries);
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
                    .contains(&format!("vpn/{id}:country:{code}"));
            let mut inner = Vec::new();
            if named {
                inner.push(self.place_row(
                    id,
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
                        id,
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
                id: format!("{id}:country:{code}"),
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
            also: also
                .iter()
                .filter(|s| !s.is_empty())
                .map(|s| (*s).to_owned())
                .collect(),
            chord: None,
            detail,
        };
        let mut out = Vec::new();
        let live = self.live_service();
        let disconnect = |detail: Option<String>, service: &str| {
            action(
                "vpn:disconnect".into(),
                "Disconnect VPN".into(),
                detail,
                &["vpn", service],
            )
        };
        if let Some(at) = self.vpn_where() {
            let detail = match live.filter(|p| self.tunnel(p.id()) == Tunnel::Up) {
                Some(p) => match self.service(p.id()).and_then(|s| s.server.as_ref()) {
                    Some(s) => format!("{} · {}, {}", p.name(), s.name, s.place()),
                    None => p.name().into(),
                },
                None => at,
            };
            out.push(disconnect(Some(detail), live.map_or("", |p| p.id())));
        } else if let Some(p) = live {
            out.push(disconnect(Some(p.name().into()), p.id()));
        } else if self.vpn_connecting() {
            out.push(disconnect(None, ""));
        } else if let Some((detail, service)) = self.vpn_last_label() {
            out.push(action(
                "vpn:connect".into(),
                "Connect VPN".into(),
                Some(detail),
                &["vpn", &service],
            ));
        }
        for p in PROVIDERS {
            let Some(service) = self.service(p.id()).filter(|s| s.account.signed_in()) else {
                continue;
            };
            for c in &service.countries {
                out.push(action(
                    format!("vpn:country:{}:{}", p.id(), c.code),
                    format!("Connect VPN to {}", c.name),
                    Some(format!("{} · fastest server there", p.name())),
                    &["vpn", p.id(), &c.code],
                ));
            }
        }
        out
    }

    /// What the switch would connect as a line names it, and its service's id, if a service's.
    fn vpn_last_label(&self) -> Option<(String, String)> {
        match self.vpn_reconnect()? {
            Last::Service { service, place } => {
                let name = provider(&service).map_or(service.clone(), |p| p.name().to_owned());
                Some((format!("{name} · {}", place.label()), service))
            }
            Last::Connection(name) => Some((name, String::new())),
        }
    }

    /// What the switch connects: the last used while it can be, else the first signed-in
    /// service's Fastest, else the first connection.
    fn vpn_reconnect(&self) -> Option<Last> {
        match &self.services.vpn.memory.last {
            Some(Last::Service { service, place }) if self.account(service).signed_in() => {
                return Some(Last::Service {
                    service: service.clone(),
                    place: place.clone(),
                });
            }
            Some(Last::Connection(name)) if self.own_vpns().any(|v| &v.name == name) => {
                return Some(Last::Connection(name.clone()));
            }
            _ => {}
        }
        if let Some(p) = PROVIDERS.iter().find(|p| self.account(p.id()).signed_in()) {
            return Some(Last::Service {
                service: p.id().to_owned(),
                place: Place::Fastest,
            });
        }
        self.own_vpns()
            .next()
            .map(|v| Last::Connection(v.name.clone()))
    }

    /// What on demand connects, from its setting: `{service}:fastest`, `{service}:{country
    /// code}`, `connection:{name}`, or empty for the first signed-in service's Fastest.
    fn on_demand_vpn(&self, chosen: &str) -> Option<Last> {
        if let Some(name) = chosen.strip_prefix("connection:") {
            return self
                .own_vpns()
                .find(|v| v.name == name)
                .map(|v| Last::Connection(v.name.clone()));
        }
        let (p, code) = match row_service(chosen) {
            Some(found) => found,
            None => (
                *PROVIDERS
                    .iter()
                    .find(|p| self.account(p.id()).signed_in())?,
                "fastest",
            ),
        };
        if !self.account(p.id()).signed_in() {
            return None;
        }
        let place = if code == "fastest" {
            Place::Fastest
        } else {
            let code = code.to_uppercase();
            let name = self
                .service(p.id())
                .and_then(|s| s.countries.iter().find(|c| c.code == code))
                .map_or_else(|| code.clone(), |c| c.name.clone());
            Place::Country { code, name }
        };
        Some(Last::Service {
            service: p.id().to_owned(),
            place,
        })
    }
}

impl State {
    pub fn vpn_services_changed(&mut self, snapshot: Snapshot<Services>) {
        self.isle.services.vpn.services = snapshot;
        for service in self.isle.services.vpn.services.state.all.clone() {
            let Some(p) = service.provider() else {
                continue;
            };
            match service.account {
                Account::Lapsed(_)
                    if self
                        .isle
                        .services
                        .vpn
                        .lapse_noted
                        .insert(service.id.clone()) =>
                {
                    self.post_desktop(
                        "",
                        p.name(),
                        format!("{} needs you to sign in", p.name()),
                        format!(
                            "Your sign-in has lapsed. Sign in to connect to {}'s servers.",
                            p.short()
                        ),
                        vec![("default", "Sign In…"), ("sign-in", "Sign In…")],
                        Note::VpnSignIn(service.id.clone()),
                    );
                }
                Account::SignedIn(_) => {
                    self.isle.services.vpn.lapse_noted.remove(&service.id);
                }
                _ => {}
            }
        }
        self.isle.vpn_remember_live();
        self.isle.services_changed();
    }

    pub fn vpn_action(&mut self, action: PanelAction) {
        match action {
            PanelAction::Toggle(_) => self.vpn_toggle(),
            PanelAction::Expand { row, .. } => {
                let Some((p, code)) = row_service(&row)
                    .and_then(|(p, rest)| Some((p, rest.strip_prefix("country:")?)))
                else {
                    return;
                };
                let key = format!("vpn/{row}");
                if !self.isle.services.expanded.remove(&key) {
                    self.isle.services.expanded.insert(key);
                    let unread = self.isle.service(p.id()).is_some_and(|s| {
                        s.countries
                            .iter()
                            .any(|c| c.code == code && c.cities.is_none())
                    });
                    if unread {
                        isle_network::services::want_cities(p.id(), code);
                    }
                }
            }
            PanelAction::Type { row, text, .. } if row == "search" => {
                // A search finds cities too: every country's are read, one at a time.
                if self.isle.services.vpn.search.is_empty()
                    && !text.trim().is_empty()
                    && let Some(p) = self.isle.countries_page()
                    && let Some(service) = self.isle.service(p.id())
                {
                    for country in service.countries.iter().filter(|c| c.cities.is_none()) {
                        isle_network::services::want_cities(p.id(), &country.code);
                    }
                }
                self.isle.services.vpn.search = text;
            }
            PanelAction::Choose { row, .. } => self.vpn_choose(&row),
            _ => {}
        }
    }

    fn vpn_choose(&mut self, row: &str) {
        if let Some(p) = provider(row) {
            let id = p.id();
            match self.isle.account(id) {
                Account::SignedOut | Account::Lapsed(_) => self.vpn_sign_in(id),
                _ if self.isle.tunnel(id) == Tunnel::Blocked => {
                    let place = match &self.isle.services.vpn.memory.last {
                        Some(Last::Service { service, place }) if service == id => place.clone(),
                        _ => Place::Fastest,
                    };
                    self.service_connect(p, place);
                }
                _ => {}
            }
            return;
        }
        if let Some((p, rest)) = row_service(row) {
            let countries = self.isle.service(p.id()).map_or(&[][..], |s| &s.countries);
            let country = |code: &str| countries.iter().find(|c| c.code == code);
            let place = if rest == "fastest" {
                Some(Place::Fastest)
            } else if let Some(i) = rest
                .strip_prefix("recent:")
                .and_then(|i| i.parse::<usize>().ok())
            {
                self.isle
                    .services
                    .vpn
                    .memory
                    .recent
                    .get(p.id())
                    .and_then(|r| r.get(i))
                    .cloned()
            } else if let Some(code) = rest.strip_prefix("in:") {
                country(code).map(|c| Place::Country {
                    code: c.code.clone(),
                    name: c.name.clone(),
                })
            } else if let Some((code, city)) =
                rest.strip_prefix("city:").and_then(|r| r.split_once(':'))
            {
                country(code).map(|c| Place::City {
                    name: city.to_owned(),
                    code: c.code.clone(),
                    country: c.name.clone(),
                })
            } else {
                None
            };
            if let Some(place) = place
                && self.isle.service_at(p.id()) != Some(&place)
            {
                self.service_connect(p, place);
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
        if let Some(p) = self.isle.live_service() {
            self.service_disconnect(p);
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
        let last = self.isle.vpn_reconnect();
        self.vpn_connect(last);
    }

    fn vpn_connect(&mut self, last: Option<Last>) {
        match last {
            Some(Last::Service { service, place }) => {
                if let Some(p) = provider(&service) {
                    self.service_connect(p, place);
                }
            }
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

    fn service_connect(&mut self, p: &'static dyn Provider, place: Place) {
        let id = p.id().to_owned();
        self.isle.services.errors.remove("vpn");
        self.isle.services.vpn.connecting = Some((id.clone(), place.clone()));
        self.isle.remember_vpn(Last::Service {
            service: id,
            place: place.clone(),
        });
        let label = place.label();
        self.isle.run_service(
            async move { p.connect(&place).await.map_err(Into::into) },
            move |state, result| {
                state.isle.services.vpn.connecting = None;
                // A refused session is the head's Sign In…, not an error of its own.
                let result = result.or_else(|e| if p.wants_sign_in(&e) { Ok(()) } else { Err(e) });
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
                Some(Last::Service { service, .. })
                    if self.isle.tunnel(&service) != Tunnel::Down =>
                {
                    if let Some(p) = provider(&service) {
                        self.service_disconnect(p);
                    }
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
        let up = self.isle.live_service().is_some()
            || self
                .isle
                .own_vpns()
                .any(|v| matches!(v.link, Link::Connected | Link::Connecting));
        if up {
            return;
        }
        let chosen = self.isle.on_demand_vpn(&settings.on_demand_vpn);
        self.isle.services.vpn.demand.started = chosen.clone();
        self.vpn_connect(chosen);
    }

    /// On demand turned on or changed: the network is judged again as if just joined.
    pub fn vpn_on_demand_changed(&mut self) {
        self.isle.services.vpn.demand.seen = None;
        self.vpn_on_demand();
    }

    fn service_disconnect(&mut self, p: &'static dyn Provider) {
        self.isle.services.errors.remove("vpn");
        self.isle.run_service(
            async move { p.disconnect().await.map_err(Into::into) },
            move |state, result| {
                state.isle.service_error(
                    "vpn",
                    result,
                    &format!("Couldn't disconnect {}", p.name()),
                );
            },
        );
    }

    /// A service's sign-in in the user's terminal; its account is read again as it goes.
    pub fn vpn_sign_in(&mut self, service: &str) {
        let Some(command) = provider(service).and_then(|p| p.sign_in_command()) else {
            return;
        };
        let line = command
            .iter()
            .map(|c| shell_quote(c))
            .collect::<Vec<_>>()
            .join(" ");
        self.launch(Launch::Command(format!("xdg-terminal-exec {line}")));
        isle_network::services::signing_in(service);
    }

    /// One of Spotlight's VPN actions.
    pub fn vpn_spotlight(&mut self, id: &str) {
        match id {
            "vpn:connect" | "vpn:disconnect" => self.vpn_toggle(),
            _ => {
                let Some((p, code)) = id.strip_prefix("vpn:country:").and_then(row_service) else {
                    return;
                };
                let place = self.isle.service(p.id()).and_then(|s| {
                    s.countries
                        .iter()
                        .find(|c| c.code == code)
                        .map(|c| Place::Country {
                            code: c.code.clone(),
                            name: c.name.clone(),
                        })
                });
                if let Some(place) = place {
                    self.service_connect(p, place);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_names_its_service() {
        let (p, rest) = row_service("proton:city:CH:Zürich").unwrap();
        assert_eq!(p.id(), "proton");
        assert_eq!(rest, "city:CH:Zürich");
        assert!(row_service("/org/freedesktop/NetworkManager/Settings/0").is_none());
        assert!(row_service("connection:office").is_none());
    }
}
