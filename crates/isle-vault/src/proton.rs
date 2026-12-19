//! The Proton Pass source: its command-line tool `pass-cli`, read as JSON. The list comes
//! through `isle-vault-list`, which alone sees `pass-cli`'s secrets (B213).

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde::{Deserialize, Deserializer, Serialize, de::Visitor};
use serde_json::Value;
use tokio::{io::AsyncWriteExt, process::Command};
use zeroize::Zeroizing;

use crate::{Entry, EntryId, EntryKind, Error, Field, Source, SourceId, State};

const PROGRAM: &str = "pass-cli";
const LISTER: &str = "isle-vault-list";
/// Where the package installs the lister.
const LISTER_INSTALLED: &str = "/usr/lib/isle/isle-vault-list";
/// A list of many vaults reaches Proton's servers; a fill or copy waits on less.
const TIMEOUT: Duration = Duration::from_secs(60);

pub struct ProtonPass {
    program: Option<PathBuf>,
    lister: PathBuf,
}

/// `ISLE_VAULT_LIST` when set, else beside this program, else where the package puts it.
pub fn find_lister() -> PathBuf {
    std::env::var_os("ISLE_VAULT_LIST")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .map(|e| e.with_file_name(LISTER))
                .filter(|p| is_program(p))
        })
        .unwrap_or_else(|| PathBuf::from(LISTER_INSTALLED))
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
        Self {
            program,
            lister: find_lister(),
        }
    }

    /// Lists through `lister` in place of the one found.
    pub fn with_lister(mut self, lister: PathBuf) -> Self {
        self.lister = lister;
        self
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

    /// Every login, read with `--show-secrets` for their websites and user names; only
    /// `isle-vault-list` calls it, so the secrets stay in that process.
    pub async fn list_with_secrets(&self) -> Result<Vec<Entry>, Error> {
        let vaults = parse_vaults(&self.run(&["vault", "list", "--output", "json"], None).await?)?;
        let mut out = Vec::new();
        for (share, name) in vaults {
            let json = self
                .run(
                    &[
                        "item", "list", "--share-id", &share, "--filter-type", "login",
                        "--filter-state", "active", "--show-secrets", "--output", "json",
                    ],
                    None,
                )
                .await?;
            out.extend(parse_items(&json, &share, &name)?);
        }
        Ok(out)
    }

    async fn view(&self, share: &str, item: &str, field: &str) -> Result<Zeroizing<String>, Error> {
        self.run(&["item", "view", "--share-id", share, "--item-id", item, "--field", field], None)
            .await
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

/// One login as `item list --show-secrets` gives it, read for these fields alone: the
/// password, notes and passkeys are skipped unread, and the TOTP seed is read as whether
/// there is one.
#[derive(Deserialize)]
struct Listed {
    #[serde(alias = "item_id")]
    id: String,
    share_id: Option<String>,
    content: Option<ListedContent>,
}

#[derive(Deserialize)]
struct ListedContent {
    #[serde(default)]
    title: String,
    content: Option<ListedKind>,
}

#[derive(Deserialize)]
struct ListedKind {
    #[serde(rename = "Login")]
    login: Option<ListedLogin>,
}

#[derive(Deserialize)]
struct ListedLogin {
    #[serde(default)]
    username: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default, deserialize_with = "non_empty")]
    totp_uri: bool,
}

#[derive(Deserialize)]
struct ListedItems {
    #[serde(default)]
    items: Vec<Listed>,
}

/// Whether a string is there and not empty, without keeping it.
fn non_empty<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    struct NonEmpty;
    impl Visitor<'_> for NonEmpty {
        type Value = bool;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a string or null")
        }
        fn visit_str<E>(self, v: &str) -> Result<bool, E> {
            Ok(!v.is_empty())
        }
        fn visit_unit<E>(self) -> Result<bool, E> {
            Ok(false)
        }
        fn visit_none<E>(self) -> Result<bool, E> {
            Ok(false)
        }
    }
    d.deserialize_any(NonEmpty)
}

/// The logins in `item list --show-secrets`'s JSON for the vault `share` named `vault`.
pub fn parse_items(json: &str, share: &str, vault: &str) -> Result<Vec<Entry>, Error> {
    let listed: ListedItems = serde_json::from_str(json).map_err(|e| Error::Failed(e.to_string()))?;
    Ok(listed
        .items
        .into_iter()
        .filter_map(|item| {
            let content = item.content?;
            let login = content.content?.login?;
            let share = item.share_id.unwrap_or_else(|| share.to_owned());
            let user = [login.username, login.email].into_iter().find(|u| !u.is_empty());
            Some(Entry {
                id: EntryId {
                    source: SourceId::ProtonPass,
                    key: format!("{share}/{}", item.id),
                },
                kind: EntryKind::Login,
                title: content.title,
                user,
                websites: login.urls,
                vault: vault.to_owned(),
                totp: login.totp_uri,
            })
        })
        .collect())
}

/// What `isle-vault-list` answers on its stdout.
#[derive(Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "kebab-case")]
enum Answer {
    Entries { entries: Vec<Listing> },
    Locked,
    SignedOut,
    Absent,
    Missing,
    Failed { message: String },
}

#[derive(Serialize, Deserialize)]
struct Listing {
    key: String,
    title: String,
    user: Option<String>,
    websites: Vec<String>,
    vault: String,
    totp: bool,
}

/// `isle-vault-list`'s answer for the `pass-cli` at `program`.
pub async fn lister_answer(program: Option<PathBuf>) -> String {
    let answer = match ProtonPass::new(program).list_with_secrets().await {
        Ok(entries) => Answer::Entries {
            entries: entries
                .into_iter()
                .map(|e| Listing {
                    key: e.id.key,
                    title: e.title,
                    user: e.user,
                    websites: e.websites,
                    vault: e.vault,
                    totp: e.totp,
                })
                .collect(),
        },
        Err(Error::Locked) => Answer::Locked,
        Err(Error::SignedOut) => Answer::SignedOut,
        Err(Error::Absent) => Answer::Absent,
        Err(Error::Missing) => Answer::Missing,
        Err(Error::Failed(message)) => Answer::Failed { message },
    };
    serde_json::to_string(&answer).unwrap_or_default()
}

fn from_answer(json: &str) -> Result<Vec<Entry>, Error> {
    match serde_json::from_str(json).map_err(|e| Error::Failed(format!("the lister: {e}")))? {
        Answer::Entries { entries } => Ok(entries
            .into_iter()
            .map(|l| Entry {
                id: EntryId {
                    source: SourceId::ProtonPass,
                    key: l.key,
                },
                kind: EntryKind::Login,
                title: l.title,
                user: l.user,
                websites: l.websites,
                vault: l.vault,
                totp: l.totp,
            })
            .collect()),
        Answer::Locked => Err(Error::Locked),
        Answer::SignedOut => Err(Error::SignedOut),
        Answer::Absent => Err(Error::Absent),
        Answer::Missing => Err(Error::Missing),
        Answer::Failed { message } => Err(Error::Failed(message)),
    }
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

    /// Every login through `isle-vault-list`, which drops their secrets before Isle sees them.
    async fn list(&self) -> Result<Vec<Entry>, Error> {
        let program = self.program.as_ref().ok_or(Error::Absent)?;
        let child = Command::new(&self.lister)
            .arg(program)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| Error::Failed(format!("{}: {e}", self.lister.display())))?;
        let out = tokio::time::timeout(TIMEOUT, child.wait_with_output())
            .await
            .map_err(|_| Error::Failed("Proton Pass did not answer in time".into()))?
            .map_err(|e| Error::Failed(e.to_string()))?;
        from_answer(&String::from_utf8_lossy(&out.stdout))
    }
    async fn fetch(&self, key: &str, field: Field) -> Result<Zeroizing<String>, Error> {
        let (share, item) = key.split_once('/').ok_or(Error::Missing)?;
        let out = match field {
            Field::Password => self.view(share, item, "password").await?,
            // A login with only an email has no user name to view (Finding 24).
            Field::User => match self.view(share, item, "username").await {
                Ok(out) if !out.trim().is_empty() => out,
                Err(e @ (Error::Locked | Error::SignedOut | Error::Absent)) => return Err(e),
                _ => self.view(share, item, "email").await?,
            },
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
    fn a_listed_login_keeps_its_websites_and_user_and_drops_its_secrets() {
        let json = r#"{"items":[{"id":"i1","share_id":"s1","pinned":false,"content":{"title":"Site",
            "note":"n","extra_fields":[{"name":"pin","content":{"Hidden":"1234"}}],
            "content":{"Login":{"email":"a@b.example","username":"","password":"pw","urls":["https://b.example"],
            "totp_uri":"otpauth://totp/x","passkeys":[{"content":[1,2]}],"autofill_urls":[]}}}},
            {"id":"i2","content":{"title":"Bare","content":{"Login":{"username":"u","password":"pw2","totp_uri":null}}}}],
            "folders":[]}"#;
        let entries = parse_items(json, "s0", "Personal").unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id.key, "s1/i1");
        assert_eq!(entries[0].user.as_deref(), Some("a@b.example"));
        assert_eq!(entries[0].websites, ["https://b.example"]);
        assert!(entries[0].totp);
        assert_eq!((entries[1].id.key.as_str(), entries[1].user.as_deref()), ("s0/i2", Some("u")));
        assert!(!entries[1].totp && entries[1].websites.is_empty());
    }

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
