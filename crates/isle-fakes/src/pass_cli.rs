//! A fake `pass-cli`: a script answering the calls `isle_vault::proton` makes from a state
//! file the test changes, and logging each call's arguments. As 2.3.3 does, its `item list`
//! gives no login content without `--show-secrets`, and a user that is an email is the
//! login's `email`, with no `username` to view.

use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

/// Where the fake's session stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Ready,
    Locked,
    SignedOut,
}

/// One login in a vault.
pub struct Login {
    pub id: &'static str,
    pub title: &'static str,
    pub user: &'static str,
    pub url: &'static str,
    pub password: &'static str,
}

pub struct Vault {
    pub share: &'static str,
    pub name: &'static str,
    pub items: Vec<Login>,
}

pub struct PassCli {
    pub program: PathBuf,
    dir: PathBuf,
}

const SCRIPT: &str = r#"#!/bin/sh
dir="$(dirname "$0")"
echo "$*" >> "$dir/calls"
state="$(cat "$dir/state")"
case "$1 $2" in
  "session unlock")
    read -r code
    if [ "$code" = "$(cat "$dir/code")" ]; then echo ready > "$dir/state"; exit 0; fi
    echo "Error: wrong lock code" >&2; exit 1 ;;
  "session lock") echo locked > "$dir/state"; exit 0 ;;
  "logout ") echo signed-out > "$dir/state"; exit 0 ;;
esac
case "$state" in
  locked) echo "Error: Session is locked" >&2; exit 1 ;;
  signed-out) echo "Error: This operation requires an authenticated client" >&2; exit 1 ;;
esac
case "$1 $2" in
  "info --output") echo '{"user":"fake"}' ;;
  "vault list") cat "$dir/vaults.json" ;;
  "item list")
    case "$*" in
      *--show-secrets*) cat "$dir/secrets-$4.json" ;;
      *) cat "$dir/items-$4.json" ;;
    esac ;;
  "item view")
    f="$dir/secret-$4-$6-$8"
    if [ -f "$f" ]; then cat "$f"; else echo "Error: Item not found" >&2; exit 1; fi ;;
  *) echo "Error: unknown call" >&2; exit 1 ;;
esac
"#;

impl PassCli {
    /// Writes the fake into `dir` with `vaults`, in `session`, unlocked by `code`.
    pub fn write(dir: &Path, vaults: &[Vault], session: Session, code: &str) -> Self {
        std::fs::create_dir_all(dir).unwrap();
        let program = dir.join("pass-cli");
        std::fs::write(&program, SCRIPT).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("code"), code).unwrap();
        let list: Vec<serde_json::Value> = vaults
            .iter()
            .map(|v| serde_json::json!({ "share_id": v.share, "name": v.name }))
            .collect();
        std::fs::write(
            dir.join("vaults.json"),
            serde_json::json!({ "vaults": list }).to_string(),
        )
        .unwrap();
        for v in vaults {
            let plain: Vec<serde_json::Value> = v
                .items
                .iter()
                .map(|i| {
                    serde_json::json!({
                        "id": i.id, "share_id": v.share, "title": i.title, "item_type": "login",
                        "state": "active", "flags": [],
                    })
                })
                .collect();
            let full: Vec<serde_json::Value> = v
                .items
                .iter()
                .map(|i| {
                    let (username, email) = if i.user.contains('@') { ("", i.user) } else { (i.user, "") };
                    serde_json::json!({
                        "id": i.id,
                        "share_id": v.share,
                        "content": {
                            "title": i.title,
                            "note": "",
                            "content": { "Login": {
                                "username": username, "email": email, "urls": [i.url],
                                "password": i.password, "totp_uri": "", "passkeys": [],
                            } }
                        }
                    })
                })
                .collect();
            let write = |name: String, items: Vec<serde_json::Value>| {
                std::fs::write(dir.join(name), serde_json::json!({ "items": items, "folders": [] }).to_string())
                    .unwrap()
            };
            write(format!("items-{}.json", v.share), plain);
            write(format!("secrets-{}.json", v.share), full);
            for i in &v.items {
                let at = |field: &str| dir.join(format!("secret-{}-{}-{field}", v.share, i.id));
                std::fs::write(at("password"), i.password).unwrap();
                let field = if i.user.contains('@') { "email" } else { "username" };
                std::fs::write(at(field), i.user).unwrap();
            }
        }
        let fake = PassCli {
            program,
            dir: dir.to_owned(),
        };
        fake.set(session);
        fake
    }

    pub fn set(&self, session: Session) {
        let word = match session {
            Session::Ready => "ready",
            Session::Locked => "locked",
            Session::SignedOut => "signed-out",
        };
        std::fs::write(self.dir.join("state"), word).unwrap();
    }

    /// Each call's arguments, in order.
    pub fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}
