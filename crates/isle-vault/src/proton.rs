//! The Proton Pass source: its command-line tool `pass-cli`, read as JSON.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde_json::Value;
use tokio::{io::AsyncWriteExt, process::Command};
use zeroize::Zeroizing;

use crate::{Entry, EntryId, EntryKind, Error, Field, Source, SourceId, State};

const PROGRAM: &str = "pass-cli";
/// A list of many vaults reaches Proton's servers; a fill or copy waits on less.
const TIMEOUT: Duration = Duration::from_secs(60);

pub struct ProtonPass {
    program: Option<PathBuf>,
}

/// `ISLE_PASS_CLI` when set (empty for none), else `pass-cli` on `PATH`, else in
/// `~/.local/bin`, where its installer puts it.
pub fn find() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ISLE_PASS_CLI") {
        return (!p.is_empty()).then(|| p.into());
    }
    let on_path = std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|d| d.join(PROGRAM))
            .find(|p| is_program(p))
    });
    on_path.or_else(|| {
        let p = Path::new(&std::env::var_os("HOME")?).join(".local/bin").join(PROGRAM);
        is_program(&p).then_some(p)
    })
}

fn is_program(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// What `pass-cli`'s words on stderr mean.
fn error_of(stderr: &str) -> Error {
    let text = stderr.to_lowercase();
    if text.contains("session is locked") || text.contains("secret service is unavailable or locked")
    {
        return Error::Locked;
    }
    if text.contains("requires an authenticated client")
        || text.contains("there is no session")
        || text.contains("not an active session")
        || text.contains("pass-cli login")
    {
        return Error::SignedOut;
    }
    if text.contains("item not found") {
        return Error::Missing;
    }
    let last = stderr
        .lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("Error:"))
        .map(str::trim)
        .unwrap_or("Proton Pass did not answer");
    Error::Failed(last.to_owned())
}

impl ProtonPass {
    pub fn new(program: Option<PathBuf>) -> Self {
        Self { program }
    }

    /// The host's `pass-cli`, wherever it is.
    pub fn installed() -> Self {
        Self::new(find())
    }

    pub fn present(&self) -> bool {
        self.program.is_some()
    }

    /// Runs `pass-cli` with `args`, writing `input` to its stdin; its stdout.
    async fn run(&self, args: &[&str], input: Option<&str>) -> Result<Zeroizing<String>, Error> {
        let program = self.program.as_ref().ok_or(Error::Absent)?;
        let mut child = Command::new(program)
            .args(args)
            // The session key in the Secret Service, as the session sets it (Session start 6).
            .env("PROTON_PASS_LINUX_KEYRING", "dbus")
            .env("PROTON_PASS_NO_UPDATE_CHECK", "1")
            .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Error::Absent,
                _ => Error::Failed(e.to_string()),
            })?;
        if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
            let _ = stdin.write_all(input.as_bytes()).await;
            let _ = stdin.write_all(b"\n").await;
        }
        let out = tokio::time::timeout(TIMEOUT, child.wait_with_output())
            .await
            .map_err(|_| Error::Failed("Proton Pass did not answer in time".into()))?
            .map_err(|e| Error::Failed(e.to_string()))?;
        let stdout = Zeroizing::new(String::from_utf8_lossy(&out.stdout).into_owned());
        let stderr = String::from_utf8_lossy(&out.stderr);
        if out.status.success() && !stderr.lines().any(|l| l.trim_start().starts_with("Error:")) {
            Ok(stdout)
        } else {
            Err(error_of(&stderr))
        }
    }

    /// Unlocks a session locked with a lock code.
    pub async fn unlock(&self, code: &str) -> Result<(), Error> {
        self.run(&["session", "unlock"], Some(code)).await.map(drop)
    }

    pub async fn lock(&self) -> Result<(), Error> {
        self.run(&["session", "lock"], None).await.map(drop)
    }

    pub async fn sign_out(&self) -> Result<(), Error> {
        self.run(&["logout"], None).await.map(drop)
    }

    /// The command a terminal runs to sign in.
    pub fn sign_in_command(&self) -> Option<Vec<String>> {
        let program = self.program.as_ref()?;
        Some(vec![
            "env".into(),
            "PROTON_PASS_LINUX_KEYRING=dbus".into(),
            program.display().to_string(),
            "login".into(),
        ])
    }
}

/// The vaults in `vault list`'s JSON: share id and name.
pub fn parse_vaults(json: &str) -> Result<Vec<(String, String)>, Error> {
    let v: Value = serde_json::from_str(json).map_err(|e| Error::Failed(e.to_string()))?;
    let list = array_in(&v, &["vaults", "items", "data"]);
    Ok(list
        .iter()
        .filter_map(|vault| {
            let share = str_of(vault, &["share_id", "shareId", "id"])?;
            let name = str_of(vault, &["name", "title"]).unwrap_or_default();
            Some((share, name))
        })
        .collect())
}

/// The logins in `item list`'s JSON for the vault `share` named `vault`.
pub fn parse_items(json: &str, share: &str, vault: &str) -> Result<Vec<Entry>, Error> {
    let v: Value = serde_json::from_str(json).map_err(|e| Error::Failed(e.to_string()))?;
    let list = array_in(&v, &["items", "data"]);
    Ok(list
        .iter()
        .filter_map(|item| {
            let id = str_of(item, &["item_id", "itemId", "id"])?;
            let share = str_of(item, &["share_id", "shareId"]).unwrap_or_else(|| share.to_owned());
            let login = find_key(item, "Login").or_else(|| find_key(item, "login"));
            let kind_says_login = str_of(item, &["item_type", "type"])
                .is_none_or(|t| t.eq_ignore_ascii_case("login"));
            if login.is_none() && !kind_says_login {
                return None;
            }
            let content = login.unwrap_or(item);
            let user = ["username", "email", "itemUsername", "itemEmail"]
                .iter()
                .find_map(|k| find_str(content, k).filter(|s| !s.is_empty()));
            let websites = ["urls", "websites"]
                .iter()
                .find_map(|k| find_key(content, k))
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|u| u.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            let totp = ["totp_uri", "totpUri", "totp"]
                .iter()
                .any(|k| find_str(content, k).is_some_and(|s| !s.is_empty()))
                || find_key(content, "has_totp").and_then(Value::as_bool) == Some(true);
            Some(Entry {
                id: EntryId {
                    source: SourceId::ProtonPass,
                    key: format!("{share}/{id}"),
                },
                kind: EntryKind::Login,
                title: find_str(item, "title").unwrap_or_default(),
                user,
                websites,
                vault: vault.to_owned(),
                totp,
            })
        })
        .collect())
}

fn array_in<'a>(v: &'a Value, keys: &[&str]) -> Vec<&'a Value> {
    if let Some(a) = v.as_array() {
        return a.iter().collect();
    }
    keys.iter()
        .find_map(|k| v.get(k).and_then(Value::as_array))
        .map(|a| a.iter().collect())
        .unwrap_or_default()
}

fn str_of(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| v.get(k).and_then(Value::as_str).map(str::to_owned))
}

/// The first value under `key` anywhere in `v`, depth first.
fn find_key<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(map) => map
            .get(key)
            .or_else(|| map.values().find_map(|c| find_key(c, key))),
        Value::Array(a) => a.iter().find_map(|c| find_key(c, key)),
        _ => None,
    }
}

fn find_str(v: &Value, key: &str) -> Option<String> {
    find_key(v, key).and_then(Value::as_str).map(str::to_owned)
}

impl Source for ProtonPass {
    fn id(&self) -> SourceId {
        SourceId::ProtonPass
    }

    async fn state(&self) -> State {
        match self.run(&["info", "--output", "json"], None).await {
            Ok(_) => State::Ready,
            Err(Error::Absent) => State::Absent,
            Err(Error::Locked) => State::Locked,
            Err(_) => State::SignedOut,
        }
    }

    async fn list(&self) -> Result<Vec<Entry>, Error> {
        let vaults = parse_vaults(&self.run(&["vault", "list", "--output", "json"], None).await?)?;
        let mut out = Vec::new();
        for (share, name) in vaults {
            let json = self
                .run(
                    &[
                        "item", "list", "--share-id", &share, "--filter-type", "login",
                        "--filter-state", "active", "--output", "json",
                    ],
                    None,
                )
                .await?;
            out.extend(parse_items(&json, &share, &name)?);
        }
        Ok(out)
    }

    async fn fetch(&self, key: &str, field: Field) -> Result<Zeroizing<String>, Error> {
        let (share, item) = key.split_once('/').ok_or(Error::Missing)?;
        let out = match field {
            Field::Password | Field::User => {
                let name = if field == Field::Password { "password" } else { "username" };
                self.run(
                    &["item", "view", "--share-id", share, "--item-id", item, "--field", name],
                    None,
                )
                .await?
            }
            Field::Totp => {
                self.run(&["item", "totp", "--share-id", share, "--item-id", item], None)
                    .await?
            }
        };
        let value = Zeroizing::new(out.trim_end_matches(['\n', '\r']).to_owned());
        if value.is_empty() {
            return Err(Error::Missing);
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_errors_are_read_from_its_words() {
        assert_eq!(
            error_of("ERROR main.rs:332: Command is not logout there is no session\nError: This operation requires an authenticated client\n"),
            Error::SignedOut
        );
        assert_eq!(
            error_of("Error: Session is locked. Please unlock your session and try again.\n"),
            Error::Locked
        );
        assert_eq!(error_of("Error: Item not found\n"), Error::Missing);
        assert_eq!(
            error_of("noise\nError: Error listing vaults\n"),
            Error::Failed("Error listing vaults".into())
        );
    }
}
