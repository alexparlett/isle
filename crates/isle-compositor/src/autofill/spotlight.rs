//! Spotlight's Passwords scope: `*` copies, ⌘\ types into the window that was in front.

use isle_search::{Group, Icon, Item, Query, Rank, Row, Scope, matcher::Tier};
use isle_shell::spotlight::model::How;
use isle_vault::{Entry, EntryId, EntryKind, Field, SourceId, State as SourceState};
use tracing::{info, warn};
use zeroize::Zeroizing;

use super::vault::{self, Failure};
use crate::state::State;

/// The window ⌘\ was pressed over: its id, the names its entries match by, and its app's
/// name for the section.
#[derive(Clone, Debug)]
pub struct FillFor {
    pub window: u64,
    pub names: Vec<String>,
    pub app_name: String,
}

const PREFIX: &str = "pw:";

/// The key hints under the list: ⌘\'s, or `*`'s.
pub fn hints(fill: bool) -> Vec<(String, String)> {
    let hint = |k: &str, t: &str| (k.to_owned(), t.to_owned());
    match fill {
        true => vec![
            hint("↩", "User name and password"),
            hint("⌥↩", "Password only"),
        ],
        false => vec![
            hint("↩", "Copy password"),
            hint("⇧↩", "Copy user name"),
            hint("⌃↩", "Copy code"),
        ],
    }
}

fn detail(e: &Entry, with_source: bool) -> Option<String> {
    let first = match e.kind {
        EntryKind::WiFi => Some("Wi-Fi".to_owned()),
        EntryKind::Login => e.user.clone(),
    };
    let rest = match (with_source, e.id.source) {
        (true, s) => Some(s.name().to_owned()),
        (false, SourceId::ProtonPass) => Some(e.vault.clone()).filter(|v| !v.is_empty()),
        (false, SourceId::Keyring) => None,
    };
    match (first, rest) {
        (Some(a), Some(b)) => Some(format!("{a} · {b}")),
        (a, b) => a.or(b),
    }
}

impl State {
    /// The scope's rows: the front app's matches under "For {app}" after ⌘\, then the
    /// keyring's, then Proton Pass's; a source that can't be read is one row opening Keychain.
    pub fn password_rows(&mut self, query: &Query) -> Vec<Row> {
        if query.scope != Scope::Passwords {
            return Vec::new();
        }
        let list = self.isle.autofill.list.clone();
        if list
            .read_at()
            .is_none_or(|at| at.elapsed() > super::field::STALE)
        {
            self.isle.autofill.ask(vault::Ask::Refresh(None));
        }
        let text = query.text.trim().to_owned();
        let matcher = self.isle.spotlight.matcher_mut();
        let first = Rank::new(
            &matcher.find("", "").expect("an empty query matches"),
            0.0,
            false,
            "",
        );
        let mut rank_of = |e: &Entry| -> Option<Rank> {
            let mut also: Vec<&str> = e.websites.iter().map(String::as_str).collect();
            if let Some(u) = &e.user {
                also.push(u);
            }
            let m = isle_search::rank::best(matcher, &text, &e.title, &also)?;
            (text.is_empty() || m.tier != Tier::Fuzzy).then(|| Rank::new(&m, 0.0, false, ""))
        };
        let row = |e: &Entry, rank: Rank, section: String, with_source: bool| Row {
            key: format!("{PREFIX}{}", e.id.to_state()),
            group: Group::Passwords,
            title: e.title.clone(),
            detail: detail(e, with_source),
            trailing: None,
            icon: Icon::Glyph(match e.kind {
                EntryKind::WiFi => "wifi-high",
                EntryKind::Login => "key",
            }),
            item: Item::Password(e.id.to_state()),
            section: Some(section),
            rank,
            matched: Vec::new(),
        };
        let mut rows = Vec::new();
        let mut shown: Vec<EntryId> = Vec::new();
        if let Some(fill) = &self.isle.autofill.fill_for {
            let section = format!("For {}", fill.app_name);
            for id in super::field::entries_for(&list, &fill.names) {
                if let Some(e) = list.get(&id)
                    && let Some(rank) = rank_of(e)
                {
                    rows.push(row(e, rank, section.clone(), true));
                    shown.push(id);
                }
            }
        }
        for source in [SourceId::Keyring, SourceId::ProtonPass] {
            let section = source.name().to_owned();
            match list.state(source) {
                Some(SourceState::Ready) => {
                    let mut found: Vec<(Rank, Row)> = list
                        .entries()
                        .filter(|e| e.id.source == source && !shown.contains(&e.id))
                        .filter_map(|e| {
                            rank_of(e).map(|r| (r.clone(), row(e, r, section.clone(), false)))
                        })
                        .collect();
                    if !text.is_empty() {
                        found.sort_by(|a, b| a.0.cmp(&b.0));
                    }
                    rows.extend(found.into_iter().map(|(_, r)| r));
                }
                Some(state @ (SourceState::Locked | SourceState::SignedOut)) => {
                    rows.push(Row {
                        key: format!("{PREFIX}source:{}", section),
                        group: Group::Passwords,
                        title: match state {
                            SourceState::Locked => format!("{section} is locked"),
                            _ => format!("{section} is signed out"),
                        },
                        detail: Some("Open it in Keychain".into()),
                        trailing: None,
                        icon: Icon::Glyph("lock-simple"),
                        item: Item::PasswordSource(section.clone()),
                        section: Some(section),
                        rank: first.clone(),
                        matched: Vec::new(),
                    });
                }
                _ => {}
            }
        }
        rows
    }

    /// ⌘\: the Passwords scope over the window in front, its app's matches first; over a
    /// prompt, the prompt's list.
    pub fn autofill_shortcut(&mut self) {
        if self.isle.spotlight.open() {
            return self.close_spotlight();
        }
        // Over a prompt, ⌘\ is its Fill.
        if let Some(open) = self.isle.autofill.open.as_mut()
            && matches!(open.place, Some(super::field::Place::Click(_) | super::field::Place::Caret(_)))
            && !open.entries.is_empty()
        {
            open.list_open = !open.list_open;
            open.menu = false;
            return self.autofill_draw();
        }
        self.isle.autofill.fill_for = self.focused_window().and_then(|window| {
            let record = self.isle.wm.get(window)?;
            let (app_id, _) = record.names();
            let names: Vec<String> = [record.app.clone(), app_id]
                .into_iter()
                .filter(|n| !n.is_empty())
                .collect();
            let app_name = self.isle.app_name(&record.app);
            Some(FillFor {
                window,
                names,
                app_name,
            })
        });
        self.open_spotlight(Scope::Passwords);
    }

    /// A password row chosen: ⌘\'s types into its window, `*`'s copies.
    pub fn password_choose(&mut self, state_id: &str, how: How, fill: Option<FillFor>) {
        let Some(id) = EntryId::from_state(state_id) else {
            return;
        };
        let has_user = self
            .isle
            .autofill
            .list
            .get(&id)
            .is_some_and(|e| e.user.is_some());
        let fields: Vec<Field> = match (&fill, how) {
            (Some(_), How::Option) => vec![Field::Password],
            (Some(_), _) if has_user => vec![Field::User, Field::Password],
            (Some(_), _) => vec![Field::Password],
            (None, How::Alternate) => vec![Field::User],
            (None, How::Ctrl) => vec![Field::Totp],
            (None, _) => vec![Field::Password],
        };
        let last_input = self.isle.idle.last_input();
        let mut replies = Vec::new();
        for field in &fields {
            let (tx, rx) = tokio::sync::oneshot::channel();
            self.isle.autofill.ask(vault::Ask::Fetch {
                id: id.clone(),
                field: *field,
                last_input,
                reply: tx,
            });
            replies.push(rx);
        }
        let source = id.source;
        self.isle.run_service(
            async move {
                let mut got = Vec::new();
                for rx in replies {
                    got.push(rx.await.map_err(|e| Box::new(e) as isle_bus::Error)?);
                }
                Ok(got)
            },
            move |state: &mut State, fetched: Result<Vec<vault::Fetched>, String>| {
                let Ok(fetched) = fetched else { return };
                let mut parts: Vec<Zeroizing<String>> = Vec::new();
                for f in fetched {
                    match f {
                        Ok(s) => parts.push(s),
                        Err(Failure::Refused) => return,
                        Err(Failure::Vault(e)) => return warn!("passwords: the fetch failed: {e}"),
                    }
                }
                match fill {
                    Some(fill) => {
                        let text = Zeroizing::new(
                            parts
                                .iter()
                                .map(|p| p.as_str())
                                .collect::<Vec<_>>()
                                .join("\t"),
                        );
                        state.password_type(fill.window, &text);
                        info!(source = source.name(), "passwords: typed");
                    }
                    None => {
                        if let Some(text) = parts.first() {
                            state.copy_secret(text, fields[0] == Field::Password);
                            info!(source = source.name(), field = ?fields[0], "passwords: copied");
                        }
                    }
                }
            },
        );
    }

    /// Types `text` into `window` through Isle's keyboard with the layout's keys, or refuses
    /// the whole of it when the layout has no key for one character.
    fn password_type(&mut self, window: u64, text: &str) {
        let Some(strokes) = self.layout_strokes(text) else {
            self.passwords_banner(
                "Nothing was typed",
                "This password has a character your keyboard layout cannot type.",
            );
            return;
        };
        let Some(record) = self.isle.window_by_id(window) else {
            return;
        };
        if self.focused_window() != Some(window) {
            self.set_focus(Some(&record));
        }
        if self.focused_window() == Some(window) {
            self.send_strokes(&strokes);
        }
    }

    fn passwords_banner(&mut self, summary: &str, body: &str) {
        let card = isle_shell::banners::model::Card {
            id: 0,
            app: "isle.passwords".into(),
            app_name: "Passwords".into(),
            glyph: Some("key".into()),
            summary: summary.into(),
            body: body.into(),
            count: 1,
            time: "Now".into(),
            ..Default::default()
        };
        let life = isle_shell::banners::model::Timing::of(self.isle.shell.theme()).default;
        self.isle
            .banners
            .model
            .arrive(card, Some(life), std::time::Instant::now());
        self.isle.refresh_banners();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(source: SourceId, user: Option<&str>, vault: &str) -> Entry {
        Entry {
            id: EntryId {
                source,
                key: "k".into(),
            },
            kind: EntryKind::Login,
            title: "Harbour".into(),
            user: user.map(String::from),
            websites: Vec::new(),
            vault: vault.into(),
            totp: false,
        }
    }

    #[test]
    fn a_row_says_its_user_and_where_it_is() {
        let e = entry(SourceId::ProtonPass, Some("alex@studio.example"), "Work");
        assert_eq!(
            detail(&e, false).as_deref(),
            Some("alex@studio.example · Work")
        );
        assert_eq!(
            detail(&e, true).as_deref(),
            Some("alex@studio.example · Proton Pass")
        );
        let e = entry(SourceId::Keyring, Some("alex.p"), "Login");
        assert_eq!(detail(&e, false).as_deref(), Some("alex.p"));
        assert_eq!(detail(&e, true).as_deref(), Some("alex.p · Login keyring"));
    }
}
