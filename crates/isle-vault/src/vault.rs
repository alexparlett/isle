//! Both sources and the list: Proton Pass is asked only while the keyring holding its
//! session key is unlocked, so `pass-cli` never finds its data without its key.

use std::time::Instant;

use zeroize::Zeroizing;

use crate::{
    EntryId, Error, Field, Source, SourceId, State, keyring::Keyring, list::List,
    proton::ProtonPass,
};

pub struct Vault {
    keyring: Option<Keyring>,
    proton: ProtonPass,
    pub list: List,
}

impl Vault {
    pub fn new(keyring: Option<Keyring>, proton: ProtonPass) -> Self {
        Self {
            keyring,
            proton,
            list: List::default(),
        }
    }

    /// Takes a keyring opened after the vault was made.
    pub fn set_keyring(&mut self, keyring: Keyring) {
        self.keyring = Some(keyring);
    }

    pub fn keyring(&self) -> Option<&Keyring> {
        self.keyring.as_ref()
    }

    pub fn proton(&self) -> &ProtonPass {
        &self.proton
    }

    pub async fn state(&self, source: SourceId) -> State {
        match source {
            SourceId::Keyring => match &self.keyring {
                Some(k) => k.state().await,
                None => State::Absent,
            },
            SourceId::ProtonPass => {
                if !self.proton.present() {
                    return State::Absent;
                }
                if let Some(k) = &self.keyring
                    && k.default_unlocked().await == Some(false)
                {
                    return State::Locked;
                }
                self.proton.state().await
            }
        }
    }

    /// Reads one source's state and entries into the list.
    pub async fn refresh_source(&mut self, source: SourceId, now: Instant) {
        let state = self.state(source).await;
        let entries = if state == State::Ready {
            let listed = match source {
                SourceId::Keyring => match &self.keyring {
                    Some(k) => k.list().await,
                    None => Ok(Vec::new()),
                },
                SourceId::ProtonPass => self.proton.list().await,
            };
            match listed {
                Ok(e) => e,
                Err(e) => {
                    tracing::warn!(source = source.name(), "listing failed: {e}");
                    let state = match e {
                        Error::Locked => State::Locked,
                        Error::SignedOut => State::SignedOut,
                        _ => state,
                    };
                    self.list.set(source, state, Vec::new(), now);
                    return;
                }
            }
        } else {
            Vec::new()
        };
        self.list.set(source, state, entries, now);
    }

    pub async fn refresh(&mut self, now: Instant) {
        self.refresh_source(SourceId::Keyring, now).await;
        self.refresh_source(SourceId::ProtonPass, now).await;
    }

    /// One field of one entry, for one fill or copy; the caller holds the gate.
    pub async fn fetch(&self, id: &EntryId, field: Field) -> Result<Zeroizing<String>, Error> {
        match id.source {
            SourceId::Keyring => {
                self.keyring
                    .as_ref()
                    .ok_or(Error::Absent)?
                    .fetch(&id.key, field)
                    .await
            }
            SourceId::ProtonPass => {
                if self.state(SourceId::ProtonPass).await == State::Locked {
                    return Err(Error::Locked);
                }
                if field == Field::User
                    && let Some(user) = self.list.get(id).and_then(|e| e.user.clone())
                {
                    return Ok(Zeroizing::new(user));
                }
                self.proton.fetch(&id.key, field).await
            }
        }
    }
}
