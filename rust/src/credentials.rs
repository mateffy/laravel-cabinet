//! The encrypted credentials of a connection. Both packages write the same format, so an
//! application can move between them: `cabinet1:{base64(nonce[12] || ciphertext || tag[16])}`,
//! with AES-256-GCM under a key derived from `APP_KEY` with HKDF-SHA256, salt `cabinet`, info
//! `connections`.

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{Aead, Generate, Key, KeyInit, Nonce};
use hkdf::Hkdf;
use serde_json::{Map, Value};
use sha2::Sha256;

use crate::{Error, Result};

/// What every stored value starts with.
pub(crate) const PREFIX: &str = "cabinet1:";
/// The salt of the key derivation.
const SALT: &[u8] = b"cabinet";
/// The info of the key derivation.
const INFO: &[u8] = b"connections";
/// AES-GCM uses a 12-byte nonce and a 16-byte tag.
const TAG_LENGTH: usize = 16;

/// The 32-byte key of the credentials, from `APP_KEY`.
pub(crate) fn key() -> Result<[u8; 32]> {
    let app_key = laravel::config()
        .app
        .key
        .clone()
        .ok_or_else(|| Error::Connector("APP_KEY isn't set, so cabinet can't read credentials".to_owned()))?;
    Ok(key_from(&app_key))
}

/// HKDF-SHA256 over `app_key`, base64-decoded when it starts with `base64:`.
pub(crate) fn key_from(app_key: &str) -> [u8; 32] {
    let ikm = match app_key.strip_prefix("base64:") {
        Some(encoded) => base64_decode(encoded).unwrap_or_default(),
        None => app_key.as_bytes().to_vec(),
    };
    let hkdf = Hkdf::<Sha256>::new(Some(SALT), &ikm);
    let mut key = [0u8; 32];
    hkdf.expand(INFO, &mut key).expect("32 bytes is a valid output length");
    key
}

/// Encrypts `credentials` with a fresh nonce.
pub(crate) fn encrypt(credentials: &Map<String, Value>) -> Result<String> {
    let nonce = Nonce::<Aes256Gcm>::generate();
    encrypt_with(&key()?, nonce.as_ref(), credentials)
}

/// Encrypts `credentials` with the given 12-byte `nonce`, for the conformance file.
pub(crate) fn encrypt_with(key: &[u8; 32], nonce: &[u8], credentials: &Map<String, Value>) -> Result<String> {
    let cipher = cipher(key)?;
    let nonce = nonce_of(nonce)?;
    let plaintext = serde_json::to_vec(credentials)?;
    let sealed = cipher
        .encrypt(&nonce, plaintext.as_ref())
        .map_err(|_| Error::Connector("cabinet could not encrypt the connection credentials".to_owned()))?;
    let mut stored = Vec::with_capacity(nonce.len() + sealed.len());
    stored.extend_from_slice(nonce.as_ref());
    stored.extend_from_slice(&sealed);
    Ok(format!("{PREFIX}{}", base64_encode(&stored)))
}

/// The credentials in a stored value. A value in another format, or one encrypted with another
/// key, is an error.
pub(crate) fn decrypt(stored: &str) -> Result<Map<String, Value>> {
    let encoded = stored
        .strip_prefix(PREFIX)
        .ok_or_else(|| Error::Connector("the stored credentials aren't in the cabinet format".to_owned()))?;
    let bytes = base64_decode(encoded)
        .ok_or_else(|| Error::Connector("the stored credentials aren't valid base64".to_owned()))?;
    decrypt_with(&key()?, &bytes)
}

/// Decrypts the parts of a stored value after its prefix.
pub(crate) fn decrypt_with(key: &[u8; 32], bytes: &[u8]) -> Result<Map<String, Value>> {
    if bytes.len() < 12 + TAG_LENGTH {
        return Err(Error::Connector("the stored credentials are too short".to_owned()));
    }
    let (nonce, sealed) = bytes.split_at(12);
    let cipher = cipher(key)?;
    let plaintext = cipher
        .decrypt(&nonce_of(nonce)?, sealed)
        .map_err(|_| Error::Connector("the stored credentials can't be decrypted with APP_KEY".to_owned()))?;
    let credentials: Value = serde_json::from_slice(&plaintext)?;
    match credentials {
        Value::Object(credentials) => Ok(credentials),
        _ => Err(Error::Connector(
            "the stored credentials aren't a JSON object".to_owned(),
        )),
    }
}

fn cipher(key: &[u8; 32]) -> Result<Aes256Gcm> {
    let key = Key::<Aes256Gcm>::try_from(&key[..])
        .map_err(|_| Error::Connector("the credential key isn't 32 bytes".to_owned()))?;
    Ok(Aes256Gcm::new(&key))
}

fn nonce_of(bytes: &[u8]) -> Result<Nonce<Aes256Gcm>> {
    Nonce::<Aes256Gcm>::try_from(bytes).map_err(|_| Error::Connector("the credential nonce isn't 12 bytes".to_owned()))
}

fn base64_encode(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn base64_decode(encoded: &str) -> Option<Vec<u8>> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.decode(encoded).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trips_with_a_fixed_nonce() {
        let key = key_from("base64:YmFzZTY0IGtleQ==");
        let credentials: Map<String, Value> =
            serde_json::from_value(json!({ "password": "hunter2", "key": "AKIA" })).unwrap();
        let stored = encrypt_with(&key, &[7u8; 12], &credentials).unwrap();
        assert!(stored.starts_with("cabinet1:"));
        let bytes = base64_decode(stored.strip_prefix(PREFIX).unwrap()).unwrap();
        assert_eq!(decrypt_with(&key, &bytes).unwrap(), credentials);
        assert!(decrypt_with(&key_from("other"), &bytes).is_err());
    }

    #[test]
    fn a_stored_value_must_be_in_the_format() {
        let key = key_from("base64:YmFzZTY0IGtleQ==");
        assert!(decrypt("nope").is_err());
        assert!(decrypt("cabinet1:!!!").is_err());
        assert!(decrypt_with(&key, &[0; 12]).is_err());

        let cipher = cipher(&key).unwrap();
        let nonce = nonce_of(&[7; 12]).unwrap();
        for plaintext in [&b"[]"[..], &b"not json"[..]] {
            let sealed = cipher.encrypt(&nonce, plaintext).unwrap();
            let mut bytes = vec![7; 12];
            bytes.extend_from_slice(&sealed);
            assert!(decrypt_with(&key, &bytes).is_err(), "{plaintext:?}");
        }
    }

    #[test]
    fn a_key_needs_the_app_key() {
        let app = laravel::Application::configure()
            .replace_env(laravel::config::Env::default())
            .create();
        laravel::testing::__run(app.scope(async || {
            assert!(key().is_err());
        }));
    }

    /// The conformance file of section 9.8: a fixed `APP_KEY`, a fixed nonce, a plaintext record,
    /// and the stored text. The PHP package decrypts the same file, so the shape does not change.
    #[test]
    fn writes_the_conformance_file() {
        const APP_KEY: &str = "base64:MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=";
        const NONCE: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
        let plaintext: Map<String, Value> = serde_json::from_value(json!({
            "access_token": "ya29.conformance",
            "refresh_token": "1//conformance",
            "expires_at": 1_790_000_000,
        }))
        .unwrap();
        let key = key_from(APP_KEY);
        let stored = encrypt_with(&key, &NONCE, &plaintext).unwrap();
        let bytes = base64_decode(stored.strip_prefix(PREFIX).unwrap()).unwrap();
        assert_eq!(decrypt_with(&key, &bytes).unwrap(), plaintext);

        let file = json!({
            "app_key": APP_KEY,
            "nonce": base64_encode(&NONCE),
            "plaintext": plaintext,
            "stored": stored,
        });
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/conformance/credentials.json");
        let text = serde_json::to_string_pretty(&file).unwrap() + "\n";
        if std::fs::read_to_string(path).ok().as_deref() != Some(text.as_str()) {
            std::fs::write(path, &text).unwrap();
        }
        let written: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(written["app_key"], APP_KEY);
        assert_eq!(written["plaintext"], file["plaintext"]);
        assert_eq!(written["stored"], stored);
        let stored = written["stored"].as_str().unwrap().strip_prefix(PREFIX).unwrap();
        assert_eq!(decrypt_with(&key, &base64_decode(stored).unwrap()).unwrap(), plaintext);
    }
}
