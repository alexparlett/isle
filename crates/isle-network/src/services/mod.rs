//! VPN services: a provider's account, places and options beside NetworkManager's own
//! connections, its tunnel's state read from NetworkManager (`platform.md` VPN).

pub mod proton;

use std::{
    collections::BTreeSet,
    sync::{LazyLock, Mutex},
};

use isle_bus::{Error, Publisher};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

/// Where a service connects to.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    /// The fastest server the service picks.
    Fastest,
    /// The fastest server in a country, by its two-letter code.
    Country { code: String, name: String },
    /// The fastest server in a city.
    City {
        name: String,
        code: String,
        country: String,
    },
    /// One server by its name: `CH#12`.
    Server(String),
}

impl Place {
    /// The place as a row names it: "Fastest", "Switzerland", "Zürich, Switzerland".
    pub fn label(&self) -> String {
        match self {
            Place::Fastest => "Fastest".into(),
            Place::Country { name, .. } => name.clone(),
            Place::City { name, country, .. } => format!("{name}, {country}"),
            Place::Server(name) => name.clone(),
        }
    }

    /// The country's code, where the place has one.
    pub fn code(&self) -> Option<&str> {
        match self {
            Place::Country { code, .. } | Place::City { code, .. } => Some(code),
            _ => None,
        }
    }
}

/// A country a service offers, with its cities once asked for.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Country {
    pub code: String,
    pub name: String,
    pub cities: Option<Vec<String>>,
}

/// Who the service is signed in as.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Account {
    /// Not read yet.
    #[default]
    Reading,
    /// The service's tool is not installed.
    Absent,
    SignedOut,
    SignedIn(String),
    /// Signed in on this machine, but the service refused the session.
    Lapsed(String),
}

impl Account {
    pub fn signed_in(&self) -> bool {
        matches!(self, Account::SignedIn(_))
    }
}

/// The server a tunnel reaches, as the service reports it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Server {
    /// `CH#12`.
    pub name: String,
    /// "Zürich, Switzerland", or "Zürich, via Iceland" for Secure Core.
    pub location: String,
    /// Percent.
    pub load: Option<u8>,
    pub protocol: Option<String>,
}

impl Server {
    /// The city or country alone: "Zürich".
    pub fn place(&self) -> &str {
        self.location
            .split(',')
            .next()
            .unwrap_or(&self.location)
            .trim()
    }
}

/// One of the service's options, as its tool lists it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Setting {
    /// The tool's name for it: `kill-switch`.
    pub key: String,
    /// Its value as the tool writes it: `off`, `standard`, `on  [1.1.1.1]`.
    pub value: String,
    /// The values it takes, the tool's words.
    pub values: Vec<String>,
    /// The plan does not include it.
    pub locked: bool,
}

impl Setting {
    /// The value's first word: `on` of `on  [1.1.1.1]`.
    pub fn word(&self) -> &str {
        self.value.split_whitespace().next().unwrap_or("")
    }
}

/// A service's state as Isle shows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Service {
    pub account: Account,
    /// The server while its tunnel is up.
    pub server: Option<Server>,
    pub countries: Vec<Country>,
    pub settings: Vec<Setting>,
    /// The tool's last error line, from a read.
    pub error: Option<String>,
}

/// Every VPN service's state.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Services {
    pub proton: Service,
}

/// What readers want read again, outside the services' own rhythm.
#[derive(Default)]
struct Wants {
    reread: bool,
    cities: BTreeSet<String>,
    signing_in: bool,
}

static WANTS: LazyLock<(Mutex<Wants>, Notify)> = LazyLock::new(Default::default);

/// Reads every service again: after a sign-in in a terminal, say.
pub fn reread() {
    WANTS.0.lock().unwrap().reread = true;
    WANTS.1.notify_one();
}

/// A sign-in is under way in a terminal: the account is read again every few seconds until
/// it is signed in, for a few minutes at most.
pub fn signing_in() {
    WANTS.0.lock().unwrap().signing_in = true;
    WANTS.1.notify_one();
}

/// Reads a country's cities, for a page that shows them.
pub fn want_cities(code: &str) {
    WANTS.0.lock().unwrap().cities.insert(code.to_owned());
    WANTS.1.notify_one();
}

fn take_wants() -> Wants {
    std::mem::take(&mut *WANTS.0.lock().unwrap())
}

/// Follows every service: Proton VPN through its tool, its tunnel through NetworkManager.
pub async fn watch(publisher: Publisher<Services>) -> Result<(), Error> {
    proton::watch(|service| publisher.update(|s| s.proton = service)).await
}
