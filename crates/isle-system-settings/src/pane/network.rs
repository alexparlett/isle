//! Wi-Fi, Bluetooth, Network and VPN, through NetworkManager and BlueZ.

use freya::prelude::*;
use isle_network::Link;
use isle_ui::{Glyph, Switch, colour, form, text, use_theme};

use super::Nav;
use crate::{
    nav::Location,
    services::{Act, Follow, use_follow},
    ui::{self, ListEditor, MoreMenu, Rows},
};

fn link_word(link: Link) -> &'static str {
    match link {
        Link::Connected => "Connected",
        Link::Connecting => "Connecting",
        Link::Unavailable => "Unavailable",
        Link::Failed => "Failed",
        Link::Disconnected => "Not connected",
    }
}

/// A status dot: green while connected, amber while connecting, grey otherwise.
fn dot(link: Link) -> Element {
    let theme = isle_ui::theme();
    let t = &theme.tokens;
    let fill = match link {
        Link::Connected => t.colour_ok,
        Link::Connecting => t.colour_warn,
        _ => t.colour_text_3,
    };
    rect()
        .width(Size::px(8.))
        .height(Size::px(8.))
        .corner_radius(4.)
        .background(colour(fill))
        .into_element()
}

/// A network's lock and signal glyphs.
fn signal(strength: u8, secured: bool) -> Element {
    let theme = isle_ui::theme();
    let t = &theme.tokens;
    rect()
        .horizontal()
        .spacing(t.space_xs)
        // An open network keeps the lock's place, so every signal glyph lines up.
        .child(if secured {
            Glyph::new("lock-simple", 12., colour(t.colour_text_2)).into_element()
        } else {
            rect().width(Size::px(12.)).into_element()
        })
        .child(Glyph::new(
            isle_network::signal_glyph(strength),
            16.,
            colour(t.colour_text),
        ))
        .into_element()
}

/// Read-only rows for a device's addresses.
fn detail_rows(r: &Rows, details: &isle_network::Details, hardware_label: &str) -> Vec<Element> {
    let or_none = |v: &Option<String>| v.clone().unwrap_or_else(|| "—".into());
    vec![
        r.info("ip-address", "IP address", or_none(&details.address))
            .into_element(),
        r.info("subnet", "Subnet mask", or_none(&details.subnet))
            .into_element(),
        r.info("router", "Router", or_none(&details.router))
            .into_element(),
        r.info(
            "dns",
            "DNS servers",
            if details.dns.is_empty() {
                "—".into()
            } else {
                details.dns.join("\n")
            },
        )
        .into_element(),
        r.info("hardware", hardware_label, or_none(&details.hardware))
            .into_element(),
    ]
}

/// A device's details, read on the worker when shown.
fn use_details(device: Option<String>) -> State<Option<isle_network::Details>> {
    let worker = isle_app::worker();
    let details = use_state(|| None);
    use_hook(move || {
        let Some(device) = device else { return };
        let job = worker.spawn(async move { isle_network::details(&device).await.ok() });
        let mut details = details;
        spawn(async move {
            if let Ok(found) = job.await {
                details.set(found);
            }
        });
    });
    details
}

#[derive(PartialEq)]
pub struct WiFi {
    pub at: Location,
}

impl Component for WiFi {
    fn render(&self) -> impl IntoElement {
        let services = use_follow(&[Follow::Network]);
        let r = Rows::new(&self.at);
        let nav = Nav::get();
        let snapshot = services.network.read().clone();
        let state = snapshot.state;
        let device = state.wifi.as_ref().map(|w| w.path.clone());
        // Scans once shown and the device is known; NetworkManager keeps what it found fresh.
        let mut scanned = use_state(|| None::<String>);
        if device.is_some() && *scanned.peek() != device {
            scanned.set(device.clone());
            if let Some(device) = device.clone() {
                services.act(Act::Scan(device));
            }
        }
        let Some(wifi) = state.wifi.clone() else {
            return ui::missing("No Wi-Fi device is connected.");
        };
        let at = self.at.clone();
        let mut top = vec![
            r.row("wi-fi", "Wi-Fi", None)
                .control(Switch::new(state.wifi_enabled, "Wi-Fi", move |on: bool| {
                    services.act(Act::SetWifi(on))
                }))
                .into_element(),
        ];
        if let Some(current) = wifi
            .current
            .clone()
            .filter(|_| wifi.link != Link::Disconnected)
        {
            let at = at.clone();
            top.push(
                r.row("current", current.ssid.clone(), None)
                    .description(link_word(wifi.link))
                    .leading(signal(current.strength, current.secured))
                    .control(
                        isle_ui::Button::new("Details…")
                            .on_press(move |_| super::open(nav, &at, "Details…")),
                    )
                    .into_element(),
            );
        }
        let joined = wifi
            .current
            .as_ref()
            .filter(|_| wifi.link != Link::Disconnected)
            .map(|c| c.ssid.clone());
        let connect = |network: isle_network::Network| {
            let device = wifi.path.clone();
            isle_ui::Button::new("Connect").small().on_press(move |_| {
                services.act(Act::Join {
                    device: device.clone(),
                    network: network.clone(),
                })
            })
        };
        // The joined network is the row above; the rest of the known ones, in range or not.
        let known: Vec<Element> = state
            .known
            .iter()
            .filter(|k| joined.as_ref() != Some(&k.ssid))
            .map(|k| {
                let (paths, auto) = (k.paths.clone(), k.auto_join);
                let nearby = wifi.networks.iter().find(|n| n.ssid == k.ssid).map(|n| {
                    isle_network::Network {
                        known: Some(k.path.clone()),
                        ..n.clone()
                    }
                });
                let mut row = r.row(&format!("known:{}", k.ssid), k.ssid.clone(), None);
                if let Some(n) = &nearby {
                    row = row.leading(signal(n.strength, n.secured));
                }
                let menu = MoreMenu {
                    alt: format!("{} options", k.ssid),
                    items: vec![
                        ("Auto-Join".into(), auto),
                        ("Forget This Network…".into(), false),
                    ],
                    on_choose: EventHandler::new(move |i: usize| {
                        for saved in &paths {
                            services.act(match i {
                                0 => Act::AutoJoin {
                                    saved: saved.clone(),
                                    on: !auto,
                                },
                                _ => Act::Forget(saved.clone()),
                            })
                        }
                    }),
                };
                match nearby {
                    Some(n) => row.control(
                        rect()
                            .horizontal()
                            .cross_align(Alignment::Center)
                            .spacing(8.)
                            .child(connect(n))
                            .child(menu),
                    ),
                    None => row.control(menu),
                }
                .into_element()
            })
            .collect();
        // Networks in range that are neither joined nor known.
        let others: Vec<Element> = wifi
            .networks
            .iter()
            .filter(|n| joined.as_ref() != Some(&n.ssid))
            .filter(|n| !state.known.iter().any(|k| k.ssid == n.ssid))
            .map(|n| {
                r.row(&format!("network:{}", n.ssid), n.ssid.clone(), None)
                    .leading(signal(n.strength, n.secured))
                    .control(connect(n.clone()))
                    .into_element()
            })
            .collect();
        let sheet = self.at.sub.clone();
        rect()
            .width(Size::fill())
            .spacing(20.)
            .child(form::group(None, top))
            .maybe(state.wifi_enabled && !known.is_empty(), |el| {
                el.child(form::group(Some("Known networks".into()), known))
            })
            .maybe(state.wifi_enabled, |el| {
                el.child(if others.is_empty() {
                    form::group(
                        Some("Other networks".into()),
                        vec![
                            form::Row::new("Looking for networks…")
                                .enabled(false)
                                .into_element(),
                        ],
                    )
                    .into_element()
                } else {
                    form::group(Some("Other networks".into()), others).into_element()
                })
                .child(ui::foot(vec![(
                    "Join other network…".into(),
                    EventHandler::new({
                        let at = at.clone();
                        move |_| super::open(nav, &at, "Join other network…")
                    }),
                )]))
            })
            .maybe(sheet.as_deref() == Some("Details…"), |el| {
                el.child(WifiDetails { at: at.clone() })
            })
            .maybe(sheet.as_deref() == Some("Join other network…"), |el| {
                el.child(JoinOther {
                    at: at.clone(),
                    device: wifi.path.clone(),
                })
            })
            .into_element()
    }
}

#[derive(PartialEq)]
struct WifiDetails {
    at: Location,
}

impl Component for WifiDetails {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let services = crate::services::Services::get();
        let r = Rows::new(&self.at);
        let nav = Nav::get();
        let state = services.network.read().state.clone();
        let wifi = state.wifi.clone();
        let details = use_details(wifi.as_ref().map(|w| w.path.clone()));
        let mut forgetting = use_state(|| false);
        let current = wifi.as_ref().and_then(|w| w.current.clone());
        let ssid = current.as_ref().map(|c| c.ssid.clone()).unwrap_or_default();
        let saved = state.known.iter().find(|k| k.ssid == ssid).cloned();
        let at = self.at.clone();
        let done = EventHandler::new({
            let at = at.clone();
            move |_| super::close(nav, &at)
        });
        if *forgetting.read() {
            let saved = saved.clone();
            return ui::sheet(
                360.,
                vec![ui::alert_text(
                    &format!("Forget “{ssid}”?"),
                    "This computer won't join it again until you enter its password.",
                )],
                vec![
                    (
                        "Cancel".into(),
                        EventHandler::new(move |_| forgetting.set(false)),
                    ),
                    (
                        "Forget".into(),
                        EventHandler::new(move |_| {
                            if let Some(saved) = &saved {
                                services.act(Act::Forget(saved.path.clone()));
                            }
                            super::close(nav, &at);
                        }),
                    ),
                ],
            );
        }
        let mut rows = Vec::new();
        if let Some(saved) = &saved {
            let (path, auto) = (saved.path.clone(), saved.auto_join);
            rows.push(
                r.switch_with(
                    "auto-join",
                    "Automatically join this network",
                    auto,
                    move |on| {
                        services.act(Act::AutoJoin {
                            saved: path.clone(),
                            on,
                        })
                    },
                )
                .into_element(),
            );
        }
        if let Some(details) = details.read().clone() {
            rows.extend(detail_rows(&r, &details, "Wi-Fi address"));
        }
        rows.push(
            r.info(
                "security",
                "Security",
                if current.as_ref().is_some_and(|c| c.secured) {
                    "WPA2/WPA3 Personal"
                } else {
                    "None"
                },
            )
            .into_element(),
        );
        ui::sheet(
            520.,
            vec![
                rect()
                    .horizontal()
                    .cross_align(Alignment::Center)
                    .spacing(t.space_s)
                    .child(text::line(
                        &theme,
                        text::Style::Headline,
                        colour(t.colour_text),
                        ssid.clone(),
                    ))
                    .map(current.as_ref(), |el, c| {
                        el.child(signal(c.strength, c.secured))
                    })
                    .into_element(),
                form::group(None, rows).into_element(),
                rect()
                    .child(
                        isle_ui::Button::new("Forget This Network…")
                            .kind(isle_ui::button::Kind::Plain)
                            .enabled(saved.is_some())
                            .on_press(move |_| forgetting.set(true)),
                    )
                    .into_element(),
            ],
            vec![("Done".into(), done)],
        )
    }
}

#[derive(PartialEq)]
struct JoinOther {
    at: Location,
    device: String,
}

impl Component for JoinOther {
    fn render(&self) -> impl IntoElement {
        let services = crate::services::Services::get();
        let nav = Nav::get();
        let name = use_state(String::new);
        let mut security = use_state(|| 1usize);
        let at = self.at.clone();
        let device = self.device.clone();
        let cancel = EventHandler::new({
            let at = at.clone();
            move |_| super::close(nav, &at)
        });
        ui::sheet(
            400.,
            vec![
                form::group(
                    None,
                    vec![
                        form::Row::new("Network name")
                            .control(
                                isle_ui::TextField::new(name, "Network name").width(Size::px(200.)),
                            )
                            .into_element(),
                        form::Row::new("Security")
                            .control(form::PopUp::new(
                                vec![
                                    "None".into(),
                                    "WPA2/WPA3 Personal".into(),
                                    "WPA3 Personal".into(),
                                    "WPA2 Enterprise".into(),
                                ],
                                *security.read(),
                                "Security",
                                move |i: usize| security.set(i),
                            ))
                            .into_element(),
                    ],
                )
                .into_element(),
            ],
            vec![
                ("Cancel".into(), cancel),
                (
                    "Join".into(),
                    EventHandler::new(move |_| {
                        let ssid = name.peek().trim().to_owned();
                        if ssid.is_empty() {
                            return;
                        }
                        services.act(Act::JoinHidden {
                            device: device.clone(),
                            ssid,
                            secured: *security.peek() > 0,
                        });
                        super::close(nav, &at);
                    }),
                ),
            ],
        )
    }
}

#[derive(PartialEq)]
pub struct Bluetooth {
    pub at: Location,
}

impl Component for Bluetooth {
    fn render(&self) -> impl IntoElement {
        let services = use_follow(&[Follow::Bluetooth]);
        let r = Rows::new(&self.at);
        let theme = isle_ui::theme();
        let t = &theme.tokens;
        let state = services.bluetooth.read().state.clone();
        let adapter = state.adapter.clone();
        // Discovers and is discoverable while shown and powered.
        let path = adapter
            .as_ref()
            .filter(|a| a.powered)
            .map(|a| a.path.clone());
        let discovering = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(None::<String>)));
        if *discovering.borrow() != path {
            if let Some(adapter) = discovering.borrow().clone() {
                services.act(Act::Discover { adapter, on: false });
            }
            if let Some(adapter) = path.clone() {
                services.act(Act::Discover { adapter, on: true });
            }
            *discovering.borrow_mut() = path;
        }
        use_drop({
            let discovering = discovering.clone();
            move || {
                if let Some(adapter) = discovering.borrow().clone() {
                    services.act(Act::Discover { adapter, on: false });
                }
            }
        });
        let mut renaming = use_state(|| None::<(String, String)>);
        let Some(adapter) = adapter else {
            return ui::missing("No Bluetooth adapter is connected.");
        };
        let path = adapter.path.clone();
        let mut power = r.row("bluetooth", "Bluetooth", None).control(Switch::new(
            adapter.powered,
            "Bluetooth",
            move |on: bool| {
                services.act(Act::SetBluetooth {
                    adapter: path.clone(),
                    on,
                })
            },
        ));
        if adapter.powered {
            power = power.description(format!("Now discoverable as “{}”.", adapter.name));
        }
        let mine: Vec<Element> = state
            .devices
            .iter()
            .filter(|d| d.paired)
            .map(|d| {
                let mut status = if d.connected {
                    "Connected".to_owned()
                } else {
                    "Not connected".to_owned()
                };
                if let Some(battery) = d.battery {
                    status.push_str(&format!(" · {battery}%"));
                }
                let (device, adapter, connected, name) = (
                    d.path.clone(),
                    adapter.path.clone(),
                    d.connected,
                    d.name.clone(),
                );
                r.row(&d.path, d.name.clone(), None)
                    .leading(Glyph::new(d.glyph(), 18., colour(t.colour_text_2)))
                    .description(status)
                    .control(MoreMenu {
                        alt: format!("{} options", d.name),
                        items: vec![
                            (
                                if connected { "Disconnect" } else { "Connect" }.into(),
                                false,
                            ),
                            ("Rename…".into(), false),
                            ("Forget This Device…".into(), false),
                        ],
                        on_choose: EventHandler::new(move |i: usize| match i {
                            0 if connected => services.act(Act::BtDisconnect(device.clone())),
                            0 => services.act(Act::BtConnect(device.clone())),
                            1 => renaming.set(Some((device.clone(), name.clone()))),
                            _ => services.act(Act::BtForget {
                                adapter: adapter.clone(),
                                device: device.clone(),
                            }),
                        }),
                    })
                    .into_element()
            })
            .collect();
        let nearby: Vec<Element> = state
            .devices
            .iter()
            .filter(|d| !d.paired)
            .map(|d| {
                let device = d.path.clone();
                r.row(&d.path, d.name.clone(), None)
                    .leading(Glyph::new(d.glyph(), 18., colour(t.colour_text_2)))
                    .control(
                        isle_ui::Button::new("Connect")
                            .small()
                            .on_press(move |_| services.act(Act::BtPair(device.clone()))),
                    )
                    .into_element()
            })
            .collect();
        let rename = renaming.read().clone();
        rect()
            .width(Size::fill())
            .spacing(20.)
            .child(form::group(None, vec![power.into_element()]))
            .maybe(adapter.powered && !mine.is_empty(), |el| {
                el.child(form::group(Some("My devices".into()), mine))
            })
            .maybe(adapter.powered, |el| {
                el.child(ui::heading(if adapter.discovering {
                    "Nearby devices · Looking…"
                } else {
                    "Nearby devices"
                }))
                .child(if nearby.is_empty() {
                    form::group(
                        None,
                        vec![
                            form::Row::new("No devices found")
                                .enabled(false)
                                .into_element(),
                        ],
                    )
                    .into_element()
                } else {
                    form::group(None, nearby).into_element()
                })
            })
            .map(rename, |el, (device, name)| {
                el.child(ui::Ask {
                    title: "Rename".into(),
                    placeholder: name.clone(),
                    initial: name,
                    on_done: EventHandler::new(move |text: String| {
                        services.act(Act::BtRename {
                            device: device.clone(),
                            name: text.trim().to_owned(),
                        });
                        renaming.set(None);
                    }),
                    on_cancel: EventHandler::new(move |_| renaming.set(None)),
                })
            })
            .into_element()
    }
}

#[derive(PartialEq)]
pub struct Network {
    pub at: Location,
}

impl Component for Network {
    fn render(&self) -> impl IntoElement {
        let services = use_follow(&[Follow::Network, Follow::Vpn]);
        let r = Rows::new(&self.at);
        let nav = Nav::get();
        let state = services.network.read().state.clone();
        let proton = services.vpn.read().state.proton.clone();
        if self.at.sub.as_deref() == Some("Ethernet") {
            return Ethernet {
                at: self.at.clone(),
            }
            .into_element();
        }
        let mut rows = Vec::new();
        if let Some(wired) = &state.wired {
            let at = self.at.clone();
            rows.push(
                r.row("ethernet", "Ethernet", None)
                    .leading(dot(wired.link))
                    .opens(
                        Some(if wired.link == Link::Unavailable {
                            "Cable unplugged".into()
                        } else {
                            link_word(wired.link).into()
                        }),
                        move |_| super::open(nav, &at, "Ethernet"),
                    )
                    .into_element(),
            );
        }
        if let Some(wifi) = &state.wifi {
            let word = if !state.wifi_enabled {
                "Off"
            } else {
                link_word(wifi.link)
            };
            rows.push(
                r.row("wi-fi", "Wi-Fi", None)
                    .leading(dot(wifi.link))
                    .opens(Some(word.into()), move |_| nav.go(Location::pane("wi-fi")))
                    .into_element(),
            );
        }
        if !state.vpns.is_empty() || proton.account.signed_in() {
            let connected = state.vpns.iter().find(|v| v.link == Link::Connected);
            let link = connected.map_or(Link::Disconnected, |v| v.link);
            let word = match connected {
                Some(v) if v.service.as_deref() == Some("proton") => match &proton.server {
                    Some(s) => format!("Proton, {}", s.place()),
                    None => "Proton".into(),
                },
                Some(v) => v.name.clone(),
                None => link_word(link).into(),
            };
            rows.push(
                r.row("vpn", "VPN", None)
                    .leading(dot(link))
                    .opens(Some(word), move |_| nav.go(Location::pane("vpn")))
                    .into_element(),
            );
        }
        if rows.is_empty() {
            return ui::missing("No network devices.");
        }
        form::group(None, rows).into_element()
    }
}

#[derive(PartialEq)]
struct Ethernet {
    at: Location,
}

impl Component for Ethernet {
    fn render(&self) -> impl IntoElement {
        let services = crate::services::Services::get();
        let r = Rows::new(&self.at);
        let wired = services.network.read().state.wired.clone();
        let details = use_details(wired.as_ref().map(|w| w.path.clone()));
        let mut rows = vec![
            r.info(
                "status",
                "Status",
                wired.as_ref().map_or("Unavailable", |w| link_word(w.link)),
            )
            .leading(dot(wired.as_ref().map_or(Link::Unavailable, |w| w.link)))
            .into_element(),
        ];
        if let Some(details) = details.read().clone() {
            rows.push(
                r.info(
                    "speed",
                    "Speed",
                    details.speed.map_or("—".to_owned(), |s| {
                        if s >= 1000 {
                            format!("{} Gb/s", s / 1000)
                        } else {
                            format!("{s} Mb/s")
                        }
                    }),
                )
                .into_element(),
            );
            rows.push(
                r.info("configure", "Configure IPv4", "Using DHCP")
                    .into_element(),
            );
            rows.extend(detail_rows(&r, &details, "Hardware address"));
        }
        rect()
            .width(Size::fill())
            .spacing(20.)
            .child(ui::sub_header(
                "globe",
                "Ethernet",
                "The wired connection's addresses and speed.",
            ))
            .child(form::group(None, rows))
            .into_element()
    }
}

/// Proton's options in the order the card lists them; others follow as the tool gives them.
const OPTION_ORDER: &[&str] = &[
    "kill-switch",
    "netshield",
    "vpn-accelerator",
    "moderate-nat",
    "port-forwarding",
    "ipv6",
    "custom-dns",
    "anonymous-crash-reports",
];

/// An option's label and, where it needs one, its sentence.
fn option_words(key: &str) -> (String, Option<&'static str>) {
    let (label, description) = match key {
        "kill-switch" => (
            "Kill switch",
            Some("Blocks the internet if the VPN drops, until you disconnect."),
        ),
        "netshield" => (
            "NetShield",
            Some("Blocks harmful sites, and ads and trackers if chosen."),
        ),
        "vpn-accelerator" => ("VPN Accelerator", None),
        "moderate-nat" => (
            "Moderate NAT",
            Some("Lets games and peer-to-peer apps reach you more easily."),
        ),
        "port-forwarding" => ("Port forwarding", None),
        "ipv6" => ("IPv6", None),
        "custom-dns" => ("Custom DNS", None),
        "anonymous-crash-reports" => ("Send anonymous crash reports", None),
        other => {
            let words = other.replace('-', " ");
            let mut chars = words.chars();
            let label = chars
                .next()
                .map(|c| c.to_uppercase().chain(chars).collect())
                .unwrap_or_default();
            return (label, None);
        }
    };
    (label.to_owned(), description)
}

/// A value of the tool's in words: NetShield's `malware-only` is "Malware".
fn value_word(key: &str, value: &str) -> String {
    match (key, value) {
        ("netshield", "malware-only") => "Malware".into(),
        ("netshield", "malware-ads-trackers") => "Malware, ads and trackers".into(),
        (_, "off") => "Off".into(),
        (_, "on") => "On".into(),
        (_, v) => v.to_owned(),
    }
}

fn option_row(r: &Rows, setting: &isle_network::services::Setting, services: crate::services::Services) -> Element {
    let (label, description) = option_words(&setting.key);
    let row = r.row(&setting.key, label.clone(), None);
    let row = match description {
        Some(d) => row.description(d),
        None => row,
    };
    let theme = isle_ui::theme();
    let t = &theme.tokens;
    let quiet = |words: String| text::line(&theme, text::Style::Body, colour(t.colour_text_2), words);
    if setting.locked {
        return row.control(quiet("Needs a paid plan".into())).into_element();
    }
    let word = setting.word().to_owned();
    if setting.key == "custom-dns" {
        // Its servers are set with the tool's `--dns`; Settings shows them.
        let servers = setting.value.trim_start_matches(&word).trim().trim_matches(['[', ']']).to_owned();
        let shown = if word == "off" || servers.is_empty() { value_word("", &word) } else { servers };
        return row.control(quiet(shown)).into_element();
    }
    let key = setting.key.clone();
    let values = setting.values.clone();
    if values.len() == 2 && values[0] == "off" {
        let on = word != "off";
        return row
            .control(Switch::new(on, label, move |on: bool| {
                services.act(Act::ProtonSet {
                    key: key.clone(),
                    value: values[usize::from(on)].clone(),
                })
            }))
            .into_element();
    }
    let labels: Vec<String> = values.iter().map(|v| value_word(&key, v)).collect();
    let selected = values.iter().position(|v| *v == word).unwrap_or(0);
    row.control(form::PopUp::new(labels, selected, label, move |i: usize| {
        services.act(Act::ProtonSet {
            key: key.clone(),
            value: values[i].clone(),
        })
    }))
    .into_element()
}

/// The foot's "Add VPN Configuration" and the menu it opens.
#[derive(Clone, PartialEq)]
struct AddConfiguration {
    on_import: EventHandler<()>,
}

impl Component for AddConfiguration {
    fn render(&self) -> impl IntoElement {
        use isle_ui::menu::{MenuEntry, MenuEvent, MenuItem};
        let theme = use_theme();
        let t = &theme.tokens;
        let mut open = use_state(|| false);
        let entries = std::rc::Rc::new(vec![MenuEntry::Item(MenuItem::new(0, "Import from File…"))]);
        let on_import = self.on_import.clone();
        let button = isle_ui::Button::new("Add VPN Configuration")
            .on_press(move |_| open.toggle());
        rect()
            .width(Size::fill())
            .margin((-t.space_m, 0., 0., 0.))
            .horizontal()
            .main_align(Alignment::End)
            .child(isle_ui::AnchoredMenu::new(button, entries, *open.read(), move |event| match event {
                MenuEvent::Chosen(_) => {
                    open.set(false);
                    on_import.call(());
                }
                MenuEvent::Back => open.set(false),
                _ => {}
            }))
    }
}

/// On demand: its switch, the VPN it connects and the Wi-Fi networks it trusts.
#[derive(PartialEq)]
struct OnDemand {
    at: Location,
}

impl Component for OnDemand {
    fn render(&self) -> impl IntoElement {
        use isle_settings::Value;
        let services = crate::services::Services::get();
        let r = Rows::new(&self.at);
        let desktop = r.desktop;
        let mut adding = use_state(|| false);
        let mut picked = use_state(|| 0usize);
        let on = r.bool("vpn.on-demand");
        let trusted = r.list("vpn.trusted-networks");
        let state = services.network.read().state.clone();
        let here = state
            .wifi
            .as_ref()
            .filter(|w| w.link == Link::Connected)
            .and_then(|w| w.current.as_ref())
            .map(|c| c.ssid.clone());
        let switch = {
            let (trusted, here) = (trusted.clone(), here.clone());
            r.row("on-demand", "Connect on networks you don't trust", Some("vpn.on-demand"))
                .description(
                    "Connects when you join a Wi-Fi network not listed below, and disconnects \
                     on one that is. Wired networks are trusted.",
                )
                .control(Switch::new(on, "Connect on networks you don't trust", move |on: bool| {
                    // The network in use is trusted as on demand starts, so it acts only on
                    // the next one joined.
                    if on && let Some(here) = &here && !trusted.contains(here) {
                        let mut list = trusted.clone();
                        list.insert(0, here.clone());
                        desktop.set("vpn.trusted-networks", Value::List(list));
                    }
                    desktop.set("vpn.on-demand", Value::Bool(on));
                }))
        };
        let mut rows = vec![switch.into_element()];
        if on {
            let proton = services.vpn.read().state.proton.clone();
            let mut choices: Vec<(String, String)> = Vec::new();
            if !matches!(proton.account, isle_network::services::Account::Absent) {
                choices.push(("proton:fastest".into(), "Proton VPN · Fastest".into()));
            }
            for v in state.vpns.iter().filter(|v| v.service.is_none()) {
                choices.push((format!("connection:{}", v.name), v.name.clone()));
            }
            let current = r.str("vpn.on-demand-vpn").unwrap_or_default();
            if !choices.iter().any(|(v, _)| *v == current) {
                choices.push((current.clone(), current.clone()));
            }
            let selected = choices.iter().position(|(v, _)| *v == current).unwrap_or(0);
            let labels = choices.iter().map(|(_, l)| l.clone()).collect();
            rows.push(
                r.row("on-demand-vpn", "Connect to", Some("vpn.on-demand-vpn"))
                    .control(form::PopUp::new(labels, selected, "Connect to", move |i: usize| {
                        desktop.set("vpn.on-demand-vpn", Value::Str(choices[i].0.clone()))
                    }))
                    .into_element(),
            );
        }
        let mut group = rect()
            .width(Size::fill())
            .spacing(20.)
            .child(form::group(Some("On demand".into()), rows));
        if on {
            let removing = trusted.clone();
            group = group.child(ListEditor {
                title: Some("Trusted networks".into()),
                items: trusted.iter().map(|n| (n.clone(), None)).collect(),
                empty: "No networks".into(),
                on_add: EventHandler::new(move |_| {
                    picked.set(0);
                    adding.set(true);
                }),
                on_remove: EventHandler::new(move |i: usize| {
                    let mut list = removing.clone();
                    if i < list.len() {
                        list.remove(i);
                        desktop.set("vpn.trusted-networks", Value::List(list));
                    }
                }),
                on_move: None,
                on_open: None,
            });
        }
        if *adding.read() {
            // Known Wi-Fi networks not yet trusted, the one in use first.
            let mut offered: Vec<String> = here.into_iter().collect();
            for k in &state.known {
                if !offered.contains(&k.ssid) {
                    offered.push(k.ssid.clone());
                }
            }
            offered.retain(|n| !trusted.contains(n));
            let body = if offered.is_empty() {
                vec![ui::alert_text("Trust a network", "Every Wi-Fi network this computer knows is trusted.")]
            } else {
                vec![
                    ui::alert_text("Trust a network", "On demand leaves this network alone."),
                    form::group(
                        None,
                        vec![
                            form::Row::new("Network")
                                .control(form::PopUp::new(
                                    offered.clone(),
                                    (*picked.read()).min(offered.len() - 1),
                                    "Network",
                                    move |i: usize| picked.set(i),
                                ))
                                .into_element(),
                        ],
                    )
                    .into_element(),
                ]
            };
            let mut buttons = vec![("Cancel".to_owned(), EventHandler::new(move |_| adding.set(false)))];
            if !offered.is_empty() {
                let trusted = trusted.clone();
                buttons.push((
                    "Trust".to_owned(),
                    EventHandler::new(move |_| {
                        let mut list = trusted.clone();
                        if let Some(n) = offered.get(*picked.peek()) {
                            list.push(n.clone());
                        }
                        desktop.set("vpn.trusted-networks", Value::List(list));
                        adding.set(false);
                    }),
                ));
            }
            group = group.child(ui::sheet(360., body, buttons));
        }
        group.into_element()
    }
}

#[derive(PartialEq)]
pub struct Vpn {
    pub at: Location,
}

impl Component for Vpn {
    fn render(&self) -> impl IntoElement {
        use isle_network::services::Account;
        let services = use_follow(&[Follow::Network, Follow::Vpn]);
        let r = Rows::new(&self.at);
        let theme = isle_ui::theme();
        let t = &theme.tokens;
        let mut signing_out = use_state(|| false);
        let vpns: Vec<isle_network::Vpn> = services
            .network
            .read()
            .state
            .vpns
            .iter()
            .filter(|v| v.service.is_none())
            .cloned()
            .collect();
        let proton = services.vpn.read().state.proton.clone();
        let mut imported = services.imported;
        let added = match &*imported.read() {
            Some(crate::services::Imported::Added(name)) => Some(name.clone()),
            _ => None,
        };
        let (app, window, worker) = (isle_app::app(), isle_app::this_window(), isle_app::worker());
        let import = EventHandler::new(move |_| {
            let Some(bus) = app.bus() else { return };
            let parent = app.export(window).unwrap_or_default();
            let mut globs = vec!["*.conf".to_owned()];
            if isle_network::import::openvpn_available() {
                globs.push("*.ovpn".to_owned());
            }
            let wanted = isle_app::portal::Wanted {
                title: "Import VPN Configuration".into(),
                types: vec![("WireGuard (.conf) or OpenVPN (.ovpn)".into(), globs)],
                folder: std::env::home_dir()
                    .map(|h| h.join("Downloads"))
                    .filter(|d| d.is_dir()),
                ..Default::default()
            };
            // zbus's streams are dropped on the worker's runtime, so the asking runs there.
            let job = worker.spawn(async move {
                isle_app::portal::choose_file(&bus, &parent, wanted).await
            });
            spawn(async move {
                match job.await {
                    Ok(Ok(Some(file))) => services.act(Act::Import(file)),
                    Ok(Ok(None)) => {}
                    Ok(Err(err)) => tracing::warn!("no file chooser: {err}"),
                    Err(err) => tracing::warn!("no file chooser: {err}"),
                }
            });
        });

        let mut body = rect().width(Size::fill()).spacing(20.);
        let shown_proton = !matches!(proton.account, Account::Absent | Account::Reading);
        if shown_proton {
            let (description, button) = match &proton.account {
                Account::SignedIn(who) => {
                    let place = match &proton.server {
                        Some(s) => {
                            let load = s.load.map(|l| format!(" · {l}% load")).unwrap_or_default();
                            format!("Connected to {}, {}{load}", s.name, s.place())
                        }
                        None => "Not connected".into(),
                    };
                    (format!("{who} · {place}"), "Sign Out…")
                }
                Account::Lapsed(_) => (
                    "Your sign-in has lapsed. Sign in again to connect.".into(),
                    "Sign In…",
                ),
                _ => ("Signed out.".into(), "Sign In…"),
            };
            let signed_in = proton.account.signed_in();
            let card = r
                .row("proton", "Proton VPN", None)
                .leading(Glyph::new("shield", 20., colour(t.colour_text)))
                .description(description)
                .control(isle_ui::Button::new(button).small().on_press(move |_| {
                    if signed_in {
                        signing_out.set(true);
                    } else {
                        services.act(Act::ProtonSignIn);
                    }
                }));
            body = body.child(form::group(None, vec![card.into_element()]));
            if signed_in && !proton.settings.is_empty() {
                let mut settings = proton.settings.clone();
                settings.sort_by_key(|s| OPTION_ORDER.iter().position(|k| *k == s.key).unwrap_or(usize::MAX));
                let rows = settings.iter().map(|s| option_row(&r, s, services)).collect();
                body = body.child(form::group(Some("Proton VPN options".into()), rows));
            }
        }
        if !vpns.is_empty() {
            let rows: Vec<Element> = vpns
                .iter()
                .map(|v| {
                    let on = v.link == Link::Connected || v.link == Link::Connecting;
                    let (saved, active, path) = (v.path.clone(), v.active.clone(), v.path.clone());
                    let new = added.as_deref() == Some(v.name.as_str());
                    r.row(&v.path, v.name.clone(), None)
                        .leading(Glyph::new("isle-vpn", 18., colour(t.colour_text)))
                        .description(format!("{} · {}", v.kind, link_word(v.link)))
                        .control(
                            rect()
                                .horizontal()
                                .cross_align(Alignment::Center)
                                .spacing(t.space_s)
                                .maybe(new, |el| {
                                    el.child(
                                        rect()
                                            .padding((1., 6.))
                                            .corner_radius(6.)
                                            .background(colour(t.colour_fill_strong))
                                            .child(text::line(
                                                &theme,
                                                text::Style::Footnote,
                                                colour(t.colour_text_2),
                                                "New",
                                            )),
                                    )
                                })
                                .child(Switch::new(on, v.name.clone(), move |on: bool| {
                                    if on {
                                        services.act(Act::Activate(saved.clone()))
                                    } else if let Some(active) = &active {
                                        services.act(Act::Deactivate(active.clone()))
                                    }
                                }))
                                .child(MoreMenu {
                                    alt: format!("{} options", v.name),
                                    items: vec![("Remove…".into(), false)],
                                    on_choose: EventHandler::new(move |_| {
                                        services.act(Act::Forget(path.clone()))
                                    }),
                                }),
                        )
                        .into_element()
                })
                .collect();
            body = body.child(form::group(Some("Connections".into()), rows));
        } else if !shown_proton {
            body = body.child(ui::missing("No VPNs"));
        }
        body = body.child(AddConfiguration { on_import: import });
        if shown_proton || !vpns.is_empty() {
            body = body.child(OnDemand { at: self.at.clone() });
        }
        if *signing_out.read() {
            body = body.child(ui::sheet(
                360.,
                vec![ui::alert_text(
                    "Sign out of Proton VPN?",
                    "Its places and options need you signed in again.",
                )],
                vec![
                    ("Cancel".into(), EventHandler::new(move |_| signing_out.set(false))),
                    (
                        "Sign Out".into(),
                        EventHandler::new(move |_| {
                            services.act(Act::ProtonSignOut);
                            signing_out.set(false);
                        }),
                    ),
                ],
            ));
        }
        if let Some(crate::services::Imported::Refused(refused)) = imported.read().clone() {
            body = body.child(ui::sheet(
                420.,
                vec![ui::alert_text(
                    &format!("“{}” can't be imported", refused.file),
                    &refused.why,
                )],
                vec![("OK".into(), EventHandler::new(move |_| imported.set(None)))],
            ));
        }
        body.into_element()
    }
}
