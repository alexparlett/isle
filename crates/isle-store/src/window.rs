//! Store's window (`p14e-store.md`, board `p14e/store-1.html`): the sidebar, a toolbar with
//! Back and search, then the page.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    rc::Rc,
};

use freya::prelude::*;
use isle_app::{Chord, Command, Desktop, Menu, ToolbarExt};
use isle_catalog::catalogue::{Kind as Offered, Offer};
use isle_tokens::{Colour, Theme};
use isle_ui::{AppIcon, Button, Glyph, SearchField, button::Kind, colour, scroll_area, text, use_theme};
use serde_json::Value;

use crate::{
    data::{self, Ask, Event},
    installed::{App, Catalogue},
    pages::{self, Ctx, Sheet},
    plan::Plan,
};

#[derive(Clone, PartialEq)]
pub enum Page {
    Discover,
    Browse,
    Category(&'static str),
    Installed,
    Updates,
    Catalogue(Catalogue),
    App(Box<Offer>),
    /// A file Store was opened with, by the path it was opened as.
    File(PathBuf),
}

#[derive(Clone, PartialEq)]
pub struct StoreWindow;

pub fn hue(theme: &Theme, name: &str) -> Colour {
    let t = &theme.tokens;
    match name {
        "teal" => t.pane_teal,
        "blue" => t.pane_blue,
        "indigo" => t.pane_indigo,
        "purple" => t.pane_purple,
        _ => t.pane_grey,
    }
}

/// A catalogue's name in its hue, as every app and package wears it.
pub fn badge(theme: &Theme, catalogue: Catalogue) -> Element {
    let t = &theme.tokens;
    let ink = colour(hue(theme, catalogue.hue()));
    rect()
        .padding((1., t.space_xs))
        .corner_radius(999.)
        .border(
            Border::new()
                .fill(ink)
                .width(t.stroke_hairline)
                .alignment(BorderAlignment::Inner),
        )
        .child(
            text::line(theme, text::Style::Footnote, ink, catalogue.name())
                .font_weight(t.type_weight_semibold as i32),
        )
        .into_element()
}

/// Flathub's word that the developer publishes the app (B196).
pub fn verified(theme: &Theme) -> Element {
    let t = &theme.tokens;
    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(t.space_xxs)
        .a11y_role(AccessibilityRole::Label)
        .a11y_alt("Verified")
        .child(Glyph::new("check-circle-fill", 13., colour(t.colour_accent)))
        .child(text::line(theme, text::Style::Footnote, colour(t.colour_accent), "Verified"))
        .into_element()
}

fn icon(theme: &Theme, app: Option<&App>, size: f32) -> Element {
    let t = &theme.tokens;
    match app.and_then(|a| a.icon.clone()) {
        Some(path) => AppIcon::new(path, size).into_element(),
        None => rect()
            .width(Size::px(size))
            .height(Size::px(size))
            .corner_radius(size / 4.)
            .background(colour(t.colour_fill_strong))
            .center()
            .child(Glyph::new(
                "app-window",
                size * 0.5,
                colour(t.colour_text_2),
            ))
            .into_element(),
    }
}

/// The system's own row: a glyph where an app has its icon.
fn system_icon(theme: &Theme, size: f32) -> Element {
    let t = &theme.tokens;
    rect()
        .width(Size::px(size))
        .height(Size::px(size))
        .corner_radius(size / 4.)
        .background(colour(t.colour_fill_strong))
        .center()
        .child(Glyph::new("package", size * 0.5, colour(t.colour_accent)))
        .into_element()
}

/// One update: the app's icon, name and catalogue, the versions, and what can be done.
fn update_row(
    theme: &Theme,
    icon: Element,
    name: &str,
    catalogue: Catalogue,
    versions: String,
    trailing: Element,
    below: Option<Element>,
) -> Element {
    let t = &theme.tokens;
    let row = rect()
        .width(Size::fill())
        .horizontal()
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(t.space_m)
        .child(icon)
        .child(
            rect()
                .width(Size::flex(1.))
                .spacing(t.space_xxs)
                .child(
                    rect()
                        .horizontal()
                        .cross_align(Alignment::Center)
                        .spacing(t.space_s)
                        .child(text::line(
                            theme,
                            text::Style::Headline,
                            colour(t.colour_text),
                            name,
                        ))
                        .child(badge(theme, catalogue)),
                )
                .child(text::line(
                    theme,
                    text::Style::Callout,
                    colour(t.colour_text_2),
                    versions,
                )),
        )
        .child(trailing);
    rect()
        .width(Size::fill())
        .padding((t.space_m, 0.))
        .spacing(t.space_s)
        .border(
            Border::new()
                .fill(colour(t.colour_hairline))
                .width(BorderWidth {
                    top: 0.,
                    right: 0.,
                    bottom: t.stroke_hairline,
                    left: 0.,
                }),
        )
        .child(row)
        .maybe_child(below)
        .into_element()
}

/// The system row's packages under a disclosure triangle, each with the versions it moves between.
fn system_packages(theme: &Theme, repo: &[&Value], mut shown: State<bool>) -> Element {
    let t = &theme.tokens;
    let open = *shown.read();
    let toggle = rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(t.space_xs)
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt("Packages")
        .a11y_builder(move |node| node.set_expanded(open))
        .on_press(move |_| shown.set(!open))
        .child(Glyph::new(
            if open { "caret-down" } else { "caret-right" },
            t.size_glyph_small,
            colour(t.colour_text_2),
        ))
        .child(text::line(
            theme,
            text::Style::Callout,
            colour(t.colour_text_2),
            "Packages",
        ));
    let mut out = rect()
        .width(Size::fill())
        .padding((0., 0., 0., 48. + t.space_m))
        .spacing(t.space_xs)
        .child(toggle);
    if open {
        let mut sorted: Vec<&Value> = repo.to_vec();
        sorted.sort_by_key(|p| p["name"].as_str().unwrap_or_default().to_owned());
        let lines = sorted.into_iter().map(|p| {
            rect()
                .width(Size::fill())
                .horizontal()
                .content(Content::flex())
                .spacing(t.space_m)
                .child(rect().width(Size::flex(1.)).child(text::line(
                    theme,
                    text::Style::Callout,
                    colour(t.colour_text),
                    p["name"].as_str().unwrap_or_default(),
                )))
                .child(text::line(
                    theme,
                    text::Style::Callout,
                    colour(t.colour_text_2),
                    format!(
                        "{} → {}",
                        p["from"].as_str().unwrap_or_default(),
                        p["to"].as_str().unwrap_or_default()
                    ),
                ))
                .into_element()
        });
        out = out.child(
            rect()
                .width(Size::fill())
                .padding((t.space_s, t.space_m))
                .spacing(t.space_xxs)
                .corner_radius(t.radius_small)
                .background(colour(t.colour_window_sunken))
                .children(lines),
        );
    }
    out.into_element()
}

pub fn section(theme: &Theme, title: &str, trailing: Option<Element>) -> Element {
    let t = &theme.tokens;
    rect()
        .width(Size::fill())
        .padding((t.space_l, 0., t.space_xs, 0.))
        .horizontal()
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .border(
            Border::new()
                .fill(colour(t.colour_hairline))
                .width(BorderWidth {
                    top: 0.,
                    right: 0.,
                    bottom: t.stroke_hairline,
                    left: 0.,
                }),
        )
        .child(rect().width(Size::flex(1.)).child(text::line(
            theme,
            text::Style::Title3,
            colour(t.colour_text),
            title,
        )))
        .maybe_child(trailing)
        .into_element()
}

pub fn note(theme: &Theme, line: impl Into<String>) -> Element {
    let t = &theme.tokens;
    text::line(theme, text::Style::Callout, colour(t.colour_text_2), line).into_element()
}

/// The part of a run that is Store's: everything but Isle's own build.
fn store_run(status: &Value) -> Option<&Value> {
    let run = &status["progress"];
    let part = run["part"].as_str().unwrap_or_default();
    (["system", "flathub", "aur", "install", "remove", "appimage"]
        .iter()
        .any(|p| part.starts_with(p)))
    .then_some(run)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

fn pending<'a>(status: &'a Value, source: &str) -> Vec<&'a Value> {
    status["pending"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["source"] == source)
        .collect()
}

impl freya::prelude::App for StoreWindow {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let worker = isle_app::worker();
        let bus = isle_app::session_bus();
        let mut page = use_state(|| Page::Discover);
        let mut back = use_state(Vec::<Page>::new);
        let mut status = use_state(|| Value::Null);
        let mut apps = use_state(Vec::<App>::new);
        let mut failed = use_state(|| None::<String>);
        let mut offers = use_state(|| Rc::new(Vec::<Offer>::new()));
        let mut packages = use_state(|| Rc::new(HashSet::<String>::new()));
        let mut foreign = use_state(|| Rc::new(Vec::<(String, String)>::new()));
        let mut explicit = use_state(|| Rc::new(Vec::<(String, String)>::new()));
        let show_packages = use_state(|| false);
        let show_system = use_state(|| false);
        let mut core = use_state(|| Rc::new(HashSet::<String>::new()));
        let mut provided = use_state(|| Rc::new(HashMap::<String, String>::new()));
        let mut services = use_state(|| Rc::new(HashMap::<String, Vec<crate::services::Service>>::new()));
        let mut icons = use_state(|| Rc::new(HashMap::<PathBuf, Option<PathBuf>>::new()));
        let mut shots = use_state(|| Rc::new(HashMap::<String, Option<PathBuf>>::new()));
        let mut aur_found = use_state(|| Rc::new(None::<(String, Result<Vec<Offer>, String>)>));
        let mut plans = use_state(|| Rc::new(HashMap::<String, Plan>::new()));
        let mut sheet = use_state(|| None::<Sheet>);
        let mut images = use_state(HashMap::<String, data::Image>::new);
        let mut files = use_state(HashMap::<PathBuf, crate::file::FileRead>::new);
        let limit = use_state(|| pages::PAGE);
        let narrow = use_state(|| None::<Offered>);
        let narrowing = use_state(|| false);
        let aur_sort = use_state(pages::AurSort::default);
        let mut query = use_state(String::new);
        let opened_from = use_state(|| None::<String>);
        let reviewing = use_state(|| None::<String>);
        let asked = use_hook(|| Rc::new(RefCell::new(HashSet::<String>::new())));
        let requested = use_hook(|| Rc::new(RefCell::new(HashSet::<PathBuf>::new())));
        let shots_requested = use_hook(|| Rc::new(RefCell::new(HashSet::<String>::new())));
        let pending_get = use_hook(|| Rc::new(RefCell::new(None::<String>)));
        // Update Everything's parts still to run, one after another.
        let queue = use_hook(|| Rc::new(RefCell::new(VecDeque::<String>::new())));
        let (data, incoming) = use_hook(move || {
            let (data, rx) = data::start(&worker, bus);
            (data, Rc::new(RefCell::new(Some(rx))))
        });
        use_hook({
            let data = data.clone();
            let queue = queue.clone();
            let asked = asked.clone();
            let pending_get = pending_get.clone();
            move || {
                let Some(mut rx) = incoming.borrow_mut().take() else {
                    return;
                };
                spawn(async move {
                    use futures_util::StreamExt;
                    let mut was_running = false;
                    while let Some(event) = rx.next().await {
                        match event {
                            Event::Status(next) => {
                                let running = next["progress"]["state"] == "Running";
                                if was_running && !running {
                                    data.ask(Ask::Rescan);
                                    plans.set(Rc::new(HashMap::new()));
                                    services.set(Rc::new(HashMap::new()));
                                    asked.borrow_mut().clear();
                                    if next["progress"]["state"] == "Done"
                                        && let Some(part) = queue.borrow_mut().pop_front()
                                    {
                                        data.ask(Ask::Install(part));
                                    } else {
                                        queue.borrow_mut().clear();
                                    }
                                }
                                was_running = running;
                                status.set(next);
                            }
                            Event::Installed(list) => apps.set(list),
                            Event::Packages(set) => packages.set(Rc::new(set)),
                            Event::Foreign(list) => foreign.set(Rc::new(list)),
                            Event::Explicit(list) => explicit.set(Rc::new(list)),
                            Event::Core(set) => core.set(Rc::new(set)),
                            Event::Provided(map) => provided.set(Rc::new(map)),
                            Event::Services(package, found) => {
                                let mut all = (**services.read()).clone();
                                all.insert(package, found);
                                services.set(Rc::new(all));
                            }
                            Event::Images(found) => images.set(found),
                            Event::Offers(list) => offers.set(Rc::new(list)),
                            Event::Icons(made) => {
                                let mut all = (**icons.read()).clone();
                                all.extend(made);
                                icons.set(Rc::new(all));
                            }
                            Event::Shot(url, path) => {
                                let mut all = (**shots.read()).clone();
                                all.insert(url, path);
                                shots.set(Rc::new(all));
                            }
                            Event::Aur(term, got) => aur_found.set(Rc::new(Some((term, got)))),
                            Event::Plan(key, plan) => {
                                let waiting = pending_get.borrow().as_deref() == Some(key.as_str());
                                if waiting {
                                    *pending_get.borrow_mut() = None;
                                    let system_waiting = status.read()["pending"]
                                        .as_array()
                                        .is_some_and(|l| l.iter().any(|p| p["source"] == "Repositories"));
                                    let shown = sheet.read().clone();
                                    if let Some(Sheet::Get(o)) = shown
                                        && pages::get_key(&o) == key
                                        && pages::straight(&o, &plan, system_waiting)
                                    {
                                        sheet.set(None);
                                        data.ask(Ask::Install(plan.run_part(pages::install_part(&o))));
                                    }
                                }
                                let mut all = (**plans.read()).clone();
                                all.insert(key, plan);
                                plans.set(Rc::new(all));
                            }
                            Event::Failed(why) => failed.set(Some(why)),
                            Event::File(path, read) => {
                                let mut all = files.read().clone();
                                all.insert(path, read);
                                files.set(all);
                            }
                        }
                    }
                });
            }
        });

        let can_back = !back.read().is_empty();
        isle_app::use_commands(vec![
            Command::new("check", "Check for Updates", Menu::File, 1).chord(Chord::cmd('r')),
            Command::new("back", "Back", Menu::Go, 0)
                .chord(Chord::cmd('['))
                .enabled(can_back),
            Command::new("discover", "Discover", Menu::Go, 1).chord(Chord::cmd('1')),
            Command::new("browse", "Browse", Menu::Go, 1).chord(Chord::cmd('2')),
            Command::new("installed", "Installed", Menu::Go, 1).chord(Chord::cmd('3')),
            Command::new("updates", "Updates", Menu::Go, 1).chord(Chord::cmd('4')),
        ]);
        let desktop = Desktop::get();
        use_side_effect({
            let data = data.clone();
            move || {
                if desktop.commands.read().is_empty() {
                    return;
                }
                let mut queue = desktop.commands;
                for command in std::mem::take(&mut *queue.write()) {
                    let to = match command.as_str() {
                        "check" => {
                            data.ask(Ask::Check);
                            None
                        }
                        "back" => {
                            let last = back.write().pop();
                            if let Some(last) = last {
                                page.set(last);
                            }
                            None
                        }
                        "discover" => Some(Page::Discover),
                        "browse" => Some(Page::Browse),
                        "installed" => Some(Page::Installed),
                        "updates" => Some(Page::Updates),
                        _ => None,
                    };
                    if let Some(to) = to {
                        query.set(String::new());
                        back.set(Vec::new());
                        let mut narrow = narrow;
                        narrow.set(None);
                        page.set(to);
                    }
                }
            }
        });

        use_side_effect({
            let data = data.clone();
            move || {
                if desktop.requests.read().is_empty() {
                    return;
                }
                let mut requests = desktop.requests;
                let taken = std::mem::take(&mut *requests.write());
                let uris: Vec<&String> = taken
                    .iter()
                    .flat_map(|r| match r {
                        isle_app::Request::Open { uris, .. } => uris.iter().collect(),
                        _ => Vec::new(),
                    })
                    .collect();
                if uris.iter().any(|u| *u == crate::UPDATES) {
                    query.set(String::new());
                    back.set(Vec::new());
                    page.set(Page::Updates);
                }
                // The last file named is the page shown; each is read afresh.
                if let Some(path) = uris.iter().filter_map(|u| crate::file::path_of(u)).last() {
                    let mut all = files.read().clone();
                    all.insert(path.clone(), crate::file::FileRead::Reading);
                    files.set(all);
                    data.ask(Ask::ReadFile(path.clone()));
                    query.set(String::new());
                    let from = page.read().clone();
                    if from != Page::File(path.clone()) {
                        back.write().push(from);
                    }
                    page.set(Page::File(path));
                }
            }
        });

        let typed = query.read().trim().to_string();
        use_side_effect_with_deps(&typed, {
            let data = data.clone();
            move |typed: &String| {
                if typed.len() >= 2 {
                    data.ask(Ask::SearchAur(typed.clone()));
                }
            }
        });

        let s = status.read().clone();
        let installed = apps.read().clone();
        let by_id = |id: &str| {
            installed
                .iter()
                .find(|a| a.id == id || a.source == id)
                .cloned()
        };
        let flathub = pending(&s, "Flathub");
        let aur = pending(&s, "Aur");
        let repo = pending(&s, "Repositories");
        let system_waiting = !repo.is_empty();
        let system_apps = s["system"]["apps"].as_array().cloned().unwrap_or_default();
        let restart: Vec<String> = s["restart"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r.as_str().map(str::to_owned))
            .collect();
        let running = s["progress"]["state"] == "Running";
        let image_states = images.read().clone();
        let newer_images: Vec<(String, String)> = image_states
            .iter()
            .filter(|(_, i)| i.newer == Some(true))
            .map(|(id, i)| (id.clone(), format!("appimage:{}", i.path.display())))
            .collect();
        // The system's row and each of its apps' count as Store's updates.
        let system_count = if system_waiting { 1 + system_apps.len() } else { 0 };
        let store_count = system_count + flathub.len() + aur.len() + newer_images.len();

        let ask = {
            let data = data.clone();
            move |a: Ask| {
                let mut failed = failed;
                failed.set(None);
                data.ask(a);
            }
        };
        let update_button = |label: &'static str, part: String, enabled: bool, small: bool| {
            let ask = ask.clone();
            let b = Button::new(label).enabled(enabled && !running);
            let b = if small { b.small() } else { b };
            b.on_press(move |_| ask(Ask::Install(part.clone())))
                .into_element()
        };

        let ctx = Ctx {
            theme: theme.clone(),
            offers: offers.read().clone(),
            icons: icons.read().clone(),
            wanted: Rc::new(RefCell::new(Vec::new())),
            shots_wanted: Rc::new(RefCell::new(Vec::new())),
            apps: Rc::new(installed.clone()),
            packages: packages.read().clone(),
            foreign: foreign.read().clone(),
            explicit: explicit.read().clone(),
            show_packages,
            core: core.read().clone(),
            provided: provided.read().clone(),
            services: services.read().clone(),
            status: Rc::new(s.clone()),
            plans: plans.read().clone(),
            shots: shots.read().clone(),
            aur: aur_found.read().clone(),
            data: data.clone(),
            page,
            back,
            sheet,
            limit,
            failed,
            pending_get: pending_get.clone(),
            queue: queue.clone(),
            narrow,
            narrowing,
            aur_sort,
            opened_from,
            reviewing,
            query: typed.clone(),
            system_waiting,
            files: Rc::new(files.read().clone()),
        };
        let current = page.read().clone();
        let searching = !typed.is_empty()
            && !(matches!(current, Page::App(_))
                && opened_from.read().as_deref() == Some(typed.as_str()));
        let body: Vec<Element> = match current.clone() {
            _ if searching => ctx.search(&typed),
            Page::Discover => ctx.discover(),
            Page::Browse => ctx.browse(),
            Page::Category(key) => ctx.category(key),
            Page::Catalogue(c) => ctx.catalogue(c),
            Page::App(o) => ctx.app(&o, &asked),
            Page::File(path) => ctx.file(&path),
            Page::Installed => ctx.installed(),
            Page::Updates => {
                let mut out = Vec::new();
                // The system first, so the AUR builds against it; the AUR last, once reviewed.
                let everything: Vec<String> = [
                    system_waiting.then(|| "system".to_owned()),
                    (!flathub.is_empty()).then(|| "flathub".to_owned()),
                ]
                .into_iter()
                .flatten()
                .chain(newer_images.iter().map(|(_, part)| part.clone()))
                .collect();
                let aur_names: Vec<String> = aur
                    .iter()
                    .filter_map(|p| p["name"].as_str().map(str::to_owned))
                    .collect();
                let ctx_e = ctx.clone();
                let aur_e = aur_names.clone();
                out.push(
                    rect()
                        .width(Size::fill())
                        .horizontal()
                        .content(Content::flex())
                        .cross_align(Alignment::Center)
                        .child(rect().width(Size::flex(1.)).child(text::line(
                            &theme,
                            text::Style::Title,
                            colour(t.colour_text),
                            "Updates",
                        )))
                        .child(
                            Button::new("Update Everything")
                                .enabled((!everything.is_empty() || !aur_e.is_empty()) && !running)
                                .on_press(move |_| {
                                    if everything.iter().any(|p| p == "system") {
                                        ctx_e.update_system(everything.clone(), aur_e.clone());
                                    } else {
                                        ctx_e.run_parts(everything.clone(), aur_e.clone());
                                    }
                                }),
                        )
                        .into_element(),
                );
                out.push(note(
                    &theme,
                    match s["checked_at"].as_u64() {
                        Some(_) if s["checking"] == true => "Checking…".to_owned(),
                        Some(_) => "The system, Flathub, the AUR and AppImages".to_owned(),
                        None => "Not checked yet".to_owned(),
                    },
                ));
                if let Some(why) = failed.read().clone() {
                    out.push(
                        text::line(
                            &theme,
                            text::Style::Callout,
                            colour(t.colour_warn_text),
                            why,
                        )
                        .into_element(),
                    );
                }
                if let Some(run) = store_run(&s).filter(|r| r["state"] == "Running") {
                    let (done, total) = (
                        run["done"].as_u64().unwrap_or(0),
                        run["total"].as_u64().unwrap_or(0),
                    );
                    let ask_s = ask.clone();
                    out.push(
                        rect()
                            .width(Size::fill())
                            .spacing(t.space_xs)
                            .child(
                                rect()
                                    .width(Size::fill())
                                    .horizontal()
                                    .content(Content::flex())
                                    .cross_align(Alignment::Center)
                                    .child(rect().width(Size::flex(1.)).child(text::line(
                                        &theme,
                                        text::Style::Headline,
                                        colour(t.colour_text),
                                        if total > 0 {
                                            format!("Updating {} of {total}", done.min(total))
                                        } else {
                                            "Updating".to_owned()
                                        },
                                    )))
                                    .child(
                                        Button::new("Stop")
                                            .enabled(s["can_stop"] == true)
                                            .on_press(move |_| ask_s(Ask::Stop)),
                                    ),
                            )
                            .child(isle_ui::LevelBar {
                                level: if total > 0 {
                                    done as f32 / total as f32
                                } else {
                                    0.
                                },
                                track: colour(t.colour_fill_strong),
                                fill: colour(t.colour_accent),
                            })
                            .child(note(&theme, run["phase"].as_str().unwrap_or_default()))
                            .into_element(),
                    );
                }

                if let Some(run) = store_run(&s).filter(|r| {
                    r["state"] == "Failed" || r["state"] == "Refused" || r["state"] == "Stopped"
                }) {
                    let why = match run["state"].as_str() {
                        Some("Refused") => "Permission was not given. Nothing was changed.".to_owned(),
                        Some("Stopped") => "The update was stopped. Nothing more was installed.".to_owned(),
                        _ => run["reason"].as_str().unwrap_or("The update stopped.").to_owned(),
                    };
                    // a run that needs a fresh review fails the same way again
                    let again = run["state"] != "Stopped" && !why.contains("Get it again");
                    let part = run["part"].as_str().unwrap_or_default().to_owned();
                    let ask_a = ask.clone();
                    out.push(
                        rect()
                            .width(Size::fill())
                            .horizontal()
                            .content(Content::flex())
                            .cross_align(Alignment::Center)
                            .spacing(t.space_s)
                            .child(rect().width(Size::flex(1.)).child(text::line(
                                &theme,
                                text::Style::Callout,
                                colour(t.colour_warn_text),
                                why,
                            )))
                            .maybe_child(again.then(|| {
                                Button::new("Try Again")
                                    .small()
                                    .on_press(move |_| ask_a(Ask::Install(part.clone())))
                                    .into_element()
                            }))
                            .into_element(),
                    );
                }
                if !restart.is_empty() && !running {
                    let ask_r = ask.clone();
                    out.push(section(
                        &theme,
                        "Restart to finish updating",
                        Some(
                            Button::new("Restart…")
                                .kind(Kind::Default)
                                .small()
                                .on_press(move |_| ask_r(Ask::Restart))
                                .into_element(),
                        ),
                    ));
                    for why in &restart {
                        out.push(note(&theme, why.clone()));
                    }
                }

                // The system: everything pacman installs from Arch's and CachyOS's repositories.
                if system_waiting {
                    let system = &s["system"];
                    let ctx_s = ctx.clone();
                    out.push(section(
                        &theme,
                        "System",
                        Some(
                            Button::new("Update")
                                .enabled(!running)
                                .small()
                                .on_press(move |_| ctx_s.update_system(vec!["system".into()], Vec::new()))
                                .into_element(),
                        ),
                    ));
                    out.extend(ctx.notice_lines());
                    out.push(note(
                        &theme,
                        "Everything installed from Arch's and CachyOS's repositories updates together, apps included, so nothing is left half-updated.",
                    ));
                    let mut parts: Vec<String> = [
                        ("kernel", "Kernel"),
                        ("driver", "Graphics driver"),
                        ("mesa", "Graphics libraries"),
                    ]
                    .iter()
                    .filter_map(|(key, label)| {
                        system[*key]["to"].as_str().map(|to| format!("{label} {to}"))
                    })
                    .collect();
                    parts.push(plural(repo.len(), "package", "packages"));
                    let owes = system["kernel"].is_object() || system["driver"].is_object();
                    out.push(update_row(
                        &theme,
                        system_icon(&theme, 48.),
                        "Kernel, drivers and libraries",
                        Catalogue::Cachyos,
                        parts.join(" · "),
                        note(&theme, if owes { "Restart required" } else { "" }),
                        Some(system_packages(&theme, &repo, show_system)),
                    ));
                    for a in &system_apps {
                        let found = by_id(a["desktop"].as_str().unwrap_or_default())
                            .or_else(|| by_id(a["package"].as_str().unwrap_or_default()));
                        let name = found.as_ref().map(|f| f.name.clone()).unwrap_or_else(|| {
                            a["package"].as_str().unwrap_or_default().to_owned()
                        });
                        out.push(update_row(
                            &theme,
                            icon(&theme, found.as_ref(), 48.),
                            &name,
                            Catalogue::Cachyos,
                            format!(
                                "{} → {}",
                                a["from"].as_str().unwrap_or_default(),
                                a["to"].as_str().unwrap_or_default()
                            ),
                            note(&theme, "With the system"),
                            None,
                        ));
                    }
                }

                for (title, items, catalogue, part) in [
                    ("Flathub", &flathub, Catalogue::Flathub, "flathub"),
                    ("AUR", &aur, Catalogue::Aur, "aur"),
                ] {
                    if items.is_empty() {
                        continue;
                    }
                    let blocked = catalogue == Catalogue::Aur && system_waiting;
                    // The AUR's updates open their review; nothing from it builds unread.
                    let review = |label: &'static str, names: Vec<String>| {
                        let ctx = ctx.clone();
                        Button::new(label)
                            .enabled(!blocked && !running)
                            .small()
                            .on_press(move |_| ctx.update_aur(names.clone(), Vec::new()))
                            .into_element()
                    };
                    let all = if catalogue == Catalogue::Aur {
                        review("Update All", aur_names.clone())
                    } else {
                        update_button("Update All", part.to_owned(), !blocked, true)
                    };
                    out.push(section(&theme, title, Some(all)));
                    if blocked {
                        out.push(note(&theme, "Packages from the AUR are built against the system: update the system first."));
                    } else if catalogue == Catalogue::Aur {
                        out.push(note(
                            &theme,
                            "Built on this computer from community scripts.",
                        ));
                    }
                    for p in items {
                        let id = p["name"].as_str().unwrap_or_default();
                        let found = by_id(id);
                        let name = found
                            .as_ref()
                            .map(|f| f.name.clone())
                            .unwrap_or_else(|| id.to_owned());
                        out.push(update_row(
                            &theme,
                            icon(&theme, found.as_ref(), 48.),
                            &name,
                            catalogue,
                            format!(
                                "{} → {}",
                                p["from"].as_str().unwrap_or_default(),
                                p["to"].as_str().unwrap_or_default()
                            ),
                            if catalogue == Catalogue::Aur {
                                review("Update", vec![id.to_owned()])
                            } else {
                                update_button("Update", format!("{part}:{id}"), !blocked, true)
                            },
                            None,
                        ));
                    }
                }

                // Only images with a newer build; the rest have nothing to do here.
                let images: Vec<(App, String)> = installed
                    .iter()
                    .filter(|a| a.catalogue == Catalogue::AppImages)
                    .filter_map(|a| {
                        newer_images
                            .iter()
                            .find(|(id, _)| *id == a.id)
                            .map(|(_, part)| (a.clone(), part.clone()))
                    })
                    .collect();
                if !images.is_empty() {
                    out.push(section(&theme, "AppImages", None));
                    for (a, part) in &images {
                        out.push(update_row(
                            &theme,
                            icon(&theme, Some(a), 48.),
                            &a.name,
                            Catalogue::AppImages,
                            a.summary.clone(),
                            update_button("Update", part.clone(), true, true),
                            None,
                        ));
                    }
                }

                // What IgnorePkg holds back, said so it isn't mistaken for missing (B196).
                let held = s["held"].as_array().cloned().unwrap_or_default();
                if !held.is_empty() {
                    out.push(section(&theme, "Held Back", None));
                    out.push(note(&theme, "pacman.conf's IgnorePkg keeps these at the version installed. Remove them from it to update them."));
                    for p in &held {
                        let name = p["name"].as_str().unwrap_or_default();
                        let catalogue = if p["source"] == "Aur" { Catalogue::Aur } else { Catalogue::Cachyos };
                        out.push(update_row(
                            &theme,
                            system_icon(&theme, 48.),
                            name,
                            catalogue,
                            format!(
                                "{} → {}",
                                p["from"].as_str().unwrap_or_default(),
                                p["to"].as_str().unwrap_or_default()
                            ),
                            note(&theme, "Held back"),
                            None,
                        ));
                    }
                }

                if store_count == 0 && restart.is_empty() && !running {
                    let ask_c = ask.clone();
                    out.push(
                        rect()
                            .width(Size::fill())
                            .padding((t.space_xxl, 0.))
                            .cross_align(Alignment::Center)
                            .spacing(t.space_s)
                            .child(if s["checked_at"].is_u64() {
                                Glyph::new("check", 40., colour(t.colour_ok))
                            } else {
                                Glyph::new("arrow-circle-up", 40., colour(t.colour_text_2))
                            })
                            .child(text::line(
                                &theme,
                                text::Style::Title2,
                                colour(t.colour_text),
                                if s["checked_at"].is_u64() {
                                    "Everything is up to date"
                                } else {
                                    "Updates haven't been checked yet"
                                },
                            ))
                            .child(Button::new("Check Now").on_press(move |_| ask_c(Ask::Check)))
                            .into_element(),
                    );
                }
                out
            }
        };

        // The icons and screenshots this render drew without, asked for once each.
        let icons_wanted: Vec<PathBuf> = ctx
            .wanted
            .borrow_mut()
            .drain(..)
            .filter(|p| requested.borrow_mut().insert(p.clone()))
            .collect();
        for chunk in icons_wanted.chunks(8) {
            data.ask(Ask::Icons(chunk.to_vec()));
        }
        let shots_wanted: Vec<String> = ctx
            .shots_wanted
            .borrow_mut()
            .drain(..)
            .filter(|u| shots_requested.borrow_mut().insert(u.clone()))
            .collect();
        if !shots_wanted.is_empty() {
            data.ask(Ask::Shots(shots_wanted));
        }

        let lit = match &current {
            Page::Category(_) => Some(Page::Browse),
            Page::App(_) => None,
            p => Some(p.clone()),
        };
        let side_row = |p: Page, label: &'static str, glyph: &'static str, count: usize| {
            let selected = !searching && lit.as_ref() == Some(&p);
            let (fill, ink) = if selected {
                (Some(t.colour_accent), t.colour_on_accent)
            } else {
                (None, t.colour_text)
            };
            rect()
                .width(Size::fill())
                .height(Size::px(t.size_row))
                .padding((0., t.space_s))
                .horizontal()
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .spacing(t.space_s)
                .corner_radius(t.radius_row)
                .map(fill, |el, f| el.background(colour(f)))
                .a11y_role(AccessibilityRole::ListItem)
                .a11y_alt(label)
                .on_press(move |_| {
                    query.set(String::new());
                    back.set(Vec::new());
                    let mut limit = limit;
                    limit.set(pages::PAGE);
                    // Search from a catalogue's page searches that catalogue (B194).
                    let mut narrow = narrow;
                    narrow.set(match &p {
                        Page::Catalogue(Catalogue::Flathub) => Some(Offered::Flathub),
                        Page::Catalogue(Catalogue::Aur) => Some(Offered::Aur),
                        _ => None,
                    });
                    page.set(p.clone());
                })
                .child(Glyph::new(
                    glyph,
                    t.size_glyph,
                    colour(if selected { ink } else { t.colour_accent }),
                ))
                .child(rect().width(Size::flex(1.)).child(text::line(
                    &theme,
                    text::Style::Body,
                    colour(ink),
                    label,
                )))
                .maybe_child((count > 0).then(|| {
                    text::line(
                        &theme,
                        text::Style::Subheadline,
                        colour(ink),
                        count.to_string(),
                    )
                    .into_element()
                }))
                .into_element()
        };
        let heading = |words: &'static str| {
            rect()
                .padding((t.space_l, t.space_s, t.space_xxs, t.space_s))
                .child(text::line(
                    &theme,
                    text::Style::Footnote,
                    colour(t.colour_text_2),
                    words,
                ))
                .into_element()
        };
        // Glass on the compositor's blur; solid without it or under Reduce Transparency.
        let glass = isle_app::blurs() && !theme.appearance.reduce_transparency;
        let sidebar = rect()
            .width(Size::px(t.size_sidebar))
            .height(Size::fill())
            .background(colour(if glass { t.material_glass } else { t.colour_sidebar }))
            .padding((t.size_toolbar, t.space_s, t.space_s, t.space_s))
            .spacing(t.space_xxs)
            .a11y_role(AccessibilityRole::List)
            .child(side_row(Page::Discover, "Discover", "diamond", 0))
            .child(side_row(Page::Browse, "Browse", "squares-four", 0))
            .child(side_row(Page::Installed, "Installed", "app-window", 0))
            .child(side_row(
                Page::Updates,
                "Updates",
                "download-simple",
                store_count,
            ))
            .child(heading("Catalogues"))
            .child(side_row(
                Page::Catalogue(Catalogue::Flathub),
                "Flathub",
                "stack",
                0,
            ))
            .child(side_row(Page::Catalogue(Catalogue::Aur), "AUR", "users", 0))
            .child(side_row(
                Page::Catalogue(Catalogue::AppImages),
                "AppImages",
                "folder",
                0,
            ));
        let can_go_back = !back.read().is_empty();
        let toolbar = rect()
            .width(Size::fill())
            .height(Size::px(t.size_toolbar))
            // The lights are over the sidebar; Back lines up with the page's own edge.
            .padding((0., t.space_l, 0., t.space_xxl))
            .horizontal()
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .child(
                Button::icon("caret-left", "Back")
                    .enabled(can_go_back)
                    .on_press(move |_| {
                        let last = back.write().pop();
                        if let Some(last) = last {
                            page.set(last);
                        }
                    }),
            )
            .child(rect().width(Size::flex(1.)))
            .child(SearchField {
                value: query.into_writable(),
                placeholder: match *narrow.read() {
                    Some(Offered::Flathub) => "Search Flathub",
                    Some(Offered::Aur) => "Search the AUR",
                    _ => "Search",
                }
                .into(),
                width: 240.,
                focus: false,
            })
            .toolbar();
        let shown_sheet = sheet.read().clone().map(|sh| ctx.sheet(&sh));
        let content = rect()
            .width(Size::flex(1.))
            .height(Size::fill())
            .background(colour(t.colour_window))
            .child(toolbar)
            .child(
                scroll_area(&theme)
                    .width(Size::fill())
                    .height(Size::fill())
                    .child(
                        rect()
                            .width(Size::fill())
                            .padding((0., t.space_xxl, t.space_xxl, t.space_xxl))
                            .spacing(t.space_s)
                            .children(body),
                    ),
            );
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .horizontal()
            .content(Content::flex())
            .child(sidebar)
            .child(content)
            .maybe_child(shown_sheet)
    }
}
