//! VPN services: a provider's account, places and options beside NetworkManager's own
//! connections, its tunnel's state read from NetworkManager (`platform.md` VPN).

pub mod proton;

use std::{
    collections::BTreeSet,
    pin::Pin,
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

/// One of the service's options, as its tool lists it and Isle says it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Setting {
    /// The tool's name for it: `kill-switch`.
    pub key: String,
    pub label: String,
    /// Its sentence, where it needs one.
    pub help: Option<String>,
    /// Its value as the tool writes it: `off`, `standard`, `on  [1.1.1.1]`.
    pub value: String,
    /// The values it takes, the tool's words.
    pub values: Vec<String>,
    /// How each of `values` is said: "Off", "Malware".
    pub labels: Vec<String>,
    /// The plan does not include it.
    pub locked: bool,
    /// Shown as written, with no control: a value only the tool itself sets.
    pub shown: Option<String>,
}

impl Setting {
    /// The value's first word: `on` of `on  [1.1.1.1]`.
    pub fn word(&self) -> &str {
        self.value.split_whitespace().next().unwrap_or("")
    }
}

/// One of a provider's options as Isle shows it.
pub struct OptionDef {
    /// The tool's name for it.
    pub key: &'static str,
    pub label: &'static str,
    pub help: Option<&'static str>,
    /// Its values, the tool's word and how Isle says it; two with `off` first are a switch.
    pub values: &'static [(&'static str, &'static str)],
    /// Words that find it in Settings' search; none leaves it out of the search.
    pub keywords: Option<&'static [&'static str]>,
}

pub(crate) const OFF_ON: &[(&str, &str)] = &[("off", "Off"), ("on", "On")];

/// A setting as `defs` say it, in their order; an option they don't list is an off and on
/// switch named from its key.
pub fn setting(defs: &[OptionDef], key: &str, value: &str, locked: bool) -> Setting {
    let def = defs.iter().find(|d| d.key == key);
    let label = def.map_or_else(
        || {
            let words = key.replace('-', " ");
            let mut chars = words.chars();
            chars
                .next()
                .map(|c| c.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        },
        |d| d.label.to_owned(),
    );
    let values = def.map_or(OFF_ON, |d| d.values);
    Setting {
        key: key.to_owned(),
        label,
        help: def.and_then(|d| d.help).map(str::to_owned),
        value: value.to_owned(),
        values: values.iter().map(|(w, _)| (*w).to_owned()).collect(),
        labels: values.iter().map(|(_, l)| (*l).to_owned()).collect(),
        locked,
        shown: None,
    }
}

/// Settings in the order `defs` list them; others follow as the tool gave them.
pub fn in_order(defs: &[OptionDef], settings: &mut [Setting]) {
    settings.sort_by_key(|s| defs.iter().position(|d| d.key == s.key).unwrap_or(usize::MAX));
}

/// A service's state as Isle shows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Service {
    /// Its provider's id: `proton`.
    pub id: String,
    pub account: Account,
    /// The server while its tunnel is up.
    pub server: Option<Server>,
    pub countries: Vec<Country>,
    pub settings: Vec<Setting>,
    /// The tool's last error line, from a read.
    pub error: Option<String>,
}

impl Service {
    pub fn provider(&self) -> Option<&'static dyn Provider> {
        provider(&self.id)
    }
}

/// Every VPN service's state, in the order of `PROVIDERS`, each once it is first read.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Services {
    pub all: Vec<Service>,
}

impl Services {
    pub fn get(&self, id: &str) -> Option<&Service> {
        self.all.iter().find(|s| s.id == id)
    }
}

/// A provider's command as it runs: its error line if it failed.
pub type Done<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

/// A VPN service Isle drives through its own tool, its tunnel read from NetworkManager
/// (B220). Each is listed in `PROVIDERS`.
pub trait Provider: Sync {
    /// Its id in rows, settings and memory: `proton`.
    fn id(&self) -> &'static str;
    /// Its name on a card, a notice or an action: "Proton VPN".
    fn name(&self) -> &'static str;
    /// Its name before a place: "Proton, Zürich".
    fn short(&self) -> &'static str;
    /// Words that find its card in Settings' search.
    fn keywords(&self) -> &'static [&'static str];
    /// Its options as Isle shows them, in the order its card lists them.
    fn options(&self) -> &'static [OptionDef];
    /// Whether NetworkManager's connection `id` on device `interface` is its tunnel.
    fn is_tunnel(&self, id: &str, interface: &str) -> bool;
    /// Whether NetworkManager's dummy connection `id` is its kill switch.
    fn is_kill_switch(&self, id: &str) -> bool;
    /// Whether the tool's error means the service no longer accepts the session.
    fn wants_sign_in(&self, error: &str) -> bool;
    /// What a terminal runs to sign in; none while its tool is not installed.
    fn sign_in_command(&self) -> Option<Vec<String>>;
    fn connect<'a>(&'a self, place: &'a Place) -> Done<'a>;
    fn disconnect(&self) -> Done<'_>;
    fn sign_out(&self) -> Done<'_>;
    /// Sets one of its options to one of its values.
    fn set<'a>(&'a self, key: &'a str, value: &'a str) -> Done<'a>;
    /// Follows the service, calling `emit` with each state that differs from the last.
    fn watch<'a>(
        &'static self,
        emit: &'a (dyn Fn(Service) + Send + Sync),
    ) -> Pin<Box<dyn Future<Output = Result<(), Error>> + Send + 'a>>;
}

/// Every VPN service Isle knows, in the order pages list them.
pub static PROVIDERS: &[&dyn Provider] = &[&proton::Proton];

pub fn provider(id: &str) -> Option<&'static dyn Provider> {
    PROVIDERS.iter().copied().find(|p| p.id() == id)
}

/// The service whose tunnel NetworkManager's connection `id` on `interface` is.
pub fn tunnel_owner(id: &str, interface: &str) -> Option<&'static dyn Provider> {
    PROVIDERS.iter().copied().find(|p| p.is_tunnel(id, interface))
}

/// What a service's readers want read again, outside its own rhythm.
#[derive(Default)]
pub(crate) struct Wants {
    pub reread: bool,
    pub cities: BTreeSet<String>,
    pub signing_in: bool,
}

/// One service's wants and the wake for them.
#[derive(Default)]
pub(crate) struct Slot {
    wants: Mutex<Wants>,
    pub woken: Notify,
}

impl Slot {
    fn want(&self, f: impl FnOnce(&mut Wants)) {
        f(&mut self.wants.lock().unwrap());
        self.woken.notify_one();
    }

    pub fn take(&self) -> Wants {
        std::mem::take(&mut *self.wants.lock().unwrap())
    }

    pub fn reread(&self) {
        self.want(|w| w.reread = true);
    }
}

static SLOTS: LazyLock<Vec<Slot>> =
    LazyLock::new(|| PROVIDERS.iter().map(|_| Slot::default()).collect());

pub(crate) fn slot(id: &str) -> &'static Slot {
    let i = PROVIDERS.iter().position(|p| p.id() == id).unwrap_or(0);
    &SLOTS[i]
}

/// Reads every service again: after a sign-in in a terminal, say.
pub fn reread() {
    for slot in SLOTS.iter() {
        slot.reread();
    }
}

/// A sign-in to `service` is under way in a terminal: its account is read again every few
/// seconds until it is signed in, for a few minutes at most.
pub fn signing_in(service: &str) {
    slot(service).want(|w| w.signing_in = true);
}

/// Reads a country's cities of `service`, for a page that shows them.
pub fn want_cities(service: &str, code: &str) {
    slot(service).want(|w| {
        w.cities.insert(code.to_owned());
    });
}

/// Follows every service through its tool, its tunnel through NetworkManager.
pub async fn watch(publisher: Publisher<Services>) -> Result<(), Error> {
    let emit = |service: Service| {
        publisher.update(|s| match s.all.iter_mut().find(|o| o.id == service.id) {
            Some(old) => *old = service,
            None => {
                s.all.push(service);
                s.all
                    .sort_by_key(|s| PROVIDERS.iter().position(|p| p.id() == s.id));
            }
        })
    };
    futures_util::future::try_join_all(PROVIDERS.iter().map(|p| p.watch(&emit)))
        .await
        .map(drop)
}
