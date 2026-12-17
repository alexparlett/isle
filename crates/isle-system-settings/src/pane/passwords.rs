//! General › Passwords: AutoFill, its shortcut, the apps it stays out of, and its sources.

use freya::prelude::*;
use isle_settings::Value;
use isle_ui::{colour, form, text, use_theme};
use isle_vault::State as SourceState;

use crate::{
    nav::Location,
    services::{Act, Follow, PasswordAct, Passwords, use_follow},
    ui::{self, AppPicker, ListEditor, Rows},
};

/// A chord as its symbols: `Cmd+\` reads `⌘\`.
pub fn glyphs(chord: &str) -> String {
    let words = isle_keys::chord::shortcut_words(chord);
    [
        ("Ctrl+", "⌃"),
        ("Option+", "⌥"),
        ("Shift+", "⇧"),
        ("Cmd+", "⌘"),
    ]
    .iter()
    .fold(words, |w, (word, glyph)| w.replace(word, glyph))
}

/// The keyring row's sentence and whether its action locks.
pub fn keyring_state(locked: bool, items: usize) -> String {
    match locked {
        true => "Locked".into(),
        false if items == 1 => "Unlocked · 1 item".into(),
        false => format!("Unlocked · {items} items"),
    }
}

/// Proton Pass's sentence, as the source is now.
pub fn proton_state(p: &Passwords) -> String {
    match p.proton {
        None => "Reading…".into(),
        Some(SourceState::Absent) => {
            "Install Proton Pass's command-line tool to use it here.".into()
        }
        Some(SourceState::SignedOut) => "Signed out.".into(),
        Some(SourceState::Locked) if p.proton_by_keyring => "Locked with the login keyring.".into(),
        Some(SourceState::Locked) => "Locked. Unlock it in Keychain to use it.".into(),
        Some(SourceState::Ready) => {
            let vaults = match p.proton_vaults {
                1 => "1 vault".to_owned(),
                n => format!("{n} vaults"),
            };
            let items = match p.proton_items {
                1 => "1 item".to_owned(),
                n => format!("{n} items"),
            };
            format!("Signed in · {vaults}, {items}")
        }
    }
}

/// The apps in `skip` as the list shows them: each installed app once, by name, with the
/// ids that name it; an id naming no installed app stands for itself.
fn skipped(
    skip: &[String],
    app: impl Fn(&str) -> Option<crate::services::App>,
) -> Vec<(String, Option<Option<std::path::PathBuf>>, Vec<String>)> {
    let mut shown: Vec<(String, Option<Option<std::path::PathBuf>>, Vec<String>)> = Vec::new();
    let defaults = isle_settings::schema::AutoFill::default().skip;
    for id in skip {
        match app(id) {
            Some(a) => match shown.iter_mut().find(|(name, ..)| *name == a.name) {
                Some((.., ids)) => ids.push(id.clone()),
                None => shown.push((a.name, Some(a.icon), vec![id.clone()])),
            },
            None if defaults.contains(id) => {}
            None => shown.push((id.clone(), Some(None), vec![id.clone()])),
        }
    }
    shown
}

#[derive(PartialEq)]
pub struct PasswordsPage {
    pub at: Location,
}

#[derive(Clone, Copy, PartialEq)]
enum Sheet {
    Pick,
    Unlock,
    SignOut,
}

impl Component for PasswordsPage {
    fn render(&self) -> impl IntoElement {
        let services = use_follow(&[Follow::Apps, Follow::Passwords]);
        let theme = use_theme();
        let t = &theme.tokens;
        let r = Rows::new(&self.at);
        let desktop = r.desktop;
        let mut sheet = use_state(|| None::<Sheet>);
        let p = services.passwords.read().state.clone();

        let chord = r
            .list("shortcuts.autofill")
            .first()
            .map(|c| glyphs(c))
            .unwrap_or_else(|| "None".into());
        let cap = rect()
            .padding((2., 8.))
            .corner_radius(6.)
            .background(colour(t.colour_fill))
            .child(text::line(
                &theme,
                text::Style::Callout,
                colour(t.colour_text),
                chord,
            ));

        let skip = r.list("autofill.skip");
        let shown = skipped(&skip, |id| services.app(id));
        let items = shown
            .iter()
            .map(|(name, icon, _)| (name.clone(), icon.clone()))
            .collect();
        let ids: Vec<Vec<String>> = shown.into_iter().map(|(.., ids)| ids).collect();
        let remove = {
            let skip = skip.clone();
            EventHandler::new(move |i: usize| {
                if let Some(gone) = ids.get(i) {
                    let next = skip.iter().filter(|s| !gone.contains(s)).cloned().collect();
                    desktop.set("autofill.skip", Value::List(next));
                }
            })
        };
        let add = {
            let skip = skip.clone();
            EventHandler::new(move |id: String| {
                let mut next = skip.clone();
                if !next.contains(&id) {
                    next.push(id);
                }
                desktop.set("autofill.skip", Value::List(next));
                sheet.set(None);
            })
        };

        let act = move |a: PasswordAct| services.act(Act::Passwords(a));
        let mut sources: Vec<Element> = Vec::new();
        match &p.keyring {
            None if p.read => sources.push(
                r.row("keyring", "Login keyring", None)
                    .description("No keyring is running.")
                    .into_element(),
            ),
            None => {}
            Some(collections) => {
                for c in collections {
                    let (path, lock) = (c.path.clone(), !c.locked);
                    let button = isle_ui::Button::new(if c.locked { "Unlock…" } else { "Lock" })
                        .small()
                        .on_press(move |_| {
                            act(PasswordAct::Keyring {
                                path: path.clone(),
                                lock,
                            })
                        });
                    sources.push(
                        r.row(&format!("keyring-{}", c.label), c.label.clone(), None)
                            .description(keyring_state(c.locked, c.items))
                            .control(button)
                            .into_element(),
                    );
                }
            }
        }
        let buttons: Vec<Element> = match p.proton {
            Some(SourceState::Ready) => vec![
                isle_ui::Button::new("Lock")
                    .small()
                    .on_press(move |_| act(PasswordAct::ProtonLock))
                    .into_element(),
                isle_ui::Button::new("Sign Out…")
                    .small()
                    .on_press(move |_| sheet.set(Some(Sheet::SignOut)))
                    .into_element(),
            ],
            Some(SourceState::Locked) if !p.proton_by_keyring => vec![
                isle_ui::Button::new("Unlock…")
                    .small()
                    .on_press(move |_| sheet.set(Some(Sheet::Unlock)))
                    .into_element(),
            ],
            Some(SourceState::SignedOut) => vec![
                isle_ui::Button::new("Sign In…")
                    .small()
                    .on_press(move |_| act(PasswordAct::ProtonSignIn))
                    .into_element(),
            ],
            _ => Vec::new(),
        };
        let proton = r
            .row("proton-pass", "Proton Pass", None)
            .description(proton_state(&p));
        let proton = match buttons.is_empty() {
            true => proton,
            false => proton.control(rect().horizontal().spacing(t.space_xs).children(buttons)),
        };
        sources.push(proton.into_element());

        let open_keychain = EventHandler::new(move |_| {
            let bus = isle_app::session_bus();
            isle_app::worker().spawn(async move {
                let Some(bus) = bus else { return };
                if let Ok(windows) = isle_ipc::windows::WindowsProxy::new(&bus).await {
                    let _ = windows
                        .launch("io.github.alexparlett.Isle.Keychain", "", &[])
                        .await;
                }
            });
        });

        rect()
            .width(Size::fill())
            .spacing(20.)
            .child(ui::sub_header("key", "Passwords", "AutoFill and the passwords it offers."))
            .child(form::group(
                None,
                vec![
                    r.switch("autofill-enabled", "AutoFill Passwords", "autofill.enabled")
                        .description("Offers your passwords under a sign-in field in any app but a browser.")
                        .into_element(),
                    r.row("autofill-shortcut", "Fill the front window", Some("shortcuts.autofill"))
                        .control(cap)
                        .into_element(),
                ],
            ))
            .child(ListEditor {
                title: Some("Don't offer in".into()),
                items,
                empty: "No apps".into(),
                on_add: EventHandler::new(move |_| sheet.set(Some(Sheet::Pick))),
                on_remove: remove,
                on_move: None,
                on_open: None,
            })
            .child(form::group(Some("Sources".into()), sources))
            .child(ui::foot(vec![("Open Keychain…".into(), open_keychain)]))
            .maybe(*sheet.read() == Some(Sheet::Pick), |el| {
                el.child(AppPicker {
                    refused: Vec::new(),
                    title: "Don't offer AutoFill in".into(),
                    on_pick: add,
                    on_cancel: EventHandler::new(move |_| sheet.set(None)),
                })
            })
            .maybe(*sheet.read() == Some(Sheet::Unlock), |el| {
                el.child(UnlockProton {
                    refused: p.refused.clone(),
                    on_done: EventHandler::new(move |code: Option<isle_ui::field::Secret>| {
                        if let Some(code) = code {
                            act(PasswordAct::ProtonUnlock(code));
                        }
                        sheet.set(None);
                    }),
                })
            })
            .maybe(*sheet.read() == Some(Sheet::SignOut), |el| {
                el.child(isle_ui::sheet(
                    t.size_form_narrow,
                    vec![isle_ui::alert_text(
                        "Sign out of Proton Pass?",
                        "AutoFill and Keychain stop offering its passwords until you sign in again in a terminal.",
                    )],
                    vec![
                        ("Cancel".into(), EventHandler::new(move |_| sheet.set(None))),
                        (
                            "Sign Out".into(),
                            EventHandler::new(move |_| {
                                act(PasswordAct::ProtonSignOut);
                                sheet.set(None);
                            }),
                        ),
                    ],
                ))
            })
            .into_element()
    }
}

/// Proton Pass's lock code, which goes to `pass-cli` on its standard input; `None` cancels.
#[derive(PartialEq)]
struct UnlockProton {
    refused: Option<String>,
    on_done: EventHandler<Option<isle_ui::field::Secret>>,
}

impl Component for UnlockProton {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let code: isle_ui::FieldText = use_hook(Default::default);
        let submit = {
            let (code, done) = (code.clone(), self.on_done.clone());
            move || {
                done.call(Some(isle_ui::field::Secret::new(
                    code.borrow().as_str().to_owned(),
                )))
            }
        };
        let on_submit = submit.clone();
        let mut body = vec![
            isle_ui::alert_text("Unlock Proton Pass", "Enter your Proton Pass lock code."),
            isle_ui::Field::new(code.clone(), "Lock code")
                .secret(true)
                .error(self.refused.is_some())
                .auto_focus(true)
                .on_submit(move |_| on_submit())
                .into_element(),
        ];
        if let Some(why) = &self.refused {
            body.push(
                text::line(
                    &theme,
                    text::Style::Callout,
                    colour(t.colour_danger_text),
                    why.clone(),
                )
                .into_element(),
            );
        }
        let cancel = self.on_done.clone();
        isle_ui::sheet(
            t.size_form_narrow,
            body,
            vec![
                (
                    "Cancel".into(),
                    EventHandler::new(move |_| cancel.call(None)),
                ),
                ("Unlock".into(), EventHandler::new(move |_| submit())),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chord_reads_as_its_symbols() {
        assert_eq!(glyphs("Cmd+\\"), "⌘\\");
        assert_eq!(glyphs("Shift+Cmd+K"), "⇧⌘K");
    }

    #[test]
    fn each_source_state_has_its_sentence() {
        let mut p = Passwords {
            read: true,
            ..Passwords::default()
        };
        p.proton = Some(SourceState::Absent);
        assert_eq!(
            proton_state(&p),
            "Install Proton Pass's command-line tool to use it here."
        );
        p.proton = Some(SourceState::Locked);
        assert_eq!(proton_state(&p), "Locked. Unlock it in Keychain to use it.");
        p.proton_by_keyring = true;
        assert_eq!(proton_state(&p), "Locked with the login keyring.");
        p.proton = Some(SourceState::Ready);
        (p.proton_vaults, p.proton_items) = (3, 418);
        assert_eq!(proton_state(&p), "Signed in · 3 vaults, 418 items");
        assert_eq!(keyring_state(false, 1), "Unlocked · 1 item");
        assert_eq!(keyring_state(true, 9), "Locked");
    }
}
