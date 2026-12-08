//! `org.freedesktop.systemd1` on the user bus: units that can be frozen, thawed and given a
//! CPU weight at run time, each call recorded in order.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use zbus::Connection;
use zvariant::{OwnedObjectPath, OwnedValue};

const MANAGER: &str = "/org/freedesktop/systemd1";

/// systemd's "not set" for a weight.
pub const UNSET: u64 = u64::MAX;

#[derive(Clone, Debug)]
struct Unit {
    frozen: bool,
    weight: u64,
    /// A cgroup directory whose `cgroup.events` the fake rewrites, as the kernel does.
    dir: Option<PathBuf>,
}

#[derive(Default)]
struct Shared {
    units: HashMap<String, Unit>,
    calls: Vec<String>,
    /// How long a freeze or thaw takes to answer.
    delay: Duration,
    /// A freeze answers but leaves the cgroup running.
    stuck: bool,
}

type Units = Arc<Mutex<Shared>>;

/// A unit's object path, escaped as systemd escapes it.
pub fn unit_path(name: &str) -> String {
    let mut path = String::from("/org/freedesktop/systemd1/unit/");
    for (i, b) in name.bytes().enumerate() {
        if b.is_ascii_alphanumeric() && !(i == 0 && b.is_ascii_digit()) {
            path.push(b as char);
        } else {
            path.push_str(&format!("_{b:02x}"));
        }
    }
    path
}

fn no_unit(name: &str) -> zbus::fdo::Error {
    zbus::fdo::Error::Failed(format!("Unit {name} not loaded."))
}

fn write_events(unit: &Unit) {
    if let Some(dir) = &unit.dir {
        let _ = std::fs::write(
            dir.join("cgroup.events"),
            format!("populated 1\nfrozen {}\n", u8::from(unit.frozen)),
        );
    }
}

struct Manager {
    shared: Units,
}

impl Manager {
    /// Records `call` as asked, then waits the delay before it is acted on.
    async fn wait(&self, call: String) {
        let delay = {
            let mut shared = self.shared.lock().unwrap();
            shared.calls.push(call);
            shared.delay
        };
        tokio::time::sleep(delay).await;
    }
}

#[zbus::interface(name = "org.freedesktop.systemd1.Manager")]
impl Manager {
    fn get_unit(&self, name: String) -> zbus::fdo::Result<OwnedObjectPath> {
        let shared = self.shared.lock().unwrap();
        if !shared.units.contains_key(&name) {
            return Err(no_unit(&name));
        }
        OwnedObjectPath::try_from(unit_path(&name))
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    async fn freeze_unit(&self, name: String) -> zbus::fdo::Result<()> {
        self.wait(format!("freeze {name}")).await;
        let mut shared = self.shared.lock().unwrap();
        if shared.stuck {
            return Ok(());
        }
        let unit = shared.units.get_mut(&name).ok_or_else(|| no_unit(&name))?;
        unit.frozen = true;
        write_events(unit);
        Ok(())
    }

    async fn thaw_unit(&self, name: String) -> zbus::fdo::Result<()> {
        self.wait(format!("thaw {name}")).await;
        let mut shared = self.shared.lock().unwrap();
        let unit = shared.units.get_mut(&name).ok_or_else(|| no_unit(&name))?;
        unit.frozen = false;
        write_events(unit);
        Ok(())
    }

    fn set_unit_properties(
        &self,
        name: String,
        runtime: bool,
        properties: Vec<(String, OwnedValue)>,
    ) -> zbus::fdo::Result<()> {
        let mut shared = self.shared.lock().unwrap();
        let mut weight = None;
        for (key, value) in &properties {
            if key == "CPUWeight" {
                weight = Some(
                    u64::try_from(value)
                        .map_err(|_| zbus::fdo::Error::InvalidArgs("CPUWeight is a t".into()))?,
                );
            }
        }
        shared.calls.push(match weight {
            Some(UNSET) => format!("weight {name} unset runtime={runtime}"),
            Some(w) => format!("weight {name} {w} runtime={runtime}"),
            None => format!("properties {name}"),
        });
        let unit = shared.units.get_mut(&name).ok_or_else(|| no_unit(&name))?;
        if let Some(w) = weight {
            unit.weight = w;
        }
        Ok(())
    }
}

struct Scope {
    name: String,
    shared: Units,
}

#[zbus::interface(name = "org.freedesktop.systemd1.Scope")]
impl Scope {
    #[zbus(property, name = "CPUWeight")]
    fn cpu_weight(&self) -> u64 {
        self.shared
            .lock()
            .unwrap()
            .units
            .get(&self.name)
            .map_or(UNSET, |u| u.weight)
    }
}

pub struct Systemd {
    conn: Connection,
    shared: Units,
}

impl Systemd {
    pub async fn start(address: &str) -> zbus::Result<Self> {
        let shared = Units::default();
        let conn = zbus::connection::Builder::address(address)?
            .serve_at(
                MANAGER,
                Manager {
                    shared: shared.clone(),
                },
            )?
            .name("org.freedesktop.systemd1")?
            .build()
            .await?;
        Ok(Self { conn, shared })
    }

    /// A scope with no weight set; `dir`, if given, has its `cgroup.events` kept.
    pub async fn add_scope(&self, name: &str, dir: Option<PathBuf>) -> zbus::Result<()> {
        let unit = Unit {
            frozen: false,
            weight: UNSET,
            dir,
        };
        write_events(&unit);
        self.shared
            .lock()
            .unwrap()
            .units
            .insert(name.to_owned(), unit);
        self.conn
            .object_server()
            .at(
                unit_path(name),
                Scope {
                    name: name.to_owned(),
                    shared: self.shared.clone(),
                },
            )
            .await?;
        Ok(())
    }

    /// The unit goes, as a scope does when its last process exits.
    pub async fn remove_scope(&self, name: &str) {
        self.shared.lock().unwrap().units.remove(name);
        let _ = self
            .conn
            .object_server()
            .remove::<Scope, _>(unit_path(name))
            .await;
    }

    pub fn frozen(&self, name: &str) -> bool {
        self.shared
            .lock()
            .unwrap()
            .units
            .get(name)
            .is_some_and(|u| u.frozen)
    }

    pub fn weight(&self, name: &str) -> Option<u64> {
        self.shared
            .lock()
            .unwrap()
            .units
            .get(name)
            .map(|u| u.weight)
    }

    /// Every freeze, thaw and weight asked for, in order: `freeze {unit}`, `thaw {unit}`,
    /// `weight {unit} {w} runtime=true`.
    pub fn calls(&self) -> Vec<String> {
        self.shared.lock().unwrap().calls.clone()
    }

    /// Every freeze and thaw from now on answers after `delay`.
    pub fn set_delay(&self, delay: Duration) {
        self.shared.lock().unwrap().delay = delay;
    }

    /// Freezes from now on answer without freezing, as a cgroup that never settles.
    pub fn set_stuck(&self, stuck: bool) {
        self.shared.lock().unwrap().stuck = stuck;
    }

    pub fn clear_calls(&self) {
        self.shared.lock().unwrap().calls.clear();
    }
}
