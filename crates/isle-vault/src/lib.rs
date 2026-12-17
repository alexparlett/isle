//! The passwords AutoFill, Spotlight and Keychain offer: the keyring and Proton Pass behind
//! one trait, the list kept in memory and the table of apps and their sites.

pub mod apps;
pub mod keyring;
pub mod list;
pub mod proton;
pub mod vault;

use zeroize::Zeroizing;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SourceId {
    Keyring,
    ProtonPass,
}

impl SourceId {
    pub fn name(self) -> &'static str {
        match self {
            SourceId::Keyring => "Login keyring",
            SourceId::ProtonPass => "Proton Pass",
        }
    }
}

/// An entry's address in its source: the keyring's item path, or Proton Pass's
/// `share/item`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntryId {
    pub source: SourceId,
    pub key: String,
}

impl EntryId {
    /// The form the `autofill` state domain stores.
    pub fn to_state(&self) -> String {
        let source = match self.source {
            SourceId::Keyring => "keyring",
            SourceId::ProtonPass => "proton",
        };
        format!("{source}:{}", self.key)
    }

    pub fn from_state(s: &str) -> Option<Self> {
        let (source, key) = s.split_once(':')?;
        let source = match source {
            "keyring" => SourceId::Keyring,
            "proton" => SourceId::ProtonPass,
            _ => return None,
        };
        (!key.is_empty()).then(|| EntryId {
            source,
            key: key.to_owned(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Login,
    WiFi,
}

/// An entry as listed: never its secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: EntryId,
    pub kind: EntryKind,
    pub title: String,
    /// The user name or email, where the source keeps it unencrypted.
    pub user: Option<String>,
    pub websites: Vec<String>,
    /// The collection or vault it is in.
    pub vault: String,
    pub totp: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Ready,
    Locked,
    SignedOut,
    Absent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Password,
    User,
    Totp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Locked,
    SignedOut,
    Absent,
    Missing,
    /// The source's own words.
    Failed(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Locked => f.write_str("locked"),
            Error::SignedOut => f.write_str("signed out"),
            Error::Absent => f.write_str("not installed"),
            Error::Missing => f.write_str("no longer there"),
            Error::Failed(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for Error {}

/// A place passwords are kept.
#[allow(async_fn_in_trait)]
pub trait Source {
    fn id(&self) -> SourceId;
    async fn state(&self) -> State;
    /// Every login and Wi-Fi entry, without a secret.
    async fn list(&self) -> Result<Vec<Entry>, Error>;
    /// One field of one entry, for one fill or copy.
    async fn fetch(&self, key: &str, field: Field) -> Result<Zeroizing<String>, Error>;
}
