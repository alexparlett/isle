//! Store's pages to pick new apps (`p14e-store.md` choices 4–11): Discover, Browse and its
//! categories, a page per catalogue, search, an app's page, and the Get and Remove sheets.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
};

use freya::prelude::*;
use isle_catalog::catalogue::{Kind, Offer};
use isle_tokens::Theme;
use isle_ui::{AppIcon, Button, Glyph, button::Kind as ButtonKind, colour, text};
use serde_json::Value;

use crate::scan::Level;
use crate::{
    data::{Ask, Data},
    installed::{App, Catalogue},
    plan::{self, Plan},
    window::{Page, badge, hue, note, section},
};

/// Browse's categories: a key, the name, the glyph and the AppStream categories in it.
pub const CATEGORIES: &[(&str, &str, &str, &[&str])] = &[
    ("games", "Games", "game-controller", &["Game"]),
    ("create", "Creativity", "shapes", &["Graphics"]),
    (
        "media",
        "Music & Video",
        "film-strip",
        &["AudioVideo", "Audio", "Video"],
    ),
    ("develop", "Development", "code", &["Development"]),
    ("work", "Productivity", "briefcase", &["Office"]),
    ("internet", "Internet", "globe", &["Network"]),
    (
        "learn",
        "Education & Science",
        "book-open",
        &["Education", "Science"],
    ),
    ("utilities", "Utilities", "gear-six", &["Utility"]),
    ("system", "System", "desktop-tower", &["System", "Settings"]),
];

/// Discover's features, a list Isle ships: a catalogue and what installs the app.
const FEATURED: &[(Kind, &str)] = &[
    (Kind::Cachyos, "steam"),
    (Kind::Cachyos, "heroic-games-launcher"),
    (Kind::Cachyos, "krita"),
    (Kind::Cachyos, "blender"),
    (Kind::Cachyos, "obs-studio"),
    (Kind::Cachyos, "lutris"),
    (Kind::Cachyos, "gimp"),
    (Kind::Cachyos, "kdenlive"),
    (Kind::Cachyos, "inkscape"),
];

/// A page shows this many apps before Show More.
pub const PAGE: usize = 60;

pub fn catalogue_of(kind: Kind) -> Catalogue {
    match kind {
        Kind::Cachyos => Catalogue::Cachyos,
        Kind::Flathub => Catalogue::Flathub,
        Kind::Aur => Catalogue::Aur,
        Kind::AppImage => Catalogue::AppImages,
    }
}

pub fn word(kind: Kind) -> &'static str {
    match kind {
        Kind::Cachyos => "cachyos",
        Kind::Flathub => "flathub",
        Kind::Aur => "aur",
        Kind::AppImage => "appimage",
    }
}

pub fn key(o: &Offer) -> String {
    format!("{}:{}", word(o.kind), o.install)
}

pub fn get_key(o: &Offer) -> String {
    format!("get:{}", key(o))
}

pub fn remove_key(o: &Offer) -> String {
    format!("remove:{}", key(o))
}

/// The same app in another catalogue: AppStream ids without `.desktop`, else the name.
fn same_app(a: &Offer, b: &Offer) -> bool {
    let id = |o: &Offer| o.id.trim_end_matches(".desktop").to_lowercase();
    (a.kind != Kind::Aur && b.kind != Kind::Aur && id(a) == id(b))
        || a.name.to_lowercase() == b.name.to_lowercase()
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AurSort {
    #[default]
    Votes,
    Popularity,
    Updated,
}

impl AurSort {
    pub fn name(self) -> &'static str {
        match self {
            AurSort::Votes => "Votes",
            AurSort::Popularity => "Popularity",
            AurSort::Updated => "Last Updated",
        }
    }
}

/// The AUR's results for `term`: the package named as typed first, then by `by`, most first.
pub fn sort_aur(list: &mut [&Offer], term: &str, by: AurSort) {
    let key = |o: &Offer| {
        let f = o.aur.clone().unwrap_or_default();
        match by {
            AurSort::Votes => f.votes as f64,
            AurSort::Popularity => f.popularity,
            AurSort::Updated => f.last_modified as f64,
        }
    };
    list.sort_by(|a, b| {
        (b.install == term)
            .cmp(&(a.install == term))
            .then(key(b).total_cmp(&key(a)))
    });
}

/// Get goes straight to its run, with no sheet, when the app brings nothing else and nothing
/// needs saying first.
pub fn straight(o: &Offer, plan: &Plan, system_waiting: bool) -> bool {
    plan.refused.is_none()
        && plan.note.is_none()
        && plan.others(&o.install) == 0
        && plan.replaces.is_empty()
        && !(o.kind == Kind::Cachyos && system_waiting)
}

pub fn install_part(o: &Offer) -> String {
    format!("install:{}:{}", word(o.kind), o.install)
}

#[derive(Clone, PartialEq)]
pub enum Sheet {
    Get(Offer),
    Remove(Offer),
    /// AUR packages to update, reviewed before they are built; `then` are the parts Update
    /// Everything runs before them.
    UpdateAur { names: Vec<String>, then: Vec<String> },
    /// CachyOS's update notice before `parts`, which update the system; `aur` are reviewed
    /// after it, when Update Everything has any.
    Notice { parts: Vec<String>, aur: Vec<String> },
}

pub fn update_key(names: &[String]) -> String {
    format!("update:aur:{}", names.join(","))
}

/// The AUR run an update review starts: one package, or all of them.
pub fn update_part(names: &[String]) -> String {
    match names {
        [one] => format!("aur:{one}"),
        _ => "aur".into(),
    }
}

/// An offer for an app installed with no catalogue entry, so its page can still be shown.
pub fn offer_for(app: &App) -> Offer {
    let kind = match app.catalogue {
        Catalogue::Flathub => Kind::Flathub,
        Catalogue::Aur => Kind::Aur,
        Catalogue::AppImages => Kind::AppImage,
        _ => Kind::Cachyos,
    };
    let mut o = bare(kind, &app.source, &app.summary);
    o.id = app.id.clone();
    o.name = app.name.clone();
    o
}

/// An offer known only by its package or app id.
pub fn bare(kind: Kind, install: &str, summary: &str) -> Offer {
    Offer {
        kind,
        id: install.to_string(),
        install: install.to_string(),
        name: install.to_string(),
        summary: summary.to_string(),
        description: Vec::new(),
        icon: None,
        categories: Vec::new(),
        screenshots: Vec::new(),
        licence: None,
        homepage: None,
        developer: None,
        version: None,
        aur: None,
        app: true,
        verified: false,
    }
}

/// What every page reads.
#[derive(Clone)]
pub struct Ctx {
    pub theme: Rc<Theme>,
    pub offers: Rc<Vec<Offer>>,
    pub icons: Rc<HashMap<PathBuf, Option<PathBuf>>>,
    /// Catalogue icons a page drew without a drawable copy yet.
    pub wanted: Rc<RefCell<Vec<PathBuf>>>,
    pub shots_wanted: Rc<RefCell<Vec<String>>>,
    pub apps: Rc<Vec<App>>,
    pub packages: Rc<HashSet<String>>,
    /// The AUR's packages installed, with their versions.
    pub foreign: Rc<Vec<(String, String)>>,
    /// The packages installed on purpose, with their versions.
    pub explicit: Rc<Vec<(String, String)>>,
    /// Installed shows packages, not apps.
    pub show_packages: State<bool>,
    /// The packages Store offers no Remove for.
    pub core: Rc<HashSet<String>>,
    /// Names no installed package has but one provides, with the package providing each.
    pub provided: Rc<HashMap<String, String>>,
    /// The services each installed package ships, once asked for.
    pub services: Rc<HashMap<String, Vec<crate::services::Service>>>,
    pub status: Rc<Value>,
    pub plans: Rc<HashMap<String, Plan>>,
    /// Screenshots fetched, or `None` for one that could not be.
    pub shots: Rc<HashMap<String, Option<PathBuf>>>,
    pub aur: Rc<Option<(String, Result<Vec<Offer>, String>)>>,
    pub data: Data,
    pub page: State<Page>,
    pub back: State<Vec<Page>>,
    pub sheet: State<Option<Sheet>>,
    pub limit: State<usize>,
    pub failed: State<Option<String>>,
    /// The Get whose plan, when it comes, may start the run with no sheet.
    pub pending_get: Rc<RefCell<Option<String>>>,
    /// Update Everything's parts still to run, one after another.
    pub queue: Rc<RefCell<std::collections::VecDeque<String>>>,
    pub narrow: State<Option<Kind>>,
    /// The search an app's page was opened from: a new one shows results again.
    pub opened_from: State<Option<String>>,
    /// The AUR script Get's sheet shows open.
    pub reviewing: State<Option<String>>,
    pub query: String,
    pub narrowing: State<bool>,
    /// How the AUR's results are ordered, after the one named as typed.
    pub aur_sort: State<AurSort>,
    pub system_waiting: bool,
    /// The files Store was opened with, by the path each was opened as.
    pub files: Rc<HashMap<PathBuf, crate::file::FileRead>>,
}

impl Ctx {
    pub fn go(&self, to: Page) {
        let (mut page, mut back, mut limit) = (self.page, self.back, self.limit);
        let from = page.read().clone();
        if from != to {
            if matches!(to, Page::App(_)) {
                let mut opened = self.opened_from;
                opened.set(Some(self.query.clone()));
            }
            back.write().push(from);
            page.set(to);
            limit.set(PAGE);
        }
    }

    pub fn ask(&self, ask: Ask) {
        let mut failed = self.failed;
        failed.set(None);
        self.data.ask(ask);
    }

    pub fn find(&self, kind: Kind, install: &str) -> Option<&Offer> {
        self.offers
            .iter()
            .find(|o| o.kind == kind && o.install == install)
    }

    /// The installed app an offer is: by its desktop entry, else by its package.
    pub fn installed_app(&self, o: &Offer) -> Option<&App> {
        let catalogue = catalogue_of(o.kind);
        let bare = |id: &str| id.trim_end_matches(".desktop").to_string();
        let ours = |a: &&App| match o.kind {
            Kind::Flathub => a.catalogue == catalogue && (a.id == o.install || a.source == o.install),
            _ => a.source == o.install,
        };
        self.apps
            .iter()
            .filter(ours)
            .find(|a| bare(&a.id) == bare(&o.id))
            .or_else(|| self.apps.iter().find(ours))
    }

    pub fn is_installed(&self, o: &Offer) -> bool {
        match o.kind {
            Kind::Flathub | Kind::AppImage => self.installed_app(o).is_some(),
            _ => self.packages.contains(&o.install),
        }
    }

    /// The installed package that stands in for `o`'s, as `gvim` does for `vim`.
    pub fn provider(&self, o: &Offer) -> Option<&String> {
        matches!(o.kind, Kind::Cachyos | Kind::Aur)
            .then(|| self.provided.get(&o.install))
            .flatten()
            .filter(|_| !self.packages.contains(&o.install))
    }

    /// The run working on `o`, Get's or Remove's: its fraction done.
    fn busy(&self, o: &Offer) -> Option<(bool, f32)> {
        let run = &self.status["progress"];
        if run["state"] != "Running" {
            return None;
        }
        let part = run["part"].as_str().unwrap_or_default();
        let part = part.split(';').next().unwrap_or(part);
        let part = part.replace("+updates", "").replace("+replace", "");
        let w = word(o.kind);
        let installing = part == format!("install:{w}:{}", o.install);
        let removing = part == format!("remove:{w}:{}", o.install);
        if !installing && !removing {
            return None;
        }
        let (done, total) = (
            run["done"].as_u64().unwrap_or(0),
            run["total"].as_u64().unwrap_or(0),
        );
        Some((
            installing,
            if total > 0 {
                done as f32 / total as f32
            } else {
                0.
            },
        ))
    }

    fn running(&self) -> bool {
        self.status["progress"]["state"] == "Running"
    }

    pub fn icon(&self, o: &Offer, size: f32) -> Element {
        if let Some(path) = self.installed_app(o).and_then(|a| a.icon.clone()) {
            return AppIcon::new(path, size).into_element();
        }
        if let Some(src) = &o.icon {
            match self.icons.get(src) {
                Some(Some(path)) => return AppIcon::new(path.clone(), size).into_element(),
                Some(None) => {}
                None => self.wanted.borrow_mut().push(src.clone()),
            }
        }
        placeholder(&self.theme, o.kind, size)
    }

    /// Get, Open, or the run working on it.
    pub fn get_button(&self, o: &Offer, small: bool) -> Element {
        let t = &self.theme.tokens;
        if let Some((installing, level)) = self.busy(o) {
            return rect()
                .width(Size::px(if small { 72. } else { 120. }))
                .spacing(t.space_xxs)
                .child(note(
                    &self.theme,
                    if installing { "Installing…" } else { "Removing…" },
                ))
                .child(isle_ui::LevelBar {
                    level,
                    track: colour(t.colour_fill_strong),
                    fill: colour(t.colour_accent),
                })
                .into_element();
        }
        if let Some(p) = self.provider(o) {
            return note(&self.theme, format!("Installed through {p}"));
        }
        let b = if self.is_installed(o) {
            match self.installed_app(o) {
                Some(app) => {
                    let (ctx, id) = (self.clone(), app.id.clone());
                    Button::new("Open").on_press(move |_| ctx.ask(Ask::Launch(id.clone())))
                }
                None => return note(&self.theme, "Installed"),
            }
        } else {
            let (ctx, offer) = (self.clone(), o.clone());
            Button::new("Get")
                .kind(ButtonKind::Default)
                .enabled(!self.running())
                .on_press(move |_| ctx.get(&offer))
        };
        if small { b.small() } else { b }.into_element()
    }

    /// Get: straight to the run when it brings nothing else, else the sheet listing it.
    pub fn get(&self, o: &Offer) {
        let k = get_key(o);
        match self.plans.get(&k) {
            Some(p) if straight(o, p, self.system_waiting) => {
                self.ask(Ask::Install(install_part(o)));
                return;
            }
            Some(_) => {}
            None => {
                *self.pending_get.borrow_mut() = Some(k.clone());
                self.ask(Ask::PlanGet(k, o.clone()));
            }
        }
        let mut sheet = self.sheet;
        sheet.set(Some(Sheet::Get(o.clone())));
    }

    /// CachyOS's update notice not yet accepted.
    pub fn notice(&self) -> Option<String> {
        self.status["notice"]["body"].as_str().map(str::to_owned)
    }

    /// What a system update says first: the notice, or that it couldn't be read.
    pub fn notice_lines(&self) -> Vec<Element> {
        let theme = &self.theme;
        match self.notice() {
            Some(body) => vec![warning(theme, &format!("CachyOS's update notice: {body}"))],
            None if self.status["notice_failed"] == true => vec![note(
                theme,
                "CachyOS's update notice couldn't be read. If one is published, the update accepts it unseen.",
            )],
            None => Vec::new(),
        }
    }

    /// Runs `parts` one after another; with `aur`, their review comes first and they run
    /// before its build.
    pub fn run_parts(&self, parts: Vec<String>, aur: Vec<String>) {
        if !aur.is_empty() {
            self.update_aur(aur, parts);
            return;
        }
        let mut parts: std::collections::VecDeque<String> = parts.into();
        if let Some(first) = parts.pop_front() {
            *self.queue.borrow_mut() = parts;
            self.ask(Ask::Install(first));
        }
    }

    /// A system update: through the notice's sheet when one is waiting.
    pub fn update_system(&self, parts: Vec<String>, aur: Vec<String>) {
        if self.notice().is_some() {
            let mut sheet = self.sheet;
            sheet.set(Some(Sheet::Notice { parts, aur }));
        } else {
            self.run_parts(parts, aur);
        }
    }

    /// Update's review of AUR packages: the sheet, and the plan of what changed in each.
    pub fn update_aur(&self, names: Vec<String>, then: Vec<String>) {
        let key = update_key(&names);
        if !self.plans.contains_key(&key) {
            let installed = self.status["pending"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|p| p["source"] == "Aur")
                .filter_map(|p| Some((p["name"].as_str()?.to_owned(), p["from"].as_str()?.to_owned())))
                .filter(|(n, _)| names.contains(n))
                .collect();
            self.ask(Ask::PlanUpdate(key, names.clone(), installed));
        }
        let mut sheet = self.sheet;
        sheet.set(Some(Sheet::UpdateAur { names, then }));
    }

    /// Asks for `o`'s plan once.
    /// The services an installed package ships, each with Start when it isn't on (B197).
    fn services_of(&self, o: &Offer, asked: &RefCell<HashSet<String>>, out: &mut Vec<Element>) {
        if !matches!(o.kind, Kind::Cachyos | Kind::Aur) || !self.packages.contains(&o.install) {
            return;
        }
        let Some(list) = self.services.get(&o.install) else {
            if asked.borrow_mut().insert(format!("services:{}", o.install)) {
                self.data.ask(Ask::Services(o.install.clone()));
            }
            return;
        };
        if list.is_empty() {
            return;
        }
        let theme = &self.theme;
        let t = &theme.tokens;
        out.push(section(theme, "Background Services", None));
        for s in list {
            let when = if s.user { "login" } else { "startup" };
            let state = if s.enabled { format!("Starts at {when}") } else { "Off".to_owned() };
            let start = (!s.enabled).then(|| {
                let (ctx, package, unit, user) = (self.clone(), o.install.clone(), s.unit.clone(), s.user);
                Button::new(format!("Start Now and at {}", if s.user { "Login" } else { "Startup" }))
                    .small()
                    .enabled(!self.running())
                    .on_press(move |_| ctx.ask(Ask::StartService(package.clone(), unit.clone(), user)))
                    .into_element()
            });
            out.push(
                rect()
                    .width(Size::fill())
                    .horizontal()
                    .content(Content::flex())
                    .cross_align(Alignment::Center)
                    .spacing(t.space_m)
                    .padding((t.space_xs, 0.))
                    .border(hairline_below(theme))
                    .child(
                        rect()
                            .width(Size::flex(1.))
                            .spacing(t.space_xxs)
                            .child(text::line(
                                theme,
                                text::Style::Body,
                                colour(t.colour_text),
                                if s.description.is_empty() { s.unit.clone() } else { s.description.clone() },
                            ))
                            .child(note(theme, format!("{} · {state}", s.unit))),
                    )
                    .maybe_child(start)
                    .into_element(),
            );
        }
    }

    pub fn want_plan(&self, o: &Offer, asked: &RefCell<HashSet<String>>) {
        let k = get_key(o);
        if !self.plans.contains_key(&k) && asked.borrow_mut().insert(k.clone()) {
            self.data.ask(Ask::PlanGet(k, o.clone()));
        }
    }

    fn open(&self, o: &Offer) -> impl Fn(Event<PressEventData>) + 'static {
        let (ctx, to) = (self.clone(), Page::App(Box::new(o.clone())));
        move |_| ctx.go(to.clone())
    }

    /// A list row: icon, name, catalogue and summary, then Get.
    pub fn row(&self, o: &Offer) -> Element {
        let theme = &self.theme;
        let t = &theme.tokens;
        rect()
            .width(Size::fill())
            .padding((t.space_s, 0.))
            .horizontal()
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(t.space_m)
            .border(hairline_below(theme))
            .child(
                rect()
                    .width(Size::flex(1.))
                    .horizontal()
                    .content(Content::flex())
                    .cross_align(Alignment::Center)
                    .spacing(t.space_m)
                    .a11y_role(AccessibilityRole::Link)
                    .a11y_alt(o.name.clone())
                    .on_press(self.open(o))
                    .child(self.icon(o, 48.))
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
                                        o.name.clone(),
                                    ))
                                    .child(badge(theme, catalogue_of(o.kind)))
                                    .maybe_child(o.verified.then(|| crate::window::verified(theme))),
                            )
                            .child(text::line(
                                theme,
                                text::Style::Callout,
                                colour(t.colour_text_2),
                                o.summary.clone(),
                            )),
                    ),
            )
            .child(self.get_button(o, true))
            .into_element()
    }

    /// A tile in Discover's rows.
    fn tile(&self, o: &Offer) -> Element {
        let theme = &self.theme;
        let t = &theme.tokens;
        rect()
            .width(Size::flex(1.))
            .padding(t.space_m)
            .spacing(t.space_xs)
            .corner_radius(t.radius_card)
            .background(colour(t.colour_window_raised))
            .a11y_role(AccessibilityRole::Link)
            .a11y_alt(o.name.clone())
            .on_press(self.open(o))
            .child(self.icon(o, 64.))
            .child(text::line(
                theme,
                text::Style::Headline,
                colour(t.colour_text),
                o.name.clone(),
            ))
            .child(
                text::line(
                    theme,
                    text::Style::Footnote,
                    colour(t.colour_text_2),
                    o.summary.clone(),
                )
                .max_lines(2)
                .height(Size::px(32.)),
            )
            .child(badge(theme, catalogue_of(o.kind)))
            .into_element()
    }

    /// A featured app: large, with its summary and Get.
    fn feature(&self, o: &Offer) -> Element {
        let theme = &self.theme;
        let t = &theme.tokens;
        rect()
            .width(Size::flex(1.))
            .padding(t.space_l)
            .horizontal()
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(t.space_l)
            .corner_radius(t.radius_card)
            .background(colour(t.colour_window_raised))
            .child(
                rect()
                    .on_press(self.open(o))
                    .a11y_role(AccessibilityRole::Link)
                    .a11y_alt(o.name.clone())
                    .child(self.icon(o, 80.)),
            )
            .child(
                rect()
                    .width(Size::flex(1.))
                    .spacing(t.space_xs)
                    .on_press(self.open(o))
                    .child(text::line(
                        theme,
                        text::Style::Title3,
                        colour(t.colour_text),
                        o.name.clone(),
                    ))
                    .child(
                        text::line(
                            theme,
                            text::Style::Callout,
                            colour(t.colour_text_2),
                            o.summary.clone(),
                        )
                        .max_lines(2),
                    )
                    .child(badge(theme, catalogue_of(o.kind))),
            )
            .child(self.get_button(o, false))
            .into_element()
    }

    /// The system's apps in `cats`: Flathub and the AUR are browsed on their own pages (B194).
    fn in_category(&self, cats: &[&str]) -> Vec<&Offer> {
        self.offers
            .iter()
            .filter(|o| o.kind == Kind::Cachyos && o.categories.iter().any(|c| cats.contains(&c.as_str())))
            .collect()
    }

    pub fn discover(&self) -> Vec<Element> {
        let theme = &self.theme;
        let t = &theme.tokens;
        let mut out = vec![title(theme, "Discover")];
        if self.offers.is_empty() {
            out.push(note(theme, "Reading the catalogues…"));
            return out;
        }
        let featured: Vec<&Offer> = FEATURED
            .iter()
            .filter_map(|(k, i)| self.find(*k, i))
            .filter(|o| !self.is_installed(o))
            .take(6)
            .collect();
        if !featured.is_empty() {
            out.push(section(theme, "Featured", None));
            for pair in featured.chunks(2) {
                out.push(
                    rect()
                        .width(Size::fill())
                        .horizontal()
                        .content(Content::flex())
                        .spacing(t.space_m)
                        .children(pair.iter().map(|o| self.feature(o)))
                        .maybe_child((pair.len() == 1).then(|| rect().width(Size::flex(1.)).into_element()))
                        .into_element(),
                );
            }
        }
        let day = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() / 86_400);
        for (key, name, _, cats) in CATEGORIES {
            let picks = picks(self.in_category(cats), day, 4);
            if picks.is_empty() {
                continue;
            }
            let ctx = self.clone();
            out.push(section(
                theme,
                name,
                Some(
                    Button::new("See All")
                        .kind(ButtonKind::Plain)
                        .on_press(move |_| ctx.go(Page::Category(key)))
                        .into_element(),
                ),
            ));
            out.push(
                rect()
                    .width(Size::fill())
                    .horizontal()
                    .content(Content::flex())
                    .spacing(t.space_m)
                    .children(picks.iter().map(|o| self.tile(o)))
                    .children((picks.len()..4).map(|_| rect().width(Size::flex(1.)).into_element()))
                    .into_element(),
            );
        }
        out
    }

    pub fn browse(&self) -> Vec<Element> {
        let theme = &self.theme;
        let t = &theme.tokens;
        let mut out = vec![
            title(theme, "Browse"),
            note(theme, "Apps from the system's repositories by what they are for. Flathub and the AUR have pages of their own."),
        ];
        let tiles: Vec<Element> = CATEGORIES
            .iter()
            .map(|(key, name, glyph, cats)| {
                let count = self.in_category(cats).len();
                let ctx = self.clone();
                rect()
                    .width(Size::flex(1.))
                    .padding(t.space_l)
                    .spacing(t.space_s)
                    .corner_radius(t.radius_card)
                    .background(colour(t.colour_window_raised))
                    .a11y_role(AccessibilityRole::Link)
                    .a11y_alt(*name)
                    .on_press(move |_| ctx.go(Page::Category(key)))
                    .child(Glyph::new(*glyph, 28., colour(t.colour_accent)))
                    .child(text::line(
                        theme,
                        text::Style::Headline,
                        colour(t.colour_text),
                        *name,
                    ))
                    .child(note(theme, format!("{count} apps")))
                    .into_element()
            })
            .collect();
        let mut tiles = tiles.into_iter();
        loop {
            let row: Vec<Element> = tiles.by_ref().take(3).collect();
            if row.is_empty() {
                break;
            }
            let fill = 3 - row.len();
            out.push(
                rect()
                    .width(Size::fill())
                    .horizontal()
                    .content(Content::flex())
                    .spacing(t.space_m)
                    .children(row)
                    .children((0..fill).map(|_| rect().width(Size::flex(1.)).into_element()))
                    .into_element(),
            );
        }
        out
    }

    fn listed(&self, mut list: Vec<&Offer>, out: &mut Vec<Element>) {
        list.sort_by_key(|o| o.name.to_lowercase());
        let limit = *self.limit.read();
        let more = list.len() > limit;
        for o in list.iter().take(limit) {
            out.push(self.row(o));
        }
        if more {
            let mut l = self.limit;
            out.push(
                rect()
                    .width(Size::fill())
                    .padding((t_space(&self.theme), 0.))
                    .center()
                    .child(
                        Button::new(format!("Show More ({} left)", list.len() - limit))
                            .on_press(move |_| {
                                let next = *l.read() + PAGE;
                                l.set(next);
                            }),
                    )
                    .into_element(),
            );
        }
    }

    pub fn category(&self, key: &str) -> Vec<Element> {
        let theme = &self.theme;
        let Some((_, name, _, cats)) = CATEGORIES.iter().find(|c| c.0 == key) else {
            return Vec::new();
        };
        let list = self.in_category(cats);
        let mut out = vec![
            title(theme, name),
            note(theme, format!("{} apps from the system's repositories", list.len())),
        ];
        self.listed(list, &mut out);
        out
    }

    pub fn catalogue(&self, c: Catalogue) -> Vec<Element> {
        let theme = &self.theme;
        let t = &theme.tokens;
        let (what, glyph) = match c {
            Catalogue::Cachyos => (
                "The system's own repositories: Arch Linux's packages, many rebuilt by CachyOS for this computer's processor, all signed. Apps from here are part of the system and update with it, on the Updates page.",
                "package",
            ),
            Catalogue::Flathub => (
                "Apps packaged by their developers and the Flathub community, each in its own sandbox with its own libraries. They update here, in Store.",
                "stack",
            ),
            Catalogue::Aur => (
                "The Arch User Repository: build scripts anyone can publish, built on this computer. Neither CachyOS nor Arch checks them; read what a package does before you install it.",
                "users",
            ),
            Catalogue::AppImages => (
                "Single-file apps from their developers' websites. Put one in your Applications folder and Isle adds it to Launchpad; it updates from its developer.",
                "folder",
            ),
        };
        let ink = colour(hue(theme, c.hue()));
        let mut out = vec![
            rect()
                .width(Size::fill())
                .padding(t.space_l)
                .horizontal()
                .content(Content::flex())
                .spacing(t.space_l)
                .corner_radius(t.radius_card)
                .background(colour(t.colour_window_raised))
                .child(
                    rect()
                        .width(Size::px(56.))
                        .height(Size::px(56.))
                        .corner_radius(14.)
                        .border(Border::new().fill(ink).width(2.).alignment(BorderAlignment::Inner))
                        .center()
                        .child(Glyph::new(glyph, 28., ink)),
                )
                .child(
                    rect()
                        .width(Size::flex(1.))
                        .spacing(t.space_xs)
                        .child(text::line(
                            theme,
                            text::Style::Title,
                            colour(t.colour_text),
                            c.name(),
                        ))
                        .child(para(theme, what, t.colour_text_2)),
                )
                .into_element(),
        ];
        match c {
            Catalogue::Cachyos => {}
            Catalogue::Flathub => {
                let count = self.offers.iter().filter(|o| o.kind == Kind::Flathub).count();
                if count == 0 && !self.offers.is_empty() {
                    out.push(section(theme, "Flathub isn't set up", None));
                    out.push(para(theme, "Install flatpak from System, then add Flathub in Terminal: flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo", t.colour_text_2));
                } else {
                    out.push(note(
                        theme,
                        format!(
                            "Search its {count} app{} with the search field: they aren't in Discover or Browse.",
                            if count == 1 { "" } else { "s" }
                        ),
                    ));
                }
                self.waiting(c, &mut out);
                self.installed_from(c, &mut out);
            }
            Catalogue::Aur => {
                out.push(note(theme, "The AUR has thousands of packages and no pictures: search for one by name."));
                self.waiting(c, &mut out);
                self.installed_from(c, &mut out);
            }
            Catalogue::AppImages => self.installed_from(c, &mut out),
        }
        out
    }

    /// The catalogue's updates waiting, with the way to them.
    fn waiting(&self, c: Catalogue, out: &mut Vec<Element>) {
        let source = match c {
            Catalogue::Flathub => "Flathub",
            Catalogue::Aur => "Aur",
            _ => return,
        };
        let n = self.status["pending"]
            .as_array()
            .map_or(0, |l| l.iter().filter(|p| p["source"] == source).count());
        if n == 0 {
            return;
        }
        let ctx = self.clone();
        out.push(section(
            &self.theme,
            &format!("{n} update{} waiting", if n == 1 { "" } else { "s" }),
            Some(
                Button::new("Show Updates")
                    .kind(ButtonKind::Plain)
                    .on_press(move |_| ctx.go(Page::Updates))
                    .into_element(),
            ),
        ));
    }

    /// The catalogue's entry for an installed app, or one made from what is installed.
    /// The entry whose component is the app's own desktop entry, else the package's when the
    /// package installs no other app, else one made from what is installed.
    pub fn offer_of(&self, app: &App) -> Offer {
        let kind = match app.catalogue {
            Catalogue::Cachyos => Kind::Cachyos,
            Catalogue::Flathub => Kind::Flathub,
            Catalogue::Aur => Kind::Aur,
            _ => return offer_for(app),
        };
        let bare = |id: &str| id.trim_end_matches(".desktop").to_string();
        let own = self
            .offers
            .iter()
            .find(|o| o.kind == kind && o.install == app.source && bare(&o.id) == bare(&app.id));
        let alone = self.apps.iter().filter(|a| a.source == app.source).count() == 1;
        own.or_else(|| self.find(kind, &app.source).filter(|_| alone))
            .cloned()
            .unwrap_or_else(|| offer_for(app))
    }

    pub fn installed(&self) -> Vec<Element> {
        let theme = &self.theme;
        let packages = *self.show_packages.read();
        let mut show = self.show_packages;
        let mut limit = self.limit;
        let toggle = isle_ui::form::Segmented::new(
            vec!["Apps".into(), "Packages".into()],
            usize::from(packages),
            "Show",
            move |i: usize| {
                limit.set(PAGE);
                show.set(i == 1);
            },
        );
        let mut out = vec![
            rect()
                .width(Size::fill())
                .horizontal()
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .child(rect().width(Size::flex(1.)).child(title(theme, "Installed")))
                .child(toggle)
                .into_element(),
        ];
        if packages {
            // Isle's own package is not Store's to remove.
            let list: Vec<Offer> = self
                .explicit
                .iter()
                .filter(|(name, _)| name != isle_updates::ISLE_PACKAGE)
                .map(|(name, version)| {
                    let kind = if self.foreign.iter().any(|(f, _)| f == name) {
                        Kind::Aur
                    } else {
                        Kind::Cachyos
                    };
                    self.package_entry(kind, name, version)
                })
                .collect();
            out.push(note(
                theme,
                format!(
                    "{} packages installed on purpose · what they need comes and goes with them",
                    list.len()
                ),
            ));
            self.listed(list.iter().collect(), &mut out);
            return out;
        }
        let n = self.apps.len();
        out.push(note(theme, if n == 1 { "1 app".to_owned() } else { format!("{n} apps") }));
        let mut shown: Vec<Offer> = self.apps.iter().map(|a| self.offer_of(a)).collect();
        shown.sort_by_key(|o| o.name.to_lowercase());
        for o in &shown {
            out.push(self.row(o));
        }
        out
    }

    /// An installed package's row: its catalogue entry under the package's name, with the
    /// version installed leading its summary.
    fn package_entry(&self, kind: Kind, name: &str, version: &str) -> Offer {
        let Some(o) = self.find(kind, name) else {
            return bare(kind, name, &format!("Version {version}"));
        };
        let summary = match o.summary.as_str() {
            "" => format!("Version {version}"),
            s => format!("Version {version} · {s}"),
        };
        Offer { name: name.to_string(), summary, ..o.clone() }
    }

    fn installed_from(&self, c: Catalogue, out: &mut Vec<Element>) {
        let theme = &self.theme;
        let mine: Vec<&App> = self.apps.iter().filter(|a| a.catalogue == c).collect();
        // The AUR's tools and plugins too: everything there was installed by hand. Isle's own
        // package is not Store's to remove.
        let tools: Vec<&(String, String)> = if c == Catalogue::Aur {
            self.foreign
                .iter()
                .filter(|(name, _)| name != isle_updates::ISLE_PACKAGE)
                .filter(|(name, _)| !mine.iter().any(|a| &a.source == name))
                .collect()
        } else {
            Vec::new()
        };
        out.push(section(theme, "Installed", None));
        if mine.is_empty() && tools.is_empty() {
            out.push(note(theme, "None installed."));
        }
        for a in mine {
            out.push(self.row(&self.offer_of(a)));
        }
        for (name, version) in tools {
            out.push(self.row(&self.package_entry(Kind::Aur, name, version)));
        }
    }

    pub fn search(&self, query: &str) -> Vec<Element> {
        let theme = &self.theme;
        let t = &theme.tokens;
        let q = query.trim().to_lowercase();
        let narrow = *self.narrow.read();
        let mut narrowing = self.narrowing;
        let open = *narrowing.read();
        let label = narrow.map_or("All catalogues", |k| catalogue_of(k).name());
        let options: Vec<Element> = [None, Some(Kind::Cachyos), Some(Kind::Flathub), Some(Kind::Aur)]
            .into_iter()
            .map(|k| {
                let mut n = self.narrow;
                Button::new(k.map_or("All catalogues", |k| catalogue_of(k).name()))
                    .kind(if k == narrow { ButtonKind::Default } else { ButtonKind::Plain })
                    .wide()
                    .on_press(move |_| {
                        n.set(k);
                        narrowing.set(false);
                    })
                    .into_element()
            })
            .collect();
        let picker = isle_ui::Popover::new(
            Button::new(format!("{label} ⌄")).on_press(move |_| narrowing.set(!open)),
            open,
            move |_| narrowing.set(false),
        )
        .alt("Catalogues")
        .child(rect().spacing(t.space_xxs).children(options));
        let mut out = vec![
            rect()
                .width(Size::fill())
                .horizontal()
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .child(rect().width(Size::flex(1.)).child(text::line(
                    theme,
                    text::Style::Title,
                    colour(t.colour_text),
                    format!("Results for “{}”", query.trim()),
                )))
                .child(picker)
                .into_element(),
        ];
        let wants = |k: Kind| narrow.is_none_or(|n| n == k);
        let mut any = false;
        for kind in [Kind::Cachyos, Kind::Flathub] {
            if !wants(kind) {
                continue;
            }
            let mut found: Vec<Offer> = self
                .offers
                .iter()
                .filter(|o| o.kind == kind && o.app && isle_catalog::catalogue::matches(o, &q))
                .cloned()
                .collect();
            // Installed apps the catalogue does not list are found too.
            for o in self.apps.iter().map(|a| self.offer_of(a)) {
                if o.kind == kind
                    && isle_catalog::catalogue::matches(&o, &q)
                    && !found.iter().any(|f| f.install == o.install)
                {
                    found.push(o);
                }
            }
            found.sort_by_key(|o| {
                let n = o.name.to_lowercase();
                (!n.starts_with(&q), !n.contains(&q), n)
            });
            if found.is_empty() {
                continue;
            }
            any = true;
            out.push(section(
                theme,
                &format!("{} · {}", catalogue_of(kind).name(), found.len()),
                None,
            ));
            let cap = if narrow.is_some() { 100 } else { 8 };
            for o in found.iter().take(cap) {
                out.push(self.row(o));
            }
            if found.len() > cap {
                let mut n = self.narrow;
                out.push(
                    Button::new(format!("All {} in {}", found.len(), catalogue_of(kind).name()))
                        .kind(ButtonKind::Plain)
                        .on_press(move |_| n.set(Some(kind)))
                        .into_element(),
                );
            }
        }
        // The system's packages that aren't apps, after its apps (B195).
        if wants(Kind::Cachyos) && q.len() >= 2 {
            let mut found: Vec<&Offer> = self
                .offers
                .iter()
                .filter(|o| o.kind == Kind::Cachyos && !o.app && isle_catalog::catalogue::matches(o, &q))
                .collect();
            found.sort_by_key(|o| (o.install != q, !o.install.starts_with(&q), o.install.clone()));
            if !found.is_empty() {
                any = true;
                out.push(section(theme, &format!("Packages · {}", found.len()), None));
                let cap = if narrow.is_some() { 100 } else { 8 };
                for o in found.iter().take(cap) {
                    out.push(self.row(o));
                }
                if found.len() > cap && narrow.is_none() {
                    let mut n = self.narrow;
                    out.push(
                        Button::new(format!("All {} packages", found.len()))
                            .kind(ButtonKind::Plain)
                            .on_press(move |_| n.set(Some(Kind::Cachyos)))
                            .into_element(),
                    );
                }
            }
        }
        if wants(Kind::Aur) && q.len() >= 2 {
            // What the system's repositories have is theirs, never built from the AUR (B195).
            let in_repos = |o: &&Offer| self.offers.iter().any(|s| s.kind == Kind::Cachyos && s.install == o.install);
            let answer = self.aur.as_ref().as_ref().map(|(t, got)| {
                let got: Result<Vec<&Offer>, &String> =
                    got.as_ref().map(|l| l.iter().filter(|o| !in_repos(o)).collect());
                (t, got)
            });
            match answer {
                Some((term, Ok(mut list))) if term.to_lowercase() == q => {
                    let by = *self.aur_sort.read();
                    sort_aur(&mut list, &q, by);
                    if !list.is_empty() {
                        any = true;
                        let sorts = [AurSort::Votes, AurSort::Popularity, AurSort::Updated].map(|k| {
                            let mut s = self.aur_sort;
                            Button::new(k.name())
                                .small()
                                .kind(if k == by { ButtonKind::Default } else { ButtonKind::Plain })
                                .on_press(move |_| s.set(k))
                                .into_element()
                        });
                        out.push(section(
                            theme,
                            &format!("AUR · {}", list.len()),
                            Some(rect().horizontal().spacing(t.space_xxs).children(sorts).into_element()),
                        ));
                        out.push(note(theme, "Built on this computer from community scripts nobody checks."));
                        let cap = if narrow.is_some() { 100 } else { 8 };
                        for o in list.iter().take(cap) {
                            out.push(self.row(o));
                        }
                        if list.len() > cap {
                            let mut n = self.narrow;
                            out.push(
                                Button::new(format!("All {} in the AUR", list.len()))
                                    .kind(ButtonKind::Plain)
                                    .on_press(move |_| n.set(Some(Kind::Aur)))
                                    .into_element(),
                            );
                        }
                    }
                }
                Some((term, Err(why))) if term.to_lowercase() == q => {
                    out.push(section(theme, "AUR", None));
                    out.push(note(theme, format!("The AUR could not be searched: {why}")));
                }
                _ => {
                    out.push(section(theme, "AUR", None));
                    out.push(note(theme, "Searching the AUR…"));
                }
            }
        }
        let aur_answered = self
            .aur
            .as_ref()
            .as_ref()
            .is_some_and(|(t, got)| t.to_lowercase() == q && got.is_ok());
        if !any && (narrow.is_some_and(|k| k != Kind::Aur) || q.len() < 2 || aur_answered) {
            out.push(note(theme, "Nothing found."));
        }
        out
    }

    /// An app's page.
    pub fn app(&self, o: &Offer, asked: &RefCell<HashSet<String>>) -> Vec<Element> {
        let theme = &self.theme;
        let t = &theme.tokens;
        self.want_plan(o, asked);
        let plan = self.plans.get(&get_key(o));
        let installed = self.is_installed(o);
        let size_line = match plan {
            _ if installed || self.provider(o).is_some() => String::new(),
            None => "Working out its size…".to_owned(),
            Some(p) if p.refused.is_some() => p.refused.clone().unwrap_or_default(),
            Some(p) => {
                let total = p.total();
                let others = p.others(&o.install);
                let mut words = Vec::new();
                if total > 0 {
                    words.push(plan::size(total));
                }
                if others > 0 {
                    words.push(format!(
                        "also installs {others} package{}",
                        if others == 1 { "" } else { "s" }
                    ));
                }
                if o.kind == Kind::Aur {
                    words.push("built on this computer".into());
                }
                words.join(" · ")
            }
        };
        let ctx = self.clone();
        let offer = o.clone();
        let remove = (installed && !self.core.contains(&o.install)).then(|| {
            // An AppImage goes to the Trash, from where it can be put back.
            if o.kind == Kind::AppImage {
                let (ctx, id) = (self.clone(), o.install.clone());
                return Button::new("Move to Trash")
                    .on_press(move |_| ctx.ask(Ask::Trash(id.clone())))
                    .into_element();
            }
            Button::new("Remove…")
                .enabled(!self.running())
                .on_press(move |_| {
                    let mut sheet = ctx.sheet;
                    let k = remove_key(&offer);
                    if !ctx.plans.contains_key(&k) {
                        ctx.ask(Ask::PlanRemove(k, word(offer.kind).into(), offer.install.clone()));
                    }
                    sheet.set(Some(Sheet::Remove(offer.clone())));
                })
                .into_element()
        });
        let mut out = vec![
            rect()
                .width(Size::fill())
                .horizontal()
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .spacing(t.space_xl)
                .child(self.icon(o, 128.))
                .child(
                    rect()
                        .width(Size::flex(1.))
                        .spacing(t.space_xs)
                        .child(text::line(
                            theme,
                            text::Style::Title,
                            colour(t.colour_text),
                            o.name.clone(),
                        ))
                        .child(para(theme, &o.summary, t.colour_text_2))
                        .maybe_child(o.developer.clone().map(|d| note(theme, d)))
                        .child(badge(theme, catalogue_of(o.kind)))
                        .maybe_child(o.verified.then(|| crate::window::verified(theme))),
                )
                // Installed: Remove… beside Open. Otherwise Get, with what it brings under it.
                .child(match remove {
                    Some(remove) => rect()
                        .horizontal()
                        .cross_align(Alignment::Center)
                        .spacing(t.space_s)
                        .child(remove)
                        .maybe_child(
                            (self.installed_app(o).is_some() || self.busy(o).is_some())
                                .then(|| self.get_button(o, false)),
                        ),
                    None => rect()
                        .cross_align(Alignment::End)
                        .spacing(t.space_xs)
                        .child(self.get_button(o, false))
                        .child(note(theme, size_line)),
                })
                .into_element(),
        ];

        let elsewhere: Vec<&Offer> = self
            .offers
            .iter()
            .filter(|x| x.kind != o.kind && x.app && same_app(x, o))
            .collect();
        if !elsewhere.is_empty() {
            let mut row = rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(t.space_s)
                .child(note(theme, "Also in"));
            for x in elsewhere.iter().take(3) {
                let (ctx, to) = (self.clone(), Page::App(Box::new((*x).clone())));
                row = row.child(
                    Button::new(catalogue_of(x.kind).name())
                        .small()
                        .on_press(move |_| ctx.go(to.clone())),
                );
            }
            out.push(row.into_element());
        }

        if o.kind == Kind::Aur {
            out.push(warning(theme, "From the AUR: built on this computer from a script anyone can publish. Neither CachyOS nor Arch checks it."));
            if self.system_waiting {
                out.push(note(theme, "Update the system first, on the Updates page: the AUR builds against the system as it is."));
            }
        }

        out.extend(self.screenshots(o));

        if !o.description.is_empty() {
            out.push(section(theme, "About", None));
            for p in o.description.iter().take(8) {
                out.push(para(theme, p, t.colour_text));
            }
        }
        out.extend(self.app_rest(o, plan, asked));
        out
    }

    /// The app's screenshots in a row that scrolls, fetched as they are drawn.
    fn screenshots(&self, o: &Offer) -> Option<Element> {
        let theme = &self.theme;
        let t = &theme.tokens;
        let showable: Vec<&String> = o
            .screenshots
            .iter()
            .take(4)
            .filter(|u| !matches!(self.shots.get(*u), Some(None)))
            .collect();
        {
            if showable.is_empty() {
                return None;
            }
            let mut shots = rect().horizontal().spacing(t.space_m);
            for url in showable {
                let frame = rect()
                    .width(Size::px(420.))
                    .height(Size::px(260.))
                    .corner_radius(t.radius_card)
                    .background(colour(t.colour_window_sunken))
                    .overflow(Overflow::Clip)
                    .center();
                shots = shots.child(match self.shots.get(url).cloned().flatten() {
                    Some(path) => frame
                        .child(
                            ImageViewer::new(path.clone())
                                .expanded()
                                .aspect_ratio(AspectRatio::Min)
                                .image_cover(ImageCover::Center),
                        )
                        .into_element(),
                    None => {
                        self.shots_wanted.borrow_mut().push(url.clone());
                        frame.child(isle_ui::Spinner::new(24., "Loading")).into_element()
                    }
                });
            }
            Some(
                isle_ui::scroll_area(theme)
                    .direction(Direction::Horizontal)
                    .width(Size::fill())
                    .height(Size::px(276.))
                    .child(shots)
                    .into_element(),
            )
        }
    }

    /// An app page's extras, services and Information.
    fn app_rest(&self, o: &Offer, plan: Option<&Plan>, asked: &RefCell<HashSet<String>>) -> Vec<Element> {
        let theme = &self.theme;
        let mut out = Vec::new();
        if let Some(p) = plan.filter(|p| !p.extras.is_empty()) {
            out.push(section(theme, "Works better with", None));
            out.push(note(theme, "Optional extras; none is installed unless you get it."));
            for (name, why) in &p.extras {
                let kind = if p.extras_from_aur.contains(name) {
                    Kind::Aur
                } else {
                    Kind::Cachyos
                };
                let extra = bare(kind, name, why);
                let shown = self.find(Kind::Cachyos, name).cloned().map(|mut f| {
                    f.summary = why.clone();
                    f
                });
                out.push(self.row(shown.as_ref().unwrap_or(&extra)));
            }
        }

        self.services_of(o, asked, &mut out);

        out.push(section(theme, "Information", None));
        let mut facts: Vec<(&str, String)> = vec![("Catalogue", catalogue_of(o.kind).name().into())];
        facts.push((
            match o.kind {
                Kind::Flathub => "App ID",
                _ => "Package",
            },
            o.install.clone(),
        ));
        // The package's own version over AppStream's newest release, which can lag it.
        let packaged = plan
            .and_then(|p| p.packages.iter().find(|x| x.name == o.install))
            .map(|x| x.version.clone())
            .filter(|v| !v.is_empty());
        if let Some(v) = packaged.or_else(|| o.version.clone()) {
            facts.push(("Version", v));
        }
        // What pacman installed, which for a -git package is ahead of the AUR's version.
        let installed = self.foreign.iter().chain(self.explicit.iter()).find(|(n, _)| *n == o.install);
        if o.kind != Kind::Flathub
            && let Some((_, v)) = installed
        {
            facts.push(("Installed", v.clone()));
        }
        if let Some(p) = self.provider(o) {
            facts.push(("Installed", format!("Through {p}, which provides it")));
        }
        if let Some(p) = self.status["held"]
            .as_array()
            .and_then(|l| l.iter().find(|p| p["name"] == o.install.as_str()))
        {
            facts.push(("Update", format!("{} held back by IgnorePkg", p["to"].as_str().unwrap_or_default())));
        }
        if let Some(p) = plan.filter(|p| p.total() > 0) {
            facts.push(("Download", plan::size(p.total())));
        }
        if let Some(d) = &o.developer {
            facts.push(("Developer", if o.verified { format!("{d}, verified by Flathub") } else { d.clone() }));
        }
        if let Some(l) = &o.licence {
            facts.push(("Licence", l.clone()));
        }
        if let Some(h) = &o.homepage {
            facts.push(("Website", h.clone()));
        }
        if let Some(f) = &o.aur {
            facts.push(("Votes", f.votes.to_string()));
            facts.push(("Popularity", format!("{:.2}", f.popularity)));
            facts.push(("Maintainer", f.maintainer.clone().unwrap_or_else(|| "None (orphaned)".into())));
            facts.push(("Last updated", days_ago(f.last_modified)));
            if f.out_of_date {
                facts.push(("Out of date", "Flagged by its users".into()));
            }
        }
        for (k, v) in facts {
            out.push(fact(theme, k, v));
        }
        out
    }

    /// The page of a file Store was opened with, read as an AppImage.
    pub fn file(&self, opened: &std::path::Path) -> Vec<Element> {
        use crate::file::{Action, FileRead};
        let theme = &self.theme;
        let t = &theme.tokens;
        let name = opened.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (app, installing) = match self.files.get(opened) {
            None | Some(FileRead::Reading) => {
                return vec![
                    rect()
                        .horizontal()
                        .cross_align(Alignment::Center)
                        .spacing(t.space_s)
                        .child(isle_ui::Spinner::new(16., "Reading"))
                        .child(note(theme, format!("Reading “{name}”…")))
                        .into_element(),
                ];
            }
            Some(FileRead::Unreadable) => {
                return vec![warning(theme, &format!("“{name}” can't be read as an AppImage. Store opens AppImages; this file is something else, or damaged."))];
            }
            Some(FileRead::Read(app)) => (app, false),
            Some(FileRead::Installing(app)) => (app, true),
        };
        let o = &app.offer;
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let shown = |p: &std::path::Path| match home.as_deref().and_then(|h| p.strip_prefix(h).ok()) {
            Some(rest) => format!("~/{}", rest.display()),
            None => p.display().to_string(),
        };
        let action = app.action();
        let (button, words): (Element, String) = match (installing, &action) {
            (true, _) => (isle_ui::Spinner::new(16., "Installing").into_element(), "Installing…".into()),
            (false, Action::Get) => {
                let words = format!("{} · goes in Applications", plan::size(app.size));
                let (ctx, opened, app) = (self.clone(), opened.to_owned(), app.clone());
                (
                    Button::new("Get").kind(ButtonKind::Default).on_press(move |_| ctx.ask(Ask::InstallFile(opened.clone(), app.clone()))).into_element(),
                    words,
                )
            }
            (false, Action::Update(have)) => {
                let (ctx, opened, app) = (self.clone(), opened.to_owned(), app.clone());
                let words = match (have, &o.version) {
                    (Some(have), Some(new)) => format!("{have} → {new} · {have} goes to the Trash"),
                    _ => "Replaces the one installed, which goes to the Trash".into(),
                };
                (Button::new("Update").kind(ButtonKind::Default).on_press(move |_| ctx.ask(Ask::InstallFile(opened.clone(), app.clone()))).into_element(), words)
            }
            (false, Action::Open { id, newer }) => {
                let (ctx, id) = (self.clone(), id.clone());
                let words = match newer {
                    Some(v) => format!("A newer version, {v}, is installed."),
                    None if app.installed_here() => "Installed in Applications".into(),
                    None => "This version is installed.".into(),
                };
                (Button::new("Open").on_press(move |_| ctx.ask(Ask::Launch(id.clone()))).into_element(), words)
            }
        };
        let trash = app.installed.as_ref().filter(|_| !installing && app.installed_here()).map(|r| {
            let (ctx, id) = (self.clone(), r.id.clone());
            Button::new("Move to Trash")
                .on_press(move |_| {
                    ctx.ask(Ask::Trash(id.clone()));
                    // The page's file is the one trashed, so there is nothing left to show.
                    let (mut page, mut back) = (ctx.page, ctx.back);
                    let to = back.write().pop().unwrap_or(Page::Discover);
                    page.set(to);
                })
                .into_element()
        });
        let icon = match &o.icon {
            Some(path) => AppIcon::new(path.clone(), 128.).into_element(),
            None => placeholder(theme, Kind::AppImage, 128.),
        };
        let mut out = vec![
            note(theme, if app.installed_here() { "Opened from a file, now in Applications".to_owned() } else { format!("Opened from {}", shown(&app.path)) }),
            rect()
                .width(Size::fill())
                .horizontal()
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .spacing(t.space_xl)
                .child(icon)
                .child(
                    rect()
                        .width(Size::flex(1.))
                        .spacing(t.space_xs)
                        .child(text::line(theme, text::Style::Title, colour(t.colour_text), o.name.clone()))
                        .child(para(theme, &o.summary, t.colour_text_2))
                        .maybe_child(o.developer.clone().map(|d| note(theme, d)))
                        .child(badge(theme, Catalogue::AppImages)),
                )
                .child(
                    rect()
                        .cross_align(Alignment::End)
                        .spacing(t.space_xs)
                        .child(rect().horizontal().cross_align(Alignment::Center).spacing(t.space_s).maybe_child(trash).child(button))
                        .child(note(theme, words)),
                )
                .into_element(),
            warning(theme, "From a file, not a catalogue: Isle can't say who made it. Like any app you install, it runs as you."),
        ];
        out.extend(self.screenshots(o));
        if !o.description.is_empty() {
            out.push(section(theme, "About", None));
            for p in o.description.iter().take(8) {
                out.push(para(theme, p, t.colour_text));
            }
        }
        out.push(section(theme, "Information", None));
        let mut facts: Vec<(&str, String)> = Vec::new();
        if let Some(v) = &o.version {
            facts.push(("Version", v.clone()));
        }
        if let Some(r) = app.installed.as_ref().filter(|_| !app.installed_here()) {
            facts.push(("Installed", r.version.clone().unwrap_or_else(|| "A version Store can't read".into())));
        }
        facts.push(("Size", plan::size(app.size)));
        facts.push((
            "Updates",
            match app.update_info.as_deref() {
                Some(u) if u.starts_with("gh-releases") => "From GitHub releases".into(),
                Some(_) => "From its developer".into(),
                None => "None: it carries no update information".into(),
            },
        ));
        if let Some(a) = &app.arch {
            facts.push(("Architecture", a.clone()));
        }
        facts.push(("File", app.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
        facts.push(("Where", app.path.parent().map(|p| shown(p)).unwrap_or_default()));
        if let Some(c) = o.categories.first() {
            facts.push(("Category", c.clone()));
        }
        if let Some(d) = &o.developer {
            facts.push(("Developer", d.clone()));
        }
        if let Some(l) = &o.licence {
            facts.push(("Licence", l.clone()));
        }
        if let Some(h) = &o.homepage {
            facts.push(("Website", h.clone()));
        }
        for (k, v) in facts {
            out.push(fact(theme, k, v));
        }
        out
    }

    /// The Get or Remove sheet over the window.
    pub fn sheet(&self, sheet: &Sheet) -> Element {
        let theme = &self.theme;
        let mut close = self.sheet;
        let cancel = (
            "Cancel".to_string(),
            EventHandler::new(move |_| close.set(None)),
        );
        let (o, removing) = match sheet {
            Sheet::Get(o) => (o, false),
            Sheet::Remove(o) => (o, true),
            Sheet::UpdateAur { names, then } => return self.update_sheet(names, then),
            Sheet::Notice { parts, aur } => return self.notice_sheet(parts, aur),
        };
        let k = if removing { remove_key(o) } else { get_key(o) };
        let Some(plan) = self.plans.get(&k) else {
            return isle_ui::sheet(
                460.,
                vec![
                    isle_ui::alert_text(
                        &o.name,
                        if removing {
                            "Working out what goes with it…"
                        } else {
                            "Working out what it needs…"
                        },
                    ),
                    rect().width(Size::fill()).center().child(isle_ui::Spinner::new(24., "Loading")).into_element(),
                ],
                vec![cancel],
            );
        };
        if let Some(why) = &plan.refused {
            let words = if removing {
                format!("{} can't be removed. {why}", o.name)
            } else {
                why.clone()
            };
            return isle_ui::sheet(
                460.,
                vec![isle_ui::alert_text(&o.name, &words)],
                vec![("OK".to_string(), EventHandler::new(move |_| close.set(None)))],
            );
        }
        let aur_blocked = !removing && o.kind == Kind::Aur && self.system_waiting;
        let with_updates = !removing && o.kind == Kind::Cachyos && self.system_waiting;
        let others = plan.others(&o.install);
        let (title, message) = if removing {
            (
                format!("Remove {}?", o.name),
                if plan.packages.len() > 1 {
                    format!(
                        "{} packages go with it, which nothing else needs.",
                        plan.packages.len() - 1
                    )
                } else {
                    "Nothing else goes with it.".into()
                },
            )
        } else {
            let total = plan.total();
            (
                format!("Install {}?", o.name),
                format!(
                    "From {}. {}{}",
                    match o.kind {
                        Kind::Aur => "the AUR",
                        Kind::Cachyos => "the system's repositories",
                        k => catalogue_of(k).name(),
                    },
                    if others > 0 {
                        format!(
                            "It also installs {others} package{} it needs",
                            if others == 1 { "" } else { "s" }
                        )
                    } else {
                        "It needs nothing else".into()
                    },
                    if total > 0 {
                        format!(", {} in all.", plan::size(total))
                    } else {
                        ".".into()
                    }
                ),
            )
        };
        let mut body = vec![isle_ui::alert_text(&title, &message)];
        if let Some(list) = self.package_list(plan) {
            body.push(list);
        }
        for (old, new) in plan.replaces.iter().filter(|_| !removing) {
            body.push(warning(theme, &format!("It removes {old}, which can't be installed alongside {new}.")));
        }
        if let Some(n) = &plan.note {
            body.push(if o.kind == Kind::Aur && !removing {
                warning(theme, n)
            } else {
                note(theme, n.clone())
            });
        }
        if with_updates {
            body.push(note(theme, "The system has updates waiting. They are installed with it, so nothing is left half-updated."));
            body.extend(self.notice_lines());
        }
        if aur_blocked {
            body.push(note(theme, "Update the system first, on the Updates page: the AUR builds against the system as it is."));
            let ctx = self.clone();
            return isle_ui::sheet(
                500.,
                body,
                vec![
                    cancel,
                    (
                        "Show Updates".into(),
                        EventHandler::new(move |_| {
                            let mut s = ctx.sheet;
                            s.set(None);
                            ctx.go(Page::Updates);
                        }),
                    ),
                ],
            );
        }
        let flagged = plan.scripts.iter().flat_map(|s| &s.flags).filter(|f| f.level >= Level::Look).count();
        if !removing && !plan.scripts.is_empty() {
            body.push(self.scripts(&plan.scripts));
        } else if !removing && o.kind == Kind::Aur {
            body.push(note(theme, "Its build script could not be read from the AUR."));
        }
        let ctx = self.clone();
        let part = if removing {
            format!("remove:{}:{}", word(o.kind), o.install)
        } else {
            plan.run_part(install_part(o))
        };
        let label = match (removing, with_updates) {
            (true, _) => "Remove",
            (false, true) => "Update and Install",
            (false, false) if flagged > 0 => "Install Anyway",
            (false, false) => "Install",
        };
        let mut reviewing = self.reviewing;
        let cancel = (
            cancel.0,
            EventHandler::new(move |_| {
                reviewing.set(None);
                let mut close = close;
                close.set(None);
            }),
        );
        isle_ui::sheet(
            if plan.scripts.is_empty() { 500. } else { 640. },
            body,
            vec![
                cancel,
                (
                    label.into(),
                    EventHandler::new(move |_| {
                        let (mut s, mut r) = (ctx.sheet, ctx.reviewing);
                        s.set(None);
                        r.set(None);
                        ctx.ask(Ask::Install(part.clone()));
                    }),
                ),
            ],
        )
    }

    /// The packages a plan touches, each with its version and size.
    fn package_list(&self, plan: &Plan) -> Option<Element> {
        let theme = &self.theme;
        let t = &theme.tokens;
        let list: Vec<Element> = plan
            .packages
            .iter()
            .map(|p| {
                rect()
                    .width(Size::fill())
                    .horizontal()
                    .content(Content::flex())
                    .padding((t.space_xxs, 0.))
                    .child(rect().width(Size::flex(1.)).child(text::line(
                        theme,
                        text::Style::Callout,
                        colour(t.colour_text),
                        p.name.clone(),
                    )))
                    .child(note(
                        theme,
                        [p.version.clone(), p.size.map(plan::size).unwrap_or_default()]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · "),
                    ))
                    .into_element()
            })
            .collect();
        (!list.is_empty()).then(|| {
            isle_ui::scroll_area(theme)
                .width(Size::fill())
                .max_height(Size::px(220.))
                .child(
                    rect()
                        .width(Size::fill())
                        .padding((0., t.space_l, 0., 0.))
                        .children(list),
                )
                .into_element()
        })
    }

    /// CachyOS's update notice, read before the system updates, since the update accepts it.
    fn notice_sheet(&self, parts: &[String], aur: &[String]) -> Element {
        let mut close = self.sheet;
        let mut body = vec![isle_ui::alert_text(
            "Before the system updates",
            "CachyOS published a notice for this update. Read it now: the update accepts it for you.",
        )];
        body.extend(self.notice_lines());
        let (ctx, parts, aur) = (self.clone(), parts.to_vec(), aur.to_vec());
        isle_ui::sheet(
            560.,
            body,
            vec![
                ("Cancel".to_string(), EventHandler::new(move |_| close.set(None))),
                (
                    "Update".to_string(),
                    EventHandler::new(move |_| {
                        let mut s = ctx.sheet;
                        s.set(None);
                        ctx.run_parts(parts.clone(), aur.clone());
                    }),
                ),
            ],
        )
    }

    /// Update's review of AUR packages: what each brings and what changed in its scripts, then
    /// a run of exactly the commits shown.
    fn update_sheet(&self, names: &[String], then: &[String]) -> Element {
        let theme = &self.theme;
        let mut close = self.sheet;
        let mut reviewing = self.reviewing;
        let cancel = (
            "Cancel".to_string(),
            EventHandler::new(move |_| {
                reviewing.set(None);
                close.set(None);
            }),
        );
        let title = match names {
            [one] => format!("Update {one}?"),
            _ if !then.is_empty() => "Update Everything?".to_string(),
            _ => format!("Update {} packages from the AUR?", names.len()),
        };
        let Some(plan) = self.plans.get(&update_key(names)) else {
            return isle_ui::sheet(
                460.,
                vec![
                    isle_ui::alert_text(&title, "Reading what changed…"),
                    rect().width(Size::fill()).center().child(isle_ui::Spinner::new(24., "Loading")).into_element(),
                ],
                vec![cancel],
            );
        };
        if let Some(why) = &plan.refused {
            return isle_ui::sheet(
                460.,
                vec![isle_ui::alert_text(&title, why)],
                vec![("OK".to_string(), EventHandler::new(move |_| close.set(None)))],
            );
        }
        let message = if then.is_empty() {
            "Built on this computer from the AUR. Read what changed before you go on."
        } else {
            "The rest updates first. Then these are built from the AUR as you see them here."
        };
        let mut body = vec![isle_ui::alert_text(&title, message)];
        body.extend(self.package_list(plan));
        if let Some(n) = &plan.note {
            body.push(warning(theme, n));
        }
        body.push(self.scripts(&plan.scripts));
        let flagged = plan.scripts.iter().flat_map(|s| &s.flags).filter(|f| f.level >= Level::Look).count();
        let label = match (then.is_empty(), flagged) {
            (false, _) => "Update Everything",
            (true, 0) => "Update",
            (true, _) => "Update Anyway",
        };
        let mut parts: std::collections::VecDeque<String> = then.iter().cloned().collect();
        parts.push_back(plan.run_part(update_part(names)));
        let ctx = self.clone();
        isle_ui::sheet(
            640.,
            body,
            vec![
                cancel,
                (
                    label.into(),
                    EventHandler::new(move |_| {
                        let (mut s, mut r) = (ctx.sheet, ctx.reviewing);
                        s.set(None);
                        r.set(None);
                        let mut parts = parts.clone();
                        if let Some(first) = parts.pop_front() {
                            *ctx.queue.borrow_mut() = parts;
                            ctx.ask(Ask::Install(first));
                        }
                    }),
                ),
            ],
        )
    }

    /// An AUR package's scripts in Get's sheet: each with what was flagged in it and Show,
    /// which opens it with those lines marked and why.
    fn scripts(&self, scripts: &[plan::Script]) -> Element {
        let theme = &self.theme;
        let t = &theme.tokens;
        let open = self.reviewing.read().clone();
        let mut out = rect().width(Size::fill()).spacing(t.space_xs);
        for script in scripts {
            let shown = open.as_deref() == Some(script.name.as_str());
            let count = |level: Level| script.flags.iter().filter(|f| f.level == level).count();
            let (harm, look, notes) = (count(Level::Danger), count(Level::Look), count(Level::Note));
            let worst = script.flags.iter().map(|f| f.level).max();
            let mut said = Vec::new();
            if harm > 0 {
                said.push(if harm == 1 { "1 line that can do harm".to_string() } else { format!("{harm} lines that can do harm") });
            }
            if look > 0 {
                said.push(if look == 1 { "1 line to look at".to_string() } else { format!("{look} lines to look at") });
            }
            if notes > 0 {
                said.push(if notes == 1 { "1 note".to_string() } else { format!("{notes} notes") });
            }
            if said.is_empty() {
                said.push("nothing unusual".into());
            }
            let mut reviewing = self.reviewing;
            let name = script.name.clone();
            out = out.child(
                rect()
                    .width(Size::fill())
                    .horizontal()
                    .content(Content::flex())
                    .cross_align(Alignment::Center)
                    .spacing(t.space_s)
                    .child(match worst {
                        Some(Level::Danger) => Glyph::new("warning", t.size_glyph_small, colour(t.colour_danger)),
                        Some(Level::Look) => Glyph::new("warning", t.size_glyph_small, colour(t.colour_warn)),
                        Some(Level::Note) => Glyph::new("info", t.size_glyph_small, colour(t.colour_text_2)),
                        None => Glyph::new("check-circle", t.size_glyph_small, colour(t.colour_ok)),
                    })
                    .child(rect().width(Size::flex(1.)).child(text::line(
                        theme,
                        text::Style::Callout,
                        colour(t.colour_text),
                        format!("{} · {}", script.name, said.join(" · ")),
                    )))
                    .child(
                        Button::new(if shown { "Hide" } else { "Show" })
                            .small()
                            .on_press(move |_| {
                                reviewing.set(if shown { None } else { Some(name.clone()) })
                            }),
                    ),
            );
            if shown {
                let lines: Vec<Element> = script
                    .text
                    .lines()
                    .enumerate()
                    .map(|(i, l)| {
                        let here: Vec<&plan::Flag> = script.flags.iter().filter(|f| f.line == i + 1).collect();
                        let level = here.iter().map(|f| f.level).max();
                        let code = label()
                            .font_family("JetBrains Mono")
                            .font_size(text::metrics(theme, text::Style::Footnote).0)
                            .color(colour(t.colour_text))
                            .max_lines(1)
                            .text(format!("{:>4}  {l}", i + 1));
                        rect()
                            .width(Size::fill())
                            .padding((0., t.space_xs))
                            .maybe(level.is_some(), |el| {
                                el.background(match level {
                                    Some(Level::Danger) => colour(t.colour_danger).with_a(56),
                                    Some(Level::Look) => colour(t.colour_warn).with_a(48),
                                    _ => colour(t.colour_fill_strong),
                                })
                            })
                            .child(code)
                            .children(here.iter().map(|f| {
                                let ink = match f.level {
                                    Level::Danger => t.colour_danger_text,
                                    Level::Look => t.colour_warn_text,
                                    Level::Note => t.colour_text_2,
                                };
                                text::line(theme, text::Style::Footnote, colour(ink), format!("      {}", f.why)).into_element()
                            }))
                            .into_element()
                    })
                    .collect();
                out = out.child(
                    isle_ui::scroll_area(theme)
                        .width(Size::fill())
                        .max_height(Size::px(280.))
                        .child(
                            rect()
                                .width(Size::fill())
                                .padding((t.space_xs, t.space_l, t.space_xs, 0.))
                                .background(colour(t.colour_window_sunken))
                                .corner_radius(t.radius_small)
                                .children(lines),
                        ),
                );
            }
        }
        out.into_element()
    }
}

/// `n` of `list` chosen afresh each day among those with an icon and a screenshot, one per name.
fn picks(list: Vec<&Offer>, day: u64, n: usize) -> Vec<&Offer> {
    use std::hash::{Hash, Hasher};
    let mut good: Vec<(u64, &Offer)> = list
        .into_iter()
        .filter(|o| o.icon.is_some() && !o.screenshots.is_empty())
        .map(|o| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (day, &o.id).hash(&mut h);
            (h.finish(), o)
        })
        .collect();
    good.sort_by_key(|(h, _)| *h);
    let mut seen = HashSet::new();
    good.into_iter()
        .map(|(_, o)| o)
        .filter(|o| seen.insert(o.name.to_lowercase()))
        .take(n)
        .collect()
}

fn days_ago(secs: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    match now.saturating_sub(secs) / 86_400 {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        d if d < 60 => format!("{d} days ago"),
        d if d < 730 => format!("{} months ago", d / 30),
        d => format!("{} years ago", d / 365),
    }
}

fn t_space(theme: &Theme) -> f32 {
    theme.tokens.space_m
}

pub fn hairline_below(theme: &Theme) -> Border {
    let t = &theme.tokens;
    Border::new().fill(colour(t.colour_hairline)).width(BorderWidth {
        top: 0.,
        right: 0.,
        bottom: t.stroke_hairline,
        left: 0.,
    })
}

pub fn title(theme: &Theme, words: &str) -> Element {
    text::line(
        theme,
        text::Style::Title,
        colour(theme.tokens.colour_text),
        words,
    )
    .into_element()
}

pub fn para(theme: &Theme, words: &str, ink: isle_tokens::Colour) -> Element {
    text::line(theme, text::Style::Body, colour(ink), words)
        .width(Size::fill())
        .max_lines(None)
        .text_overflow(TextOverflow::Clip)
        .into_element()
}

/// One row of Information: the fact's name, then the fact.
fn fact(theme: &Theme, k: &str, v: String) -> Element {
    let t = &theme.tokens;
    rect()
        .width(Size::fill())
        .horizontal()
        .content(Content::flex())
        .padding((t.space_xs, 0.))
        .border(hairline_below(theme))
        .child(rect().width(Size::px(160.)).child(text::line(theme, text::Style::Callout, colour(t.colour_text_2), k)))
        .child(rect().width(Size::flex(1.)).child(text::line(theme, text::Style::Callout, colour(t.colour_text), v)))
        .into_element()
}

fn warning(theme: &Theme, words: &str) -> Element {
    let t = &theme.tokens;
    rect()
        .width(Size::fill())
        .padding(t.space_m)
        .horizontal()
        .content(Content::flex())
        .spacing(t.space_s)
        .corner_radius(t.radius_card)
        .background(colour(t.colour_window_sunken))
        .child(Glyph::new("warning", t.size_glyph, colour(t.colour_warn)))
        .child(rect().width(Size::flex(1.)).child(para(theme, words, t.colour_text)))
        .into_element()
}

fn placeholder(theme: &Theme, kind: Kind, size: f32) -> Element {
    let t = &theme.tokens;
    rect()
        .width(Size::px(size))
        .height(Size::px(size))
        .corner_radius(size / 4.)
        .background(colour(t.colour_fill_strong))
        .center()
        .child(Glyph::new(
            if kind == Kind::Aur { "package" } else { "app-window" },
            size * 0.5,
            colour(t.colour_text_2),
        ))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(kind: Kind, id: &str, name: &str) -> Offer {
        Offer {
            kind,
            id: id.into(),
            install: id.into(),
            name: name.into(),
            summary: String::new(),
            description: Vec::new(),
            icon: Some("/i.png".into()),
            categories: vec!["Graphics".into()],
            screenshots: vec!["https://x/1.png".into()],
            licence: None,
            homepage: None,
            developer: None,
            version: None,
            aur: None,
            app: true,
            verified: false,
        }
    }

    #[test]
    fn the_same_app_across_catalogues() {
        let a = offer(Kind::Cachyos, "org.kde.krita.desktop", "Krita");
        let b = offer(Kind::Flathub, "org.kde.krita", "krita");
        let c = offer(Kind::Flathub, "org.gimp.GIMP", "GNU Image Manipulation Program");
        assert!(same_app(&a, &b));
        assert!(!same_app(&a, &c));
    }

    #[test]
    fn get_goes_straight_only_when_nothing_needs_saying() {
        let o = offer(Kind::Cachyos, "krita", "Krita");
        let alone = Plan {
            packages: vec![plan::Package {
                name: "krita".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(straight(&o, &alone, false));
        assert!(!straight(&o, &alone, true));
        let mut more = alone.clone();
        more.packages.push(plan::Package {
            name: "kimageformats".into(),
            ..Default::default()
        });
        assert!(!straight(&o, &more, false));
    }

    #[test]
    fn the_aur_s_package_named_as_typed_comes_first_then_the_order_asked() {
        let aur = |name: &str, votes: u64, popularity: f64, last_modified: u64| Offer {
            aur: Some(isle_catalog::catalogue::AurFacts { votes, popularity, last_modified, ..Default::default() }),
            ..offer(Kind::Aur, name, name)
        };
        let (exact, voted, recent) = (aur("paru", 1, 0.1, 1), aur("paru-bin", 900, 2.0, 5), aur("paru-git", 50, 9.0, 9));
        let order = |by| {
            let mut l = vec![&recent, &voted, &exact];
            sort_aur(&mut l, "paru", by);
            l.iter().map(|o| o.install.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(order(AurSort::Votes), ["paru", "paru-bin", "paru-git"]);
        assert_eq!(order(AurSort::Popularity), ["paru", "paru-git", "paru-bin"]);
        assert_eq!(order(AurSort::Updated), ["paru", "paru-git", "paru-bin"]);
    }

    #[test]
    fn discover_picks_one_per_name_each_day() {
        let a = offer(Kind::Cachyos, "a", "Same");
        let b = offer(Kind::Flathub, "b", "same");
        let mut c = offer(Kind::Flathub, "c", "Bare");
        c.screenshots.clear();
        let got = picks(vec![&a, &b, &c], 1, 4);
        assert_eq!(got.len(), 1);
        assert_eq!(picks(vec![&a, &b], 1, 4), picks(vec![&a, &b], 1, 4));
    }
}
