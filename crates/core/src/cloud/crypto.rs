use super::Connection;
use crate::{profile::Profile, storage::*};
use anyhow::{anyhow, ensure, Context, Result};
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use chacha20poly1305::{
    aead::{Aead, Payload},
    KeyInit, XChaCha20Poly1305, XNonce,
};
use rand::{rngs::OsRng, TryRngCore};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

const PREFIX: &str = "SOPS1-";
const INVALID: &str = "Choose a valid SOPs invitation or paste the entire code.";
const AUTHENTICATION: &str = "This data did not pass verification. No files have changed.";
const VAULT: &str = "Unlock this computer’s credential store to use private sync.";

pub(super) fn random<const SIZE: usize>() -> Result<[u8; SIZE]> {
    let mut bytes = [0; SIZE];
    OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| anyhow!("Secure randomness is unavailable."))?;
    Ok(bytes)
}

pub(super) fn validate_origin(profile: &Profile, origin: &str) -> Result<()> {
    let url = Url::parse(origin).map_err(|_| anyhow!(INVALID))?;
    let local = cfg!(feature = "disposable-test")
        && profile.disposable
        && url.scheme() == "http"
        && url.host_str() == Some("127.0.0.1");
    let public = url.scheme() == "https" && url.domain().is_some_and(|name| name.contains('.'));
    ensure!(
        (local || public) && origin.len() <= 256 && url.origin().ascii_serialization() == origin,
        "Use an invitation with a secure HTTPS server address."
    );
    Ok(())
}

pub(super) fn valid_id(id: &str) -> bool {
    Uuid::parse_str(id).is_ok_and(|value| !value.is_nil() && value.to_string() == id)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Invitation {
    pub origin: String,
    pub workspace: String,
    pub code: String,
    pub key: Option<String>,
}

impl Invitation {
    pub fn parse(profile: &Profile, text: &str) -> Result<Self> {
        ensure!(text.len() <= 2048, "{INVALID}");
        let raw = URL_SAFE_NO_PAD
            .decode(text.trim().strip_prefix(PREFIX).context(INVALID)?)
            .map(Zeroizing::new)
            .map_err(|_| anyhow!(INVALID))?;
        let value: Self = serde_json::from_slice(&raw).map_err(|_| anyhow!(INVALID))?;
        ensure!(
            valid_id(&value.workspace)
                && std::iter::once(&value.code)
                    .chain(value.key.iter())
                    .all(|part| part.len() == 64
                        && part
                            .bytes()
                            .all(|v| v.is_ascii_hexdigit() && !v.is_ascii_uppercase()))
                && value.key.as_ref() != Some(&value.code),
            "{INVALID}"
        );
        validate_origin(profile, &value.origin)?;
        Ok(value)
    }

    fn context(&self) -> String {
        format!(
            "sops:v1:invite:{}:{}:{}",
            self.origin,
            self.workspace,
            hash(self.code.as_bytes())
        )
    }

    pub fn encode(&self) -> Result<String> {
        let bytes = Zeroizing::new(serde_json::to_vec(self)?);
        Ok(format!(
            "{PREFIX}{}",
            URL_SAFE_NO_PAD.encode(bytes.as_slice())
        ))
    }
}

impl Drop for Invitation {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.key.zeroize();
        self.code.zeroize();
    }
}

pub(super) struct Credentials(Zeroizing<Vec<u8>>);

impl Credentials {
    pub fn create(invite: &Invitation, wrapped: Option<&str>) -> Result<Self> {
        let mut value = Zeroizing::new(random::<64>()?.to_vec());
        if let Some(key) = invite.key.as_deref() {
            let wrapping = Zeroizing::new(hex::decode(key).context(INVALID)?);
            let workspace_key = decrypt(&wrapping, &invite.context(), wrapped.context(INVALID)?)?;
            ensure!(workspace_key.len() == 32, "{INVALID}");
            value[..32].copy_from_slice(&workspace_key);
        } else {
            ensure!(wrapped.is_none(), "{INVALID}");
        }
        Ok(Self(value))
    }

    pub fn token(&self) -> Zeroizing<String> {
        Zeroizing::new(hex::encode(&self.0[32..]))
    }

    pub fn invitation(&self, conn: &Connection) -> Result<(Invitation, String)> {
        let wrapping = Zeroizing::new(random::<32>()?);
        let invitation = Invitation {
            origin: conn.origin.clone(),
            workspace: conn.workspace.clone(),
            code: hex::encode(random::<32>()?),
            key: Some(hex::encode(*wrapping)),
        };
        let wrapped = encrypt(&wrapping[..], &invitation.context(), &self.0[..32])?;
        Ok((invitation, wrapped))
    }

    pub fn seal(&self, aad: &str, clear: &[u8]) -> Result<String> {
        encrypt(&self.0[..32], aad, clear)
    }

    pub fn open(&self, aad: &str, encoded: &str) -> Result<Zeroizing<Vec<u8>>> {
        decrypt(&self.0[..32], aad, encoded)
    }
}

fn encrypt(key: &[u8], aad: &str, clear: &[u8]) -> Result<String> {
    let nonce = XNonce::from(random::<24>()?);
    let ciphertext = XChaCha20Poly1305::new_from_slice(key)
        .map_err(|_| anyhow!(INVALID))?
        .encrypt(
            &nonce,
            Payload {
                msg: clear,
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| anyhow!("Could not encrypt this version."))?;
    Ok(STANDARD.encode([nonce.as_slice(), &ciphertext].concat()))
}

fn decrypt(key: &[u8], aad: &str, encoded: &str) -> Result<Zeroizing<Vec<u8>>> {
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| anyhow!(AUTHENTICATION))?;
    ensure!(bytes.len() >= 40, "{AUTHENTICATION}");
    let (nonce, body) = bytes.split_at(24);
    XChaCha20Poly1305::new_from_slice(key)
        .map_err(|_| anyhow!(INVALID))?
        .decrypt(
            nonce.try_into().context(AUTHENTICATION)?,
            Payload {
                msg: body,
                aad: aad.as_bytes(),
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| anyhow!(AUTHENTICATION))
}

pub(super) struct Vault {
    #[cfg(feature = "disposable-test")]
    file: Option<std::path::PathBuf>,
    entry: Option<keyring::Entry>,
}

impl Vault {
    pub fn for_device(profile: &Profile, conn: &Connection) -> Result<Self> {
        #[cfg(target_os = "macos")]
        use keyring::macos::MacCredential as NativeCredential;
        #[cfg(target_os = "linux")]
        use keyring::secret_service::SsCredential as NativeCredential;
        #[cfg(target_os = "windows")]
        use keyring::windows::WinCredential as NativeCredential;
        let account = fingerprint(&(
            profile.data.canonicalize()?,
            &conn.origin,
            &conn.workspace,
            &conn.device,
        ))?;
        #[cfg(feature = "disposable-test")]
        if profile.disposable {
            return Ok(Self {
                file: Some(
                    profile
                        .data
                        .join("cloud")
                        .join(format!("test-{account}.json")),
                ),
                entry: None,
            });
        }
        ensure!(
            !profile.disposable,
            "Private sync is disabled for this isolated profile."
        );
        let native = NativeCredential::new_with_target(None, "ai.overseed.sops.sync.v1", &account)
            .map_err(|_| anyhow!(VAULT))?;
        Ok(Self {
            #[cfg(feature = "disposable-test")]
            file: None,
            entry: Some(keyring::Entry::new_with_credential(Box::new(native))),
        })
    }

    pub fn store(&self, credentials: &Credentials) -> Result<()> {
        #[cfg(feature = "disposable-test")]
        if let Some(path) = &self.file {
            return atomic(path, &serde_json::to_vec(&*credentials.0)?, true);
        }
        self.entry
            .as_ref()
            .context(VAULT)?
            .set_secret(&credentials.0)
            .map_err(|_| anyhow!(VAULT))
    }

    pub fn read(&self) -> Result<Credentials> {
        let bytes = Zeroizing::new(self.load()?);
        ensure!(bytes.len() == 64, "{VAULT}");
        Ok(Credentials(bytes))
    }

    fn load(&self) -> Result<Vec<u8>> {
        #[cfg(feature = "disposable-test")]
        if let Some(path) = &self.file {
            return json(path)?.context(VAULT);
        }
        self.entry
            .as_ref()
            .context(VAULT)?
            .get_secret()
            .map_err(|_| anyhow!(VAULT))
    }

    pub fn remove(&self) -> Result<()> {
        #[cfg(feature = "disposable-test")]
        if let Some(path) = &self.file {
            check_path(path)?;
            if path.exists() {
                std::fs::remove_file(path)?;
            }
            return Ok(());
        }
        match self.entry.as_ref().context(VAULT)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            _ => Err(anyhow!(VAULT)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::documents::likely_sensitive;

    #[test]
    fn an_invitation_needs_the_matching_envelope_and_versions_authenticate_their_context(
    ) -> Result<()> {
        let entry = Connection {
            origin: "https://sync.example.test".into(),
            workspace: "4129f12f-1f54-47cd-b000-8ce891889879".into(),
            device: "d48acb55-e976-4612-990a-8e8baaf89692".into(),
            pending: false,
            applied: None,
            skill_reporting: false,
            withdrawing_skill_report: false,
        };
        let original = Credentials(Zeroizing::new(vec![7; 64]));
        let (invitation, wrapped) = original.invitation(&entry)?;
        let other = original.invitation(&entry)?.0;
        assert!(likely_sensitive(&invitation.encode()?));
        assert!(Credentials::create(&invitation, None).is_err());
        assert!(Credentials::create(&other, Some(&wrapped)).is_err());
        let joined = Credentials::create(&invitation, Some(&wrapped))?;
        assert!(original.token() != joined.token());
        let ciphertext = original.seal("version-5", b"Fictional note")?;
        assert_eq!(
            joined.open("version-5", &ciphertext)?.as_slice(),
            b"Fictional note"
        );
        assert!(joined.open("version-6", &ciphertext).is_err());
        let mut bytes = STANDARD.decode(ciphertext)?;
        bytes[26] ^= 1;
        assert!(joined.open("version-5", &STANDARD.encode(bytes)).is_err());
        Ok(())
    }

    #[test]
    fn only_a_bare_https_origin_is_accepted_for_real_profiles() -> Result<()> {
        let root = tempfile::tempdir()?;
        let mut profile = Profile::isolated(root.path().canonicalize()?)?;
        profile.disposable = false;
        for origin in [
            "http://example.org",
            "https://example.org/path",
            "https://someone@example.org",
            "https://example.org?key=1",
            "http://127.0.0.1:17682",
            "https://example.org#fragment",
        ] {
            assert!(validate_origin(&profile, origin).is_err());
        }
        validate_origin(&profile, "https://sync.example.org")
    }
}
