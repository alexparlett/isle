//! The list kept in memory: every source's entries, never a secret, refreshed on demand and
//! every ten minutes while a source is ready.

use std::time::{Duration, Instant};

use crate::{Entry, EntryId, SourceId, State, apps};

pub const REFRESH: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Debug, Default)]
pub struct List {
    sources: Vec<(SourceId, State, Vec<Entry>)>,
    read_at: Option<Instant>,
}

impl List {
    /// What a source answered; its entries replace the ones it had.
    pub fn set(&mut self, source: SourceId, state: State, entries: Vec<Entry>, now: Instant) {
        let entries = if state == State::Ready { entries } else { Vec::new() };
        match self.sources.iter_mut().find(|(s, _, _)| *s == source) {
            Some(slot) => *slot = (source, state, entries),
            None => {
                self.sources.push((source, state, entries));
                self.sources.sort_by_key(|(s, _, _)| *s);
            }
        }
        self.read_at = Some(now);
    }

    pub fn state(&self, source: SourceId) -> Option<State> {
        self.sources
            .iter()
            .find(|(s, _, _)| *s == source)
            .map(|(_, st, _)| *st)
    }

    /// Every entry, the keyring's first.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.sources.iter().flat_map(|(_, _, e)| e)
    }

    pub fn get(&self, id: &EntryId) -> Option<&Entry> {
        self.entries().find(|e| &e.id == id)
    }

    /// When a source last answered.
    pub fn read_at(&self) -> Option<Instant> {
        self.read_at
    }

    /// Whether the timer's refresh is due.
    pub fn due(&self, now: Instant) -> bool {
        self.read_at.is_none_or(|t| now.duration_since(t) >= REFRESH)
    }

    /// The entries for `app`: those remembered for it first, then those its sites match.
    pub fn for_app<'a>(&'a self, app: &str, remembered: &[EntryId]) -> Vec<&'a Entry> {
        let sites = apps::sites(app);
        let mut out: Vec<&Entry> = remembered.iter().filter_map(|id| self.get(id)).collect();
        for e in self.entries() {
            if !out.iter().any(|o| o.id == e.id) && apps::matches(e, sites) {
                out.push(e);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EntryKind;

    fn entry(source: SourceId, key: &str, site: &str) -> Entry {
        Entry {
            id: EntryId {
                source,
                key: key.into(),
            },
            kind: EntryKind::Login,
            title: key.into(),
            user: None,
            websites: vec![site.into()],
            vault: "v".into(),
            totp: false,
        }
    }

    #[test]
    fn the_keyring_comes_first_and_remembered_entries_lead() {
        let t = Instant::now();
        let mut list = List::default();
        list.set(
            SourceId::ProtonPass,
            State::Ready,
            vec![entry(SourceId::ProtonPass, "s/1", "discord.com"), entry(SourceId::ProtonPass, "s/2", "x.org")],
            t,
        );
        list.set(SourceId::Keyring, State::Ready, vec![entry(SourceId::Keyring, "/k", "https://discord.com")], t);
        let keys = |v: Vec<&Entry>| v.iter().map(|e| e.id.key.clone()).collect::<Vec<_>>();
        assert_eq!(keys(list.for_app("discord", &[])), ["/k", "s/1"]);
        let remembered = [EntryId { source: SourceId::ProtonPass, key: "s/2".into() }];
        assert_eq!(keys(list.for_app("discord", &remembered)), ["s/2", "/k", "s/1"]);
    }

    #[test]
    fn a_source_not_ready_lists_nothing_and_the_timer_runs_from_the_last_read() {
        let t = Instant::now();
        let mut list = List::default();
        assert!(list.due(t));
        list.set(SourceId::ProtonPass, State::Locked, vec![entry(SourceId::ProtonPass, "s/1", "a.com")], t);
        assert_eq!(list.entries().count(), 0);
        assert_eq!(list.state(SourceId::ProtonPass), Some(State::Locked));
        assert!(!list.due(t + REFRESH - Duration::from_secs(1)));
        assert!(list.due(t + REFRESH));
    }
}
