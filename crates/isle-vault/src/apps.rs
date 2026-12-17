//! Isle's table of apps and the sites they sign in to, and matching by registrable domain.

use crate::Entry;

/// App ids, as Wayland's `app_id` or X11's class gives them, lower case; and their sites.
const TABLE: &[(&[&str], &[&str])] = &[
    (
        &["discord", "com.discordapp.discord", "vesktop", "dev.vencord.vesktop"],
        &["discord.com"],
    ),
    (&["slack", "com.slack.slack"], &["slack.com"]),
    (
        &["signal", "signal-desktop", "org.signal.signal"],
        &["signal.org"],
    ),
    (
        &["steam", "com.valvesoftware.steam", "steamwebhelper"],
        &["steampowered.com", "steamcommunity.com"],
    ),
    (
        &["battle.net.exe", "battle.net", "battle.net launcher.exe"],
        &["battle.net", "blizzard.com"],
    ),
    (
        &["code", "code-oss", "code-url-handler", "com.visualstudio.code", "vscodium"],
        &["github.com"],
    ),
    (
        &["proton-mail", "proton mail", "me.proton.mail"],
        &["proton.me"],
    ),
];

/// The sites `app` signs in to, from the table.
pub fn sites(app: &str) -> &'static [&'static str] {
    let app = app.to_lowercase();
    TABLE
        .iter()
        .find(|(ids, _)| ids.contains(&app.as_str()))
        .map_or(&[], |(_, sites)| sites)
}

/// Two-label public suffixes the domains in Isle's reach use.
const SUFFIXES: &[&str] = &[
    "co.uk", "org.uk", "ac.uk", "gov.uk", "com.au", "net.au", "org.au", "co.nz", "co.jp",
    "com.br", "co.in", "com.cn", "com.mx", "co.za",
];

/// A website's host: no scheme, credentials, port, path or `www.`.
pub fn host(website: &str) -> String {
    let rest = website.split_once("://").map_or(website, |(_, r)| r);
    let rest = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let rest = rest.rsplit_once('@').map_or(rest, |(_, r)| r);
    let host = rest.split(':').next().unwrap_or(rest);
    host.trim_end_matches('.').to_lowercase()
}

/// A host's registrable domain: its public suffix and one label more.
pub fn registrable(website: &str) -> String {
    let host = host(website);
    let labels: Vec<&str> = host.split('.').filter(|l| !l.is_empty()).collect();
    if labels.len() <= 2 {
        return labels.join(".");
    }
    let tail2 = labels[labels.len() - 2..].join(".");
    let keep = if SUFFIXES.contains(&tail2.as_str()) { 3 } else { 2 };
    labels[labels.len().saturating_sub(keep)..].join(".")
}

/// Whether `entry` signs in to one of `sites`.
pub fn matches(entry: &Entry, sites: &[&str]) -> bool {
    let wanted: Vec<String> = sites.iter().map(|s| registrable(s)).collect();
    entry
        .websites
        .iter()
        .any(|w| wanted.contains(&registrable(w)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EntryId, EntryKind, SourceId};

    fn entry(websites: &[&str]) -> Entry {
        Entry {
            id: EntryId {
                source: SourceId::Keyring,
                key: "/1".into(),
            },
            kind: EntryKind::Login,
            title: "t".into(),
            user: None,
            websites: websites.iter().map(|s| s.to_string()).collect(),
            vault: "Login".into(),
            totp: false,
        }
    }

    #[test]
    fn a_registrable_domain_keeps_its_suffix_and_one_label() {
        assert_eq!(registrable("https://www.discord.com/login"), "discord.com");
        assert_eq!(registrable("account.battle.net"), "battle.net");
        assert_eq!(registrable("https://user@id.example.co.uk:8443/x"), "example.co.uk");
        assert_eq!(registrable("localhost"), "localhost");
    }

    #[test]
    fn an_app_matches_its_sites_by_domain() {
        assert!(matches(&entry(&["https://discord.com/app"]), sites("Discord")));
        assert!(matches(&entry(&["eu.battle.net"]), sites("battle.net.exe")));
        assert!(!matches(&entry(&["https://discord.gg"]), sites("discord")));
        assert!(!matches(&entry(&["github.com"]), sites("unknown")));
    }
}
