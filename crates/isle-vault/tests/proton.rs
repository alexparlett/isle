//! Proton Pass against a fake `pass-cli`: signed in, locked and signed out; the lock code;
//! the list through `isle-vault-list`, whose answer holds no secret; and the vault, which
//! asks nothing of it while the login keyring is locked.

use std::{path::PathBuf, time::Instant};

use isle_fakes::{
    pass_cli::{Login, PassCli, Session, Vault as FakeVault},
    secrets::{CollectionSpec, SecretService},
};
use isle_vault::{
    EntryId, Error, Field, Source, SourceId, State, keyring::Keyring, proton::ProtonPass,
    vault::Vault,
};

const LISTER: &str = env!("CARGO_BIN_EXE_isle-vault-list");

fn proton(fake: &PassCli) -> ProtonPass {
    ProtonPass::new(Some(fake.program.clone())).with_lister(LISTER.into())
}

fn fake(name: &str, session: Session) -> PassCli {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp")
        .join(format!("vault-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let login = |id, title, user, url, password| Login {
        id,
        title,
        user,
        url,
        password,
    };
    PassCli::write(
        &dir,
        &[
            FakeVault {
                share: "s-personal",
                name: "Personal",
                items: vec![login(
                    "i-discord",
                    "Discord",
                    "alexp",
                    "discord.com",
                    "fake-proton-discord",
                )],
            },
            FakeVault {
                share: "s-work",
                name: "Work",
                items: vec![
                    login("i-aws", "AWS", "alex", "aws.amazon.com", "fake-proton-aws"),
                    login("i-mail", "Mail", "alex@studio.example", "mail.example", "fake-proton-mail"),
                ],
            },
        ],
        session,
        "1234",
    )
}

#[tokio::test]
async fn signed_in_it_lists_every_vault_without_a_secret_and_fetches_one_field() {
    let fake = fake("ready", Session::Ready);
    let proton = proton(&fake);
    assert_eq!(proton.state().await, State::Ready);
    let entries = proton.list().await.unwrap();
    let seen: Vec<(&str, &str, Option<&str>)> = entries
        .iter()
        .map(|e| (e.title.as_str(), e.vault.as_str(), e.user.as_deref()))
        .collect();
    assert_eq!(
        seen,
        [
            ("Discord", "Personal", Some("alexp")),
            ("AWS", "Work", Some("alex")),
            ("Mail", "Work", Some("alex@studio.example")),
        ]
    );
    assert_eq!(entries[0].websites, ["discord.com"]);
    assert_eq!(entries[0].id.key, "s-personal/i-discord");
    assert!(
        !fake.calls().iter().any(|c| c.starts_with("item view")),
        "listing fetches nothing"
    );
    let email = proton.fetch("s-work/i-mail", Field::User).await.unwrap();
    assert_eq!(&*email, "alex@studio.example", "an email-only login's user is its email");

    let password = proton.fetch("s-work/i-aws", Field::Password).await.unwrap();
    assert_eq!(&*password, "fake-proton-aws");
    assert_eq!(
        proton.fetch("s-work/i-gone", Field::Password).await,
        Err(Error::Missing).map(|_: ()| unreachable!())
    );
}

#[test]
fn the_listers_answer_holds_no_secret() {
    let fake = fake("lister", Session::Ready);
    let out = std::process::Command::new(LISTER).arg(&fake.program).output().unwrap();
    let out = String::from_utf8(out.stdout).unwrap();
    assert!(out.contains("discord.com") && out.contains("alexp"), "{out}");
    assert!(!out.contains("fake-proton"), "no password in its answer: {out}");
    assert!(
        fake.calls().iter().any(|c| c.contains("--show-secrets")),
        "it reads the list that has the websites"
    );
}

#[tokio::test]
async fn locked_it_takes_its_lock_code_and_signed_out_it_says_so() {
    let fake = fake("locked", Session::Locked);
    let proton = proton(&fake);
    assert_eq!(proton.state().await, State::Locked);
    assert_eq!(proton.list().await.map(drop), Err(Error::Locked));
    assert!(proton.unlock("9999").await.is_err());
    assert_eq!(proton.state().await, State::Locked);
    proton.unlock("1234").await.unwrap();
    assert_eq!(proton.state().await, State::Ready);
    proton.lock().await.unwrap();
    assert_eq!(proton.state().await, State::Locked);

    fake.set(Session::SignedOut);
    assert_eq!(proton.state().await, State::SignedOut);
    assert_eq!(proton.list().await.map(drop), Err(Error::SignedOut));
    assert_eq!(ProtonPass::new(None).state().await, State::Absent);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_vault_asks_nothing_of_proton_pass_while_the_keyring_is_locked() {
    let fake = fake("vault", Session::Ready);
    let bus = isle_fakes::Bus::start();
    let login = CollectionSpec {
        id: "login".into(),
        label: "Login".into(),
        locked: true,
        alias: Some("default".into()),
        items: Vec::new(),
    };
    let _secrets = SecretService::start(&bus.address, vec![login])
        .await
        .unwrap();
    let conn = isle_fakes::connect(&bus.address).await.unwrap();
    let keyring = Keyring::open(conn).await.unwrap();
    let mut vault = Vault::new(Some(keyring), proton(&fake));
    vault.refresh(Instant::now()).await;
    assert_eq!(vault.list.state(SourceId::ProtonPass), Some(State::Locked));
    assert!(fake.calls().is_empty(), "{:?}", fake.calls());
    let id = EntryId {
        source: SourceId::ProtonPass,
        key: "s-work/i-aws".into(),
    };
    assert_eq!(
        vault.fetch(&id, Field::Password).await.map(drop),
        Err(Error::Locked)
    );
    assert!(fake.calls().is_empty());
}
