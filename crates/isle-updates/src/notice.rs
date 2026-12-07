//! CachyOS's update notice, which pacman accepts unseen under `--noconfirm` (B190).

use std::path::Path;

use serde::{Deserialize, Serialize};

pub const URL: &str = "https://iso-stats.cachyos.org/api/v2/last_update_notice";

/// The server's answer when there is no notice, sent with status 404.
const NONE: &str = "No notice found";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub id: String,
    pub body: String,
}

/// The server's answer: `Some(None)` for no notice, `None` for an answer that isn't one.
pub fn parse(status: u16, body: &str) -> Option<Option<Notice>> {
    if body.trim() == NONE {
        return Some(None);
    }
    if status != 200 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let text = |k: &str| {
        v.get(k)
            .and_then(|s| s.as_str())
            .unwrap_or_default()
            .to_string()
    };
    let (id, body) = (text("id"), text("body"));
    if !v.is_object() {
        return None;
    }
    Some((!id.is_empty() && !body.is_empty()).then(|| Notice {
        id,
        body: body.replace("\\n", "\n"),
    }))
}

/// Whether pacman shows CachyOS's notices here: a `cachyos` repository is configured.
pub fn applies(pacman_conf: &str) -> bool {
    pacman_conf.lines().any(|l| {
        let l = l.trim();
        l.starts_with('[') && l.ends_with(']') && l.contains("cachyos")
    })
}

/// The id of the notice pacman last accepted, which it keeps in its local database.
pub fn seen(root: &Path) -> String {
    std::fs::read_to_string(root.join("var/lib/pacman/local/CACHY_UPDATE_NOTICE"))
        .unwrap_or_default()
}

/// The notice not yet accepted, from `answer` and what pacman has seen.
pub fn pending(answer: Option<Notice>, seen: &str) -> Option<Notice> {
    answer.filter(|n| n.id != seen.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_s_answers() {
        assert_eq!(parse(404, "No notice found"), Some(None));
        assert_eq!(
            parse(
                200,
                r#"{"id":"2026-12-01","body":"Run this first:\\nsudo pacman -Sy archlinux-keyring"}"#
            ),
            Some(Some(Notice {
                id: "2026-12-01".into(),
                body: "Run this first:\nsudo pacman -Sy archlinux-keyring".into()
            }))
        );
        assert_eq!(parse(200, r#"{"id":"","body":"x"}"#), Some(None));
        assert_eq!(parse(502, "<html>Bad gateway</html>"), None);
        assert_eq!(parse(200, "not json"), None);
    }

    #[test]
    fn a_notice_seen_is_not_pending() {
        let n = Notice {
            id: "7".into(),
            body: "b".into(),
        };
        assert_eq!(pending(Some(n.clone()), "7\n"), None);
        assert_eq!(pending(Some(n.clone()), "6"), Some(n));
        assert_eq!(pending(None, ""), None);
    }

    #[test]
    fn only_with_cachyos_s_repositories() {
        assert!(applies(
            "[options]\nArchitecture = auto\n[cachyos-v3]\nInclude = x\n[core]\n"
        ));
        assert!(!applies("[options]\n# [cachyos]\n[core]\n[extra]\n"));
    }
}
