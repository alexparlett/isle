//! The vault on the worker: the list read into memory and published to the loop, each fetch
//! behind the gate (`platform.md`, Passwords and AutoFill 3–5).

use std::{sync::Arc, time::Instant};

use isle_secrets::gate::{self, Gate};
use isle_vault::{
    EntryId, Error, Field, SourceId, keyring::Keyring, list::List, proton::ProtonPass,
    vault::Vault,
};
use tokio::sync::{mpsc, oneshot};
use tracing::warn;
use zeroize::Zeroizing;

use crate::worker::ToLoop;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The user dismissed the password prompt, or polkit refused.
    Refused,
    Vault(Error),
}

pub type Fetched = Result<Zeroizing<String>, Failure>;

pub enum Ask {
    /// Reads one source, or both, again.
    Refresh(Option<SourceId>),
    /// One field for one fill or copy; `last_input` is the session's, for the gate's idle.
    Fetch {
        id: EntryId,
        field: Field,
        last_input: Instant,
        reply: oneshot::Sender<Fetched>,
    },
    /// The session locked: the grant ends.
    Locked,
}

/// Starts the vault; asks go to the returned sender.
pub fn start(runtime: &tokio::runtime::Handle, to_loop: ToLoop) -> mpsc::UnboundedSender<Ask> {
    let (tx, rx) = mpsc::unbounded_channel();
    runtime.spawn(run(to_loop, rx));
    tx
}

fn publish(to_loop: &ToLoop, list: &List) {
    let list = Arc::new(list.clone());
    to_loop.post(move |state| state.autofill_list_changed(list));
}

async fn open_keyring() -> Option<Keyring> {
    let conn = zbus::Connection::session()
        .await
        .map_err(|e| warn!("autofill: no session bus: {e}"))
        .ok()?;
    Keyring::open(conn)
        .await
        .map_err(|e| warn!("autofill: the keyring is not reachable: {e}"))
        .ok()
}

async fn run(to_loop: ToLoop, mut asks: mpsc::UnboundedReceiver<Ask>) {
    let mut vault = Vault::new(open_keyring().await, ProtonPass::installed());
    let mut gate = Gate::default();
    vault.refresh(Instant::now()).await;
    publish(&to_loop, &vault.list);
    let mut timer = tokio::time::interval(isle_vault::list::REFRESH);
    timer.tick().await;
    loop {
        let ask = tokio::select! {
            ask = asks.recv() => match ask {
                Some(ask) => ask,
                None => return,
            },
            _ = timer.tick() => Ask::Refresh(None),
        };
        match ask {
            Ask::Refresh(source) => {
                if vault.keyring().is_none()
                    && let Some(k) = open_keyring().await
                {
                    vault.set_keyring(k);
                }
                let now = Instant::now();
                match source {
                    Some(s) => vault.refresh_source(s, now).await,
                    None => vault.refresh(now).await,
                }
                publish(&to_loop, &vault.list);
            }
            Ask::Fetch {
                id,
                field,
                last_input,
                reply,
            } => {
                let _ = reply.send(fetch(&vault, &mut gate, &id, field, last_input).await);
            }
            Ask::Locked => gate.end(),
        }
    }
}

async fn fetch(
    vault: &Vault,
    gate: &mut Gate,
    id: &EntryId,
    field: Field,
    last_input: Instant,
) -> Fetched {
    // A user name is not a secret; the gate guards passwords and codes.
    if field != Field::User {
        gate.touch(last_input);
        if !gate.held(Instant::now()) {
            let system = isle_bus::system()
                .await
                .map_err(|e| Failure::Vault(Error::Failed(e.to_string())))?;
            match gate::ask(&system).await {
                Ok(true) => gate.grant(Instant::now()),
                Ok(false) => return Err(Failure::Refused),
                Err(e) => return Err(Failure::Vault(Error::Failed(e.to_string()))),
            }
        }
    }
    vault.fetch(id, field).await.map_err(Failure::Vault)
}
