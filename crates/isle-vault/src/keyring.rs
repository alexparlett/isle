//! The keyring source: the Secret Service's logins and Wi-Fi secrets through `isle-secrets`.

use isle_secrets::{
    kinds::{self, Kind},
    service::{self, Keyring as Service},
};
use zbus::zvariant::ObjectPath;
use zeroize::Zeroizing;

use crate::{Entry, EntryId, EntryKind, Error, Field, Source, SourceId, State};

pub struct Keyring {
    service: Service,
}

impl From<service::Error> for Error {
    fn from(e: service::Error) -> Self {
        match e {
            service::Error::Locked => Error::Locked,
            service::Error::Missing => Error::Missing,
            other if other.to_string().contains("UnknownObject") => Error::Missing,
            other => Error::Failed(other.to_string()),
        }
    }
}

impl Keyring {
    pub fn new(service: Service) -> Self {
        Self { service }
    }

    pub async fn open(conn: zbus::Connection) -> Result<Self, Error> {
        Ok(Self::new(Service::open(conn).await?))
    }

    pub fn service(&self) -> &Service {
        &self.service
    }

    /// Whether the collection the `default` alias names is unlocked; `None` with no
    /// collections.
    pub async fn default_unlocked(&self) -> Option<bool> {
        let sources = self.service.list().await.ok()?;
        let default = sources
            .iter()
            .find(|s| s.default)
            .or_else(|| sources.first())?;
        Some(!default.locked)
    }
}

impl Source for Keyring {
    fn id(&self) -> SourceId {
        SourceId::Keyring
    }

    async fn state(&self) -> State {
        match self.default_unlocked().await {
            Some(true) => State::Ready,
            Some(false) => State::Locked,
            None => State::Absent,
        }
    }

    async fn list(&self) -> Result<Vec<Entry>, Error> {
        let sources = self.service.list().await?;
        let mut out = Vec::new();
        for source in sources.iter().filter(|s| !s.locked) {
            for item in &source.items {
                let c = kinds::classify(&item.label, &item.attributes);
                let kind = match c.kind {
                    Kind::Login => EntryKind::Login,
                    Kind::WiFi => EntryKind::WiFi,
                    _ => continue,
                };
                out.push(Entry {
                    id: EntryId {
                        source: SourceId::Keyring,
                        key: item.path.as_str().to_owned(),
                    },
                    kind,
                    title: c.title,
                    user: c.user,
                    websites: c.website.into_iter().collect(),
                    vault: source.label.clone(),
                    totp: false,
                });
            }
        }
        Ok(out)
    }

    async fn fetch(&self, key: &str, field: Field) -> Result<Zeroizing<String>, Error> {
        let path = ObjectPath::try_from(key).map_err(|_| Error::Missing)?;
        match field {
            Field::Password => {
                let revealed = self.service.fetch(&path).await?;
                if !revealed.is_text() {
                    return Err(Error::Failed("the secret is not text".into()));
                }
                Ok(revealed.text())
            }
            Field::User => {
                let sources = self.service.list().await?;
                let item = sources
                    .iter()
                    .flat_map(|s| &s.items)
                    .find(|i| i.path.as_str() == key)
                    .ok_or(Error::Missing)?;
                kinds::classify(&item.label, &item.attributes)
                    .user
                    .map(Zeroizing::new)
                    .ok_or(Error::Missing)
            }
            Field::Totp => Err(Error::Missing),
        }
    }
}
