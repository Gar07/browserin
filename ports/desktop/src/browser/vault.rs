use roletab_core::passwords::{
    normalize_manual_password_origin, normalize_password_origin, PasswordVaultManager,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use url::{Host, Url};
use zeroize::{Zeroize, Zeroizing};

use super::vault_key::OsKeyStore;

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub(super) enum Request {
    List,
    Save {
        site: String,
        username: String,
        password: String,
    },
    Delete {
        id: String,
    },
    Fill {
        id: String,
    },
}

#[derive(Serialize)]
pub(super) struct Entry {
    pub(super) id: String,
    pub(super) origin: String,
    pub(super) username: String,
}

pub(super) struct Fill {
    pub(super) url: String,
    pub(super) generation: u64,
    pub(super) origin: String,
    pub(super) username: String,
    pub(super) password: Zeroizing<String>,
}

pub(super) enum Outcome {
    Entries(Vec<Entry>),
    Fill(Fill),
    Unavailable,
    Failed,
}

pub(super) struct Panel {
    pub(super) tab: u64,
    pub(super) state: &'static str,
    pub(super) entries: Vec<Entry>,
}

pub(super) fn manager(data: PathBuf, app_id: &str) -> PasswordVaultManager {
    PasswordVaultManager::with_key_store(data, OsKeyStore(app_id.to_owned()))
}

pub(super) fn autofill_origin(url: &Url) -> Option<String> {
    let loopback = match url.host() {
        Some(Host::Domain(host)) => host == "localhost",
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    };
    if url.scheme() == "https" || (url.scheme() == "http" && loopback) {
        return normalize_password_origin(url.as_str());
    }
    None
}

fn list(manager: &PasswordVaultManager, profile: &str) -> Outcome {
    let Ok((entries, _)) = manager.inspect_profile(profile, None) else {
        return Outcome::Unavailable;
    };
    let entries = entries.into_iter().map(|mut entry| {
        entry.password.zeroize();
        Entry {
            id: entry.id,
            origin: entry.origin,
            username: entry.username,
        }
    });
    Outcome::Entries(entries.collect())
}

pub(super) fn execute(
    manager: &PasswordVaultManager,
    profile: &str,
    request: Request,
    document: Option<(Url, u64)>,
    now_seconds: u64,
) -> Outcome {
    let changed = match request {
        Request::List => return list(manager, profile),
        Request::Save {
            site,
            username,
            password,
        } => {
            let password = Zeroizing::new(password);
            let Some(origin) = normalize_manual_password_origin(&site)
                .ok()
                .and_then(|origin| Url::parse(&origin).ok())
                .and_then(|url| autofill_origin(&url))
            else {
                return Outcome::Failed;
            };
            manager
                .upsert_credential(profile, &origin, &username, &password, now_seconds)
                .map(|mut entry| entry.password.zeroize())
        }
        Request::Delete { id } => manager.delete_entry(profile, &id),
        Request::Fill { id } => {
            let fill = (|| {
                let (url, generation) = document?;
                let origin = autofill_origin(&url)?;
                let (entries, _) = manager.inspect_profile(profile, Some(&origin)).ok()?;
                let mut selected = None;
                for mut entry in entries {
                    if entry.id == id {
                        selected = Some(Fill {
                            url: url.to_string(),
                            generation,
                            origin: origin.clone(),
                            username: entry.username,
                            password: Zeroizing::new(entry.password),
                        });
                    } else {
                        entry.password.zeroize();
                    }
                }
                selected
            })();
            return fill.map_or(Outcome::Failed, Outcome::Fill);
        }
    };
    if changed.is_err() {
        return Outcome::Failed;
    }
    list(manager, profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_secure_storage_is_reported_without_writing() {
        struct Unavailable;
        impl roletab_core::passwords::VaultKeyStore for Unavailable {
            fn load(&self) -> Result<Option<Zeroizing<[u8; 32]>>, String> {
                Err("No secure store".into())
            }

            fn store(&self, _: &[u8; 32]) -> Result<(), String> {
                panic!("A failed lookup must not be treated as a missing key");
            }
        }
        let dir = std::env::temp_dir().join(format!("browserin-vault-{}", uuid::Uuid::new_v4()));
        let app = PasswordVaultManager::with_key_store(dir.clone(), Unavailable);
        assert!(matches!(
            execute(&app, "profile-a", Request::List, None, 0),
            Outcome::Unavailable
        ));
        assert!(!dir.exists());
    }

    #[test]
    fn credentials_only_fill_https_and_http_loopback() {
        for input in [
            "https://site.test/login",
            "http://localhost:3333",
            "http://127.0.0.1",
            "http://[::1]",
        ] {
            assert!(
                autofill_origin(&Url::parse(input).unwrap()).is_some(),
                "{input}"
            );
        }
        for input in [
            "http://site.test/login",
            "http://localhost.site.test",
            "file:///tmp/login",
        ] {
            assert!(
                autofill_origin(&Url::parse(input).unwrap()).is_none(),
                "{input}"
            );
        }
    }

    #[test]
    #[ignore = "requires a disposable OS credential store"]
    fn persists_credentials_for_one_profile_in_the_os_vault() {
        let fixture = format!("com.browserin.vault-test.{}", uuid::Uuid::new_v4());
        let path = std::env::temp_dir().join(&fixture);
        let app = manager(path.clone(), &fixture);
        let saved = execute(
            &app,
            "profile-a",
            Request::Save {
                site: "https://site.test/login".into(),
                username: "fixture-account".into(),
                password: "fixture-password".into(),
            },
            None,
            1,
        );
        let Outcome::Entries(entries) = saved else {
            panic!("Could not use the OS vault")
        };
        assert_eq!(entries.len(), 1);
        let id = &entries[0].id;
        assert!(!serde_json::to_string(&entries)
            .unwrap()
            .contains("fixture-password"));
        let cipher = std::fs::read(path.join("profile-a.vault")).unwrap();
        assert!(cipher.starts_with(b"BRV2"));
        assert!(!cipher
            .windows(b"fixture-password".len())
            .any(|part| part == b"fixture-password"));
        assert!(!path.join("vault.key").exists());
        drop(app);

        let reopened = manager(path.clone(), &fixture);
        let fill = |profile, url| {
            execute(
                &reopened,
                profile,
                Request::Fill { id: id.clone() },
                Some((Url::parse(url).unwrap(), 7)),
                2,
            )
        };
        assert!(matches!(
            fill("profile-b", "https://site.test/login"),
            Outcome::Failed
        ));
        assert!(matches!(
            fill("profile-a", "https://other.test/login"),
            Outcome::Failed
        ));
        let Outcome::Fill(found) = fill("profile-a", "https://site.test/login") else {
            panic!("Could not read the credential back from the OS vault");
        };
        assert_eq!(found.password.as_str(), "fixture-password");
        let deleted = execute(
            &reopened,
            "profile-a",
            Request::Delete { id: id.clone() },
            None,
            3,
        );
        assert!(matches!(deleted, Outcome::Entries(entries) if entries.is_empty()));

        #[cfg(target_os = "macos")]
        security_framework::passwords::delete_generic_password(
            &fixture,
            super::super::vault_key::ACCOUNT,
        )
        .unwrap();
        #[cfg(target_os = "linux")]
        assert!(std::process::Command::new("/usr/bin/secret-tool")
            .args([
                "clear",
                "application",
                &fixture,
                "account",
                super::super::vault_key::ACCOUNT
            ])
            .status()
            .unwrap()
            .success());
        std::fs::remove_dir_all(path).unwrap();
    }
}
