//! Focus: the modes, each mode's page and Add Focus….

use freya::prelude::*;
use isle_focus::{DO_NOT_DISTURB, GAME_MODE};
use isle_settings::Value;
use isle_ui::{Glyph, colour, form, text, use_theme};

use super::Nav;
use crate::{
    nav::Location,
    services::{Follow, Services, use_follow},
    ui::{self, AppPicker, ListEditor, Rows},
};

/// The symbols a new mode can take.
const SYMBOLS: [&str; 12] = [
    "moon",
    "briefcase",
    "book-open",
    "code",
    "barbell",
    "car",
    "bed",
    "headphones",
    "music-note",
    "leaf",
    "users",
    "game-controller",
];

/// The user's modes, by name, from the settings' entries.
pub fn user_modes(r: &Rows) -> Vec<String> {
    let mut names: Vec<String> = r
        .desktop
        .values
        .read()
        .keys()
        .filter_map(|k| {
            k.strip_prefix("focus-mode[")?
                .split_once("].")
                .map(|(n, _)| n.to_owned())
        })
        .filter(|n| n != DO_NOT_DISTURB && n != GAME_MODE)
        .collect();
    names.dedup();
    names
}

/// A schedule as its row reads: "Weekdays 09:00–17:00".
pub fn describe_schedule(text: &str) -> String {
    let mut words = text.split_whitespace();
    let span = words.next().unwrap_or_default().replace('-', "–");
    let days = match words.next().unwrap_or("every-day") {
        "every-day" => "Every day".to_owned(),
        "weekdays" => "Weekdays".to_owned(),
        "weekends" => "Weekends".to_owned(),
        list => list
            .split(',')
            .map(|d| {
                let mut d = d.to_owned();
                d[..1].make_ascii_uppercase();
                d
            })
            .collect::<Vec<_>>()
            .join(", "),
    };
    format!("{days} {span}")
}

fn field(name: &str, f: &str) -> String {
    format!("focus-mode[{name}].{f}")
}

fn symbol(r: &Rows, name: &str) -> String {
    r.str(&field(name, "symbol")).unwrap_or_else(|| {
        match name {
            DO_NOT_DISTURB => "moon",
            GAME_MODE => "game-controller",
            _ => "circle",
        }
        .to_owned()
    })
}

/// A mode's symbol in a circle, the accent's while it is on.
fn badge(glyph: &str, on: bool, size: f32) -> Element {
    let theme = isle_ui::theme();
    let t = &theme.tokens;
    rect()
        .width(Size::px(size))
        .height(Size::px(size))
        .corner_radius(size / 2.)
        .background(colour(if on {
            t.colour_accent
        } else {
            t.colour_fill_strong
        }))
        .center()
        .child(
            Glyph::new(
                glyph,
                size * 0.55,
                colour(if on {
                    t.colour_on_accent
                } else {
                    t.colour_text
                }),
            )
            .fill(true),
        )
        .into_element()
}

#[derive(PartialEq)]
pub struct Focus {
    pub at: Location,
}

impl Component for Focus {
    fn render(&self) -> impl IntoElement {
        let services = use_follow(&[Follow::Focus, Follow::Apps]);
        match self.at.sub.as_deref() {
            Some(sub) if sub.starts_with("mode/") => {
                return ModePage {
                    at: self.at.clone(),
                    name: sub["mode/".len()..].to_owned(),
                }
                .into_element();
            }
            _ => {}
        }
        let r = Rows::new(&self.at);
        let nav = Nav::get();
        let active = services.focus.read().state.active.clone();
        let mut names = vec![DO_NOT_DISTURB.to_owned(), GAME_MODE.to_owned()];
        names.extend(user_modes(&r));
        let rows: Vec<Element> = names
            .iter()
            .map(|name| {
                let on = active.as_deref() == Some(name.as_str());
                let schedules = r.list(&field(name, "schedules"));
                let value = if on {
                    "On".to_owned()
                } else if name == GAME_MODE && r.bool("focus.game-mode-auto") {
                    "When a game is in front".to_owned()
                } else if let Some(s) = schedules.first() {
                    describe_schedule(s)
                } else {
                    "Off".to_owned()
                };
                let at = self.at.clone();
                let sub = format!("mode/{name}");
                r.row(name, name.clone(), None)
                    .leading(badge(&symbol(&r, name), on, 28.))
                    .opens(Some(value), move |_| super::open(nav, &at, &sub))
                    .into_element()
            })
            .collect();
        let at = self.at.clone();
        rect()
            .width(Size::fill())
            .spacing(20.)
            .child(form::group(None, rows))
            .child(ui::foot(vec![(
                "Add Focus…".into(),
                EventHandler::new({
                    let at = at.clone();
                    move |_| super::open(nav, &at, "Add Focus…")
                }),
            )]))
            .maybe(self.at.sub.as_deref() == Some("Add Focus…"), |el| {
                el.child(AddFocus { at: at.clone() })
            })
            .into_element()
    }
}

#[derive(PartialEq)]
struct ModePage {
    at: Location,
    name: String,
}

impl Component for ModePage {
    fn render(&self) -> impl IntoElement {
        let services = Services::get();
        let r = Rows::new(&self.at);
        let nav = Nav::get();
        let desktop = r.desktop;
        let name = self.name.clone();
        let mut adding = use_state(|| None::<&'static str>);
        let mut editing = use_state(|| None::<usize>);
        let app_label = |id: &String| match services.app(id) {
            Some(app) => (app.name, Some(app.icon)),
            None => (id.clone(), Some(None)),
        };
        let allow_key = field(&name, "allow-apps");
        let allowed = r.list(&allow_key);
        let list_remove = |key: String, list: Vec<String>| {
            EventHandler::new(move |i: usize| {
                let mut next = list.clone();
                if i < next.len() {
                    next.remove(i);
                }
                desktop.set(key.clone(), Value::List(next));
            })
        };

        let automatic: Element = if name == GAME_MODE {
            let off = r.list("focus.games-off");
            let items = off
                .iter()
                .map(|id| match services.app(id) {
                    Some(app) => (app.name, Some(app.icon)),
                    None => (format!("{id} — Not installed"), Some(None)),
                })
                .collect();
            rect()
                .width(Size::fill())
                .spacing(20.)
                .child(form::group(
                    Some("Turn on automatically".into()),
                    vec![
                        r.switch(
                            "game-mode-auto",
                            "When a game is in front",
                            "focus.game-mode-auto",
                        )
                        .into_element(),
                    ],
                ))
                .child(ListEditor {
                    on_open: None,
                    on_move: None,
                    title: Some("Off for these games".into()),
                    items,
                    empty: "No games".into(),
                    on_add: EventHandler::new(move |_| adding.set(Some("games-off"))),
                    on_remove: list_remove("focus.games-off".into(), off),
                })
                .child(WhilePlaying {
                    at: self.at.clone(),
                })
                .into_element()
        } else {
            let schedules = r.list(&field(&name, "schedules"));
            let whiles = r.list(&field(&name, "while-apps"));
            let mut items: Vec<(String, Option<Option<std::path::PathBuf>>)> = schedules
                .iter()
                .map(|s| (describe_schedule(s), None))
                .collect();
            items.extend(
                whiles
                    .iter()
                    .map(|id| (format!("While {} is in front", app_label(id).0), None)),
            );
            let (skey, wkey) = (field(&name, "schedules"), field(&name, "while-apps"));
            let count = schedules.len();
            ListEditor {
                on_open: Some(EventHandler::new(move |i: usize| {
                    if i < count {
                        editing.set(Some(i));
                        adding.set(Some("automatic"));
                    }
                })),
                on_move: None,
                title: Some("Turn on automatically".into()),
                items,
                empty: "Never".into(),
                on_add: EventHandler::new(move |_| {
                    editing.set(None);
                    adding.set(Some("automatic"));
                }),
                on_remove: EventHandler::new(move |i: usize| {
                    if i < count {
                        let mut next = schedules.clone();
                        next.remove(i);
                        desktop.set(skey.clone(), Value::List(next));
                    } else {
                        let mut next = whiles.clone();
                        next.remove(i - count);
                        desktop.set(wkey.clone(), Value::List(next));
                    }
                }),
            }
            .into_element()
        };

        let builtin = name == DO_NOT_DISTURB || name == GAME_MODE;
        let adding_now = *adding.read();
        let picked = move |key: String| {
            EventHandler::new(move |id: String| {
                let mut next = r_list(desktop, &key);
                if !next.contains(&id) {
                    next.push(id);
                }
                desktop.set(key.clone(), Value::List(next));
                adding.set(None);
            })
        };
        rect()
            .width(Size::fill())
            .spacing(20.)
            .child(ui::sub_header(
                &symbol(&r, &name),
                &name,
                &format!("What gets through while {name} is on."),
            ))
            .child(ListEditor {
                on_open: None,
                on_move: None,
                title: Some("Allowed notifications".into()),
                items: allowed.iter().map(app_label).collect(),
                empty: "No apps".into(),
                on_add: EventHandler::new(move |_| adding.set(Some("allow"))),
                on_remove: list_remove(allow_key.clone(), allowed.clone()),
            })
            .child(form::group(
                None,
                vec![
                    r.switch_key(
                        "allow-critical",
                        "Allow time-sensitive notifications",
                        field(&name, "allow-critical"),
                        true,
                        true,
                    )
                    .into_element(),
                ],
            ))
            .child(automatic)
            .maybe(!builtin, |el| {
                el.child(ui::foot(vec![(
                    "Delete Focus".into(),
                    EventHandler::new(move |_| adding.set(Some("delete"))),
                )]))
            })
            .map(adding_now, |el, what| match what {
                "allow" => el.child(AppPicker {
                    refused: Vec::new(),
                    title: "Allow notifications from".into(),
                    on_pick: picked(field(&name, "allow-apps")),
                    on_cancel: EventHandler::new(move |_| adding.set(None)),
                }),
                "games-off" => el.child(AppPicker {
                    refused: Vec::new(),
                    title: "Game Mode stays off for".into(),
                    on_pick: picked("focus.games-off".into()),
                    on_cancel: EventHandler::new(move |_| adding.set(None)),
                }),
                "automatic" => el.child(AddAutomatic {
                    name: name.clone(),
                    editing: editing.read().and_then(|i| {
                        r.list(&field(&name, "schedules"))
                            .get(i)
                            .map(|s| (i, s.clone()))
                    }),
                    on_done: EventHandler::new(move |_| adding.set(None)),
                }),
                _ => el.child(ui::alert(
                    &format!("Are you sure you want to delete the Focus “{name}”?"),
                    "Its rules go with it. Notifications it held come through again.",
                    Vec::new(),
                    vec![
                        isle_ui::AlertButton::destructive(
                            "Delete",
                            EventHandler::new({
                                let name = name.clone();
                                move |_| {
                                    desktop.remove(format!("focus-mode[{name}]"));
                                    adding.set(None);
                                    nav.back();
                                }
                            }),
                        ),
                        ("Cancel".to_owned(), EventHandler::new(move |_| adding.set(None))).into(),
                    ],
                )),
            })
    }
}

const PAUSE: &str = "focus.game-mode-pause";
const SLOW_DOWN: &str = "focus.game-mode-slow-down";

/// Launchers, by the last part of their app id: their scope holds the games they start.
const LAUNCHERS: [&str; 5] = ["steam", "heroic", "hgl", "lutris", "gamescope"];

fn starts_games(id: &str) -> bool {
    let id = id.to_lowercase();
    let last = id.rsplit('.').next().unwrap_or(&id);
    LAUNCHERS.contains(&last)
}

/// `id` moved onto `to`'s list and off the other: added first, so it is never in neither.
fn hold_as(desktop: isle_app::Desktop, id: &str, to: &str) {
    let from = if to == PAUSE { SLOW_DOWN } else { PAUSE };
    let mut onto = r_list(desktop, to);
    if !onto.iter().any(|a| a == id) {
        onto.push(id.to_owned());
        desktop.set(to, Value::List(onto));
    }
    let off = r_list(desktop, from);
    if off.iter().any(|a| a == id) {
        let off = off.into_iter().filter(|a| a != id).collect();
        desktop.set(from, Value::List(off));
    }
}

/// Game Mode's While playing: each app paused or slowed down while a game is in front
/// (`p12b-game-mode-apps.md` choices 4, 5 and 15).
#[derive(PartialEq)]
struct WhilePlaying {
    at: Location,
}

impl Component for WhilePlaying {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let services = Services::get();
        let r = Rows::new(&self.at);
        let desktop = r.desktop;
        let mut selected = use_state(|| None::<String>);
        let mut adding = use_state(|| false);
        let pause = r.list(PAUSE);
        let slow = r.list(SLOW_DOWN);
        let outside = services.focus.read().state.outside.clone();
        let name = |id: &str| services.app(id).map_or_else(|| id.to_owned(), |a| a.name);
        let mut listed: Vec<(String, bool)> = pause
            .iter()
            .map(|id| (id.clone(), true))
            .chain(
                slow.iter()
                    .filter(|id| !pause.contains(id))
                    .map(|id| (id.clone(), false)),
            )
            .collect();
        listed.sort_by_key(|(id, _)| name(id).to_lowercase());
        let chosen = selected
            .read()
            .clone()
            .filter(|id| listed.iter().any(|(l, _)| l == id));

        let rows: Vec<Element> = if listed.is_empty() {
            vec![form::Row::new("No apps").enabled(false).into_element()]
        } else {
            listed
                .iter()
                .map(|(id, paused)| {
                    let on = chosen.as_deref() == Some(id.as_str());
                    let out = outside.contains(id);
                    let app = name(id);
                    let ink = if on {
                        t.colour_on_accent
                    } else if out {
                        t.colour_text_2
                    } else {
                        t.colour_text
                    };
                    let icon = services.app(id).and_then(|a| a.icon);
                    let pick = id.clone();
                    let set = id.clone();
                    rect()
                        .key(id.clone())
                        .width(Size::fill())
                        .min_height(Size::px(t.size_row))
                        .padding((if out { t.space_s } else { t.space_xs }, t.space_m))
                        .horizontal()
                        .content(Content::flex())
                        .cross_align(Alignment::Center)
                        .spacing(t.space_s)
                        .maybe(on, |el| el.background(colour(t.colour_accent)))
                        .a11y_role(AccessibilityRole::ListItem)
                        .a11y_alt(app.clone())
                        .on_press(move |_| selected.set(Some(pick.clone())))
                        .child(
                            rect()
                                .opacity(if out { 0.45 } else { 1. })
                                .child(ui::app_icon(icon, 20.)),
                        )
                        .child(
                            rect()
                                .width(Size::flex(1.))
                                .spacing(t.space_xxs)
                                .child(text::line(&theme, text::Style::Body, colour(ink), app.clone()))
                                .maybe(out, |el| {
                                    el.child(text::line(
                                        &theme,
                                        text::Style::Callout,
                                        colour(ink),
                                        format!("Open {app} from Isle to hold it back."),
                                    ))
                                }),
                        )
                        .child(
                            form::PopUp::new(
                                vec!["Pause".into(), "Slow down".into()],
                                if *paused { 0 } else { 1 },
                                format!("While playing, {app}"),
                                move |i: usize| {
                                    hold_as(desktop, &set, if i == 0 { PAUSE } else { SLOW_DOWN })
                                },
                            )
                            .enabled(!out),
                        )
                        .into_element()
                })
                .collect()
        };

        let tool = |glyph: &'static str, alt: &'static str, enabled: bool, f: EventHandler<()>| {
            rect()
                .width(Size::px(28.))
                .height(Size::px(24.))
                .center()
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(alt)
                .on_press(move |_| {
                    if enabled {
                        f.call(())
                    }
                })
                .child(Glyph::new(
                    glyph,
                    14.,
                    colour(if enabled {
                        t.colour_text
                    } else {
                        t.colour_text_disabled
                    }),
                ))
                .into_element()
        };
        let remove = chosen.clone();
        let refused: Vec<(String, String)> = services
            .apps
            .read()
            .state
            .iter()
            .filter_map(|app| {
                let why = if listed.iter().any(|(id, _)| *id == app.id) {
                    "Already held back"
                } else if app.game || r.list("windows.games").contains(&app.id) {
                    "A game"
                } else if starts_games(&app.id) {
                    "Starts games"
                } else {
                    return None;
                };
                Some((app.id.clone(), why.to_owned()))
            })
            .collect();
        rect()
            .width(Size::fill())
            .spacing(t.space_xs)
            .child(form::group(Some("While playing".into()), rows))
            .child(
                rect()
                    .horizontal()
                    .child(tool(
                        "plus",
                        "Add",
                        true,
                        EventHandler::new(move |_| adding.set(true)),
                    ))
                    .child(tool(
                        "minus",
                        "Remove",
                        remove.is_some(),
                        EventHandler::new(move |_| {
                            if let Some(id) = remove.clone() {
                                for key in [PAUSE, SLOW_DOWN] {
                                    let list = r_list(desktop, key);
                                    if list.contains(&id) {
                                        let next = list.into_iter().filter(|a| *a != id).collect();
                                        desktop.set(key, Value::List(next));
                                    }
                                }
                                selected.set(None);
                            }
                        }),
                    )),
            )
            .child(
                text::line(
                    &theme,
                    text::Style::Callout,
                    colour(t.colour_text_2),
                    "Paused apps stop until you switch to them or the game is no longer in \
                     front. An app playing or recording sound is set to Slow down instead.",
                )
                .max_lines(3)
                .width(Size::fill())
                .padding((0., t.space_m)),
            )
            .maybe(*adding.read(), |el| {
                el.child(AppPicker {
                    title: "Hold back while playing".into(),
                    refused,
                    on_pick: EventHandler::new(move |id: String| {
                        hold_as(desktop, &id, SLOW_DOWN);
                        adding.set(false);
                    }),
                    on_cancel: EventHandler::new(move |_| adding.set(false)),
                })
            })
    }
}

/// A list's value read outside a render, from the values the desktop last gave.
fn r_list(desktop: isle_app::Desktop, key: &str) -> Vec<String> {
    match desktop.values.peek().get(key) {
        Some(Value::List(l)) => l.clone(),
        _ => Vec::new(),
    }
}

/// The sheet behind Turn on automatically's +: a time, or an app in front.
#[derive(PartialEq)]
struct AddAutomatic {
    name: String,
    /// The schedule double-clicked, by its place in the list, to change.
    editing: Option<(usize, String)>,
    on_done: EventHandler<()>,
}

/// A schedule's times and days: `09:00-17:00 weekdays`.
pub fn split_schedule(text: &str) -> (String, String, String) {
    let mut words = text.split_whitespace();
    let span = words.next().unwrap_or_default();
    let (from, to) = span.split_once('-').unwrap_or((span, ""));
    (
        from.to_owned(),
        to.to_owned(),
        words.next().unwrap_or("every-day").to_owned(),
    )
}

impl Component for AddAutomatic {
    fn render(&self) -> impl IntoElement {
        let desktop = isle_app::Desktop::get();
        let mut kind = use_state(|| 0usize);
        let (first_from, first_to, first_days) = match &self.editing {
            Some((_, text)) => split_schedule(text),
            None => ("09:00".into(), "17:00".into(), "weekdays".into()),
        };
        let mut choices: Vec<(String, String)> = [
            ("every-day", "Every day"),
            ("weekdays", "Weekdays"),
            ("weekends", "Weekends"),
        ]
        .iter()
        .map(|(v, l)| ((*v).to_owned(), (*l).to_owned()))
        .collect();
        if !choices.iter().any(|(v, _)| *v == first_days) {
            choices.push((
                first_days.clone(),
                describe_schedule(&format!("00:00-00:01 {first_days}")).replace(" 00:00–00:01", ""),
            ));
        }
        let start = choices
            .iter()
            .position(|(v, _)| *v == first_days)
            .unwrap_or(1);
        let from = use_state(move || first_from);
        let to = use_state(move || first_to);
        let mut days = use_state(move || start);
        let editing = self.editing.as_ref().map(|(i, _)| *i);
        let name = self.name.clone();
        let done = self.on_done.clone();
        if *kind.read() == 1 {
            let done = done.clone();
            let key = field(&name, "while-apps");
            return AppPicker {
                refused: Vec::new(),
                title: "Turn on while this app is in front".into(),
                on_pick: EventHandler::new(move |id: String| {
                    let mut next = r_list(desktop, &key);
                    if !next.contains(&id) {
                        next.push(id);
                    }
                    desktop.set(key.clone(), Value::List(next));
                    done.call(());
                }),
                on_cancel: self.on_done.clone(),
            }
            .into_element();
        }
        let key = field(&name, "schedules");
        let values: Vec<String> = choices.iter().map(|(v, _)| v.clone()).collect();
        ui::sheet(
            400.,
            vec![
                form::Segmented::new(
                    vec!["Time".into(), "App".into()],
                    0,
                    "Turn on",
                    move |i: usize| kind.set(i),
                )
                .into_element(),
                form::group(
                    None,
                    vec![
                        form::Row::new("From")
                            .control(isle_ui::TextField::new(from, "From").width(Size::px(80.)))
                            .into_element(),
                        form::Row::new("To")
                            .control(isle_ui::TextField::new(to, "To").width(Size::px(80.)))
                            .into_element(),
                        form::Row::new("Days")
                            .control(form::PopUp::new(
                                choices.iter().map(|(_, l)| l.clone()).collect(),
                                *days.read(),
                                "Days",
                                move |i: usize| days.set(i),
                            ))
                            .into_element(),
                    ],
                )
                .into_element(),
            ],
            vec![
                ("Cancel".into(), self.on_done.clone()),
                (
                    if editing.is_some() { "Done" } else { "Add" }.into(),
                    EventHandler::new(move |_| {
                        let schedule = format!(
                            "{}-{} {}",
                            from.peek().trim(),
                            to.peek().trim(),
                            values[*days.peek()]
                        );
                        if isle_focus::Schedule::parse(&schedule).is_ok() {
                            let mut next = r_list(desktop, &key);
                            match editing.filter(|i| *i < next.len()) {
                                Some(i) => next[i] = schedule,
                                None => next.push(schedule),
                            }
                            desktop.set(key.clone(), Value::List(next));
                            done.call(());
                        }
                    }),
                ),
            ],
        )
    }
}

#[derive(PartialEq)]
struct AddFocus {
    at: Location,
}

impl Component for AddFocus {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let desktop = isle_app::Desktop::get();
        let nav = Nav::get();
        let name = use_state(String::new);
        let mut chosen = use_state(|| 0usize);
        let at = self.at.clone();
        let cancel = {
            let at = at.clone();
            EventHandler::new(move |_| super::close(nav, &at))
        };
        let grid = rect()
            .width(Size::fill())
            .horizontal()
            .spacing(t.space_s)
            .a11y_role(AccessibilityRole::RadioGroup)
            .a11y_alt("Symbol")
            .children(SYMBOLS.iter().enumerate().map(|(i, glyph)| {
                rect()
                    .key(i)
                    .a11y_role(AccessibilityRole::RadioButton)
                    .a11y_alt(*glyph)
                    .on_press(move |_| chosen.set(i))
                    .child(badge(glyph, *chosen.read() == i, 24.))
                    .into_element()
            }));
        let named = !name.read().trim().is_empty();
        ui::sheet(
            400.,
            vec![
                text::line(
                    &theme,
                    text::Style::Headline,
                    colour(t.colour_text),
                    "Add Focus",
                )
                .into_element(),
                form::group(
                    None,
                    vec![
                        form::Row::new("Name")
                            .control(
                                isle_ui::TextField::new(name, "Name")
                                    .placeholder("Reading")
                                    .width(Size::px(200.)),
                            )
                            .into_element(),
                    ],
                )
                .into_element(),
                grid.into_element(),
            ],
            vec![
                ("Cancel".into(), cancel),
                (
                    "Add".into(),
                    EventHandler::new(move |_| {
                        let new = name.peek().trim().to_owned();
                        if !named || new.contains(['[', ']', '"']) {
                            return;
                        }
                        desktop.set(
                            field(&new, "symbol"),
                            Value::Str(SYMBOLS[*chosen.peek()].to_owned()),
                        );
                        nav.replace(Location {
                            pane: at.pane.clone(),
                            sub: Some(format!("mode/{new}")),
                            row: None,
                        });
                    }),
                ),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_symbol_is_bundled() {
        for symbol in SYMBOLS {
            assert!(isle_ui::glyph_svg(symbol, true).is_some(), "{symbol}");
        }
    }

    #[test]
    fn a_schedule_splits_into_its_fields() {
        assert_eq!(
            split_schedule("22:00-07:00"),
            ("22:00".into(), "07:00".into(), "every-day".into())
        );
        assert_eq!(
            split_schedule("09:00-17:00 mon,wed"),
            ("09:00".into(), "17:00".into(), "mon,wed".into())
        );
    }

    #[test]
    fn schedules_read_as_their_rows_say() {
        assert_eq!(
            describe_schedule("09:00-17:00 weekdays"),
            "Weekdays 09:00–17:00"
        );
        assert_eq!(describe_schedule("22:00-07:00"), "Every day 22:00–07:00");
        assert_eq!(
            describe_schedule("10:00-12:00 mon,wed"),
            "Mon, Wed 10:00–12:00"
        );
    }
}
