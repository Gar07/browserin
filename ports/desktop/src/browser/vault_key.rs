use roletab_core::passwords::VaultKeyStore;
use zeroize::Zeroizing;

pub(super) const ACCOUNT: &str = "vault-master-key";

pub(super) struct OsKeyStore(pub(super) String);

#[cfg(target_os = "macos")]
impl VaultKeyStore for OsKeyStore {
    fn load(&self) -> Result<Option<Zeroizing<[u8; 32]>>, String> {
        const ITEM_NOT_FOUND: i32 = -25300;
        use security_framework::passwords::get_generic_password;

        match get_generic_password(&self.0, ACCOUNT) {
            Ok(bytes) => {
                let bytes = Zeroizing::new(bytes);
                let mut key = Zeroizing::new([0; 32]);
                if bytes.len() != key.len() {
                    return Err("Keychain sent an invalid vault key.".into());
                }
                key.copy_from_slice(&bytes);
                Ok(Some(key))
            }
            Err(error) if error.code() == ITEM_NOT_FOUND => Ok(None),
            Err(_) => Err("Keychain is unavailable.".into()),
        }
    }

    fn store(&self, key: &[u8; 32]) -> Result<(), String> {
        security_framework::passwords::set_generic_password(&self.0, ACCOUNT, key)
            .map_err(|_| "Keychain could not store the vault key.".into())
    }
}

#[cfg(target_os = "linux")]
impl VaultKeyStore for OsKeyStore {
    fn load(&self) -> Result<Option<Zeroizing<[u8; 32]>>, String> {
        use std::process::{Command, Stdio};

        let result = Command::new("/usr/bin/secret-tool")
            .args(["lookup", "application", &self.0, "account", ACCOUNT])
            .stdin(Stdio::null())
            .output()
            .map_err(|_| "Secret Service tooling is unavailable.")?;
        let bytes = Zeroizing::new(result.stdout);
        if result.status.success() {
            let mut key = Zeroizing::new([0; 32]);
            let encoded = bytes.strip_suffix(b"\n").unwrap_or(&bytes);
            hex::decode_to_slice(encoded, &mut key[..])
                .map_err(|_| "Secret Service sent an invalid vault key.")?;
            return Ok(Some(key));
        }
        // secret-tool reports an absent item as exit 1 with no output.
        if result.status.code() == Some(1) && bytes.is_empty() && result.stderr.is_empty() {
            return Ok(None);
        }
        Err("Secret Service is unavailable.".into())
    }

    fn store(&self, key: &[u8; 32]) -> Result<(), String> {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let mut store = Command::new("/usr/bin/secret-tool")
            .args([
                "store",
                "--label=Browserin vault key",
                "application",
                &self.0,
                "account",
                ACCOUNT,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Secret Service tooling is unavailable.")?;
        let encoded = Zeroizing::new(hex::encode(key));
        // The key goes over stdin so command-line inspection cannot see it.
        let written = store
            .stdin
            .take()
            .expect("piped stdin")
            .write_all(encoded.as_bytes());
        let status = store
            .wait()
            .map_err(|_| "Secret Service did not respond.")?;
        if written.is_err() || !status.success() {
            return Err("Secret Service could not store the vault key.".into());
        }
        Ok(())
    }
}
