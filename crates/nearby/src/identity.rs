use std::path::Path;
use std::sync::{Arc, Mutex};

#[cfg(target_os = "macos")]
use keyring::macos::MacCredential as NativeCredential;
#[cfg(target_os = "linux")]
use keyring::secret_service::SsCredential as NativeCredential;
#[cfg(target_os = "windows")]
use keyring::windows::WinCredential as NativeCredential;
use sha2::{Digest, Sha256};
use snow::Builder;
use x25519_dalek::{x25519, X25519_BASEPOINT_BYTES};
use zeroize::Zeroizing;

const STORE_FAILED: &str = "Could not open the secure device identity.";
pub(crate) const NOISE_XX: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
const SERVICE: &str = "ai.overseed.sops.nearby.v1";
static OPEN_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone)]
pub struct Identity {
    pub(crate) private: Arc<Zeroizing<Vec<u8>>>,
    pub(crate) public: [u8; 32],
}

impl Identity {
    pub fn open(profile: &Path) -> Result<Self, String> {
        if !profile.is_absolute() {
            return Err(STORE_FAILED.to_owned());
        }
        let profile = profile
            .canonicalize()
            .map_err(|_| STORE_FAILED.to_owned())?;
        let account = hex::encode(Sha256::digest(profile.as_os_str().as_encoded_bytes()));
        let _guard = OPEN_LOCK.lock().map_err(|_| STORE_FAILED.to_owned())?;
        let credential = NativeCredential::new_with_target(None, SERVICE, &account)
            .map_err(|_| STORE_FAILED.to_owned())?;
        let entry = keyring::Entry::new_with_credential(Box::new(credential));
        match entry.get_secret() {
            Ok(secret) => Self::from_secret(Zeroizing::new(secret)),
            Err(keyring::Error::NoEntry) => {
                let identity = Self::generate()?;
                entry
                    .set_secret(&identity.private)
                    .map_err(|_| STORE_FAILED.to_owned())?;
                Ok(identity)
            }
            Err(_) => Err(STORE_FAILED.to_owned()),
        }
    }

    pub fn public_id(&self) -> String {
        hex::encode(self.public)
    }

    #[cfg(feature = "disposable-test")]
    pub fn ephemeral() -> Result<Self, String> {
        Self::generate()
    }

    fn generate() -> Result<Self, String> {
        let params = NOISE_XX.parse().map_err(|_| STORE_FAILED.to_owned())?;
        let pair = Builder::new(params)
            .generate_keypair()
            .map_err(|_| STORE_FAILED.to_owned())?;
        Self::from_secret(Zeroizing::new(pair.private))
    }

    pub(crate) fn from_secret(secret: Zeroizing<Vec<u8>>) -> Result<Self, String> {
        let bytes = secret
            .as_slice()
            .try_into()
            .map_err(|_| STORE_FAILED.to_owned())?;
        let public = x25519(bytes, X25519_BASEPOINT_BYTES);
        Ok(Self {
            private: Arc::new(secret),
            public,
        })
    }
}

pub(crate) fn parse_id(id: &str) -> Option<[u8; 32]> {
    let mut bytes = [0; 32];
    hex::decode_to_slice(id, &mut bytes).ok()?;
    valid_public_key(&bytes).then_some(bytes)
}

pub(crate) fn valid_public_key(bytes: &[u8; 32]) -> bool {
    x25519([1; 32], *bytes) != [0; 32]
}
