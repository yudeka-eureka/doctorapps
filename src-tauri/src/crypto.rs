use std::fs;
use std::io::Write;
use std::path::Path;

use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};

const MASTER_KEY_FILENAME: &str = "master.key";
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;
const GCM_TAG_LEN: usize = 16;

/// Loads an existing 256-bit AES master key from `<app_data_dir>/master.key`, or creates
/// the directory and writes a newly generated 32-byte key secured with `0o600` Unix permissions.
pub fn load_or_create_key(app_data_dir: &Path) -> Result<[u8; 32], String> {
    fs::create_dir_all(app_data_dir).map_err(|e| {
        format!(
            "Failed to create app data directory '{}': {e}",
            app_data_dir.display()
        )
    })?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Restrict the app data directory to the owner where supported.
        let _ = fs::set_permissions(app_data_dir, fs::Permissions::from_mode(0o700));
    }

    let key_path = app_data_dir.join(MASTER_KEY_FILENAME);

    if key_path.exists() {
        #[cfg(unix)]
        enforce_owner_only_permissions(&key_path)?;

        let raw = fs::read(&key_path)
            .map_err(|e| format!("Failed to read master key '{}': {e}", key_path.display()))?;

        if raw.len() == KEY_LEN {
            let mut key = [0u8; KEY_LEN];
            key.copy_from_slice(&raw);
            return Ok(key);
        }

        // Also accept base64-encoded 32-byte keys if previously written in text form.
        if let Ok(as_str) = std::str::from_utf8(&raw) {
            let trimmed = as_str.trim();
            if let Ok(decoded) = BASE64.decode(trimmed) {
                if decoded.len() == KEY_LEN {
                    let mut key = [0u8; KEY_LEN];
                    key.copy_from_slice(&decoded);
                    return Ok(key);
                }
            }
        }

        return Err(format!(
            "Invalid master key length in '{}': expected {KEY_LEN} bytes, found {} bytes",
            key_path.display(),
            raw.len()
        ));
    }

    let mut key = [0u8; KEY_LEN];
    OsRng.fill_bytes(&mut key);

    write_key_file(&key_path, &key)?;

    Ok(key)
}

fn write_key_file(key_path: &Path, key: &[u8; KEY_LEN]) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(key_path)
            .map_err(|e| format!("Failed to create master key '{}': {e}", key_path.display()))?;

        file.write_all(key)
            .map_err(|e| format!("Failed to write master key '{}': {e}", key_path.display()))?;
        file.sync_all()
            .map_err(|e| format!("Failed to flush master key '{}': {e}", key_path.display()))?;

        fs::set_permissions(key_path, fs::Permissions::from_mode(0o600)).map_err(|e| {
            format!(
                "Failed to set 0600 permissions on '{}': {e}",
                key_path.display()
            )
        })?;
    }

    #[cfg(not(unix))]
    {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(key_path)
            .map_err(|e| format!("Failed to create master key '{}': {e}", key_path.display()))?;

        file.write_all(key)
            .map_err(|e| format!("Failed to write master key '{}': {e}", key_path.display()))?;
        file.sync_all()
            .map_err(|e| format!("Failed to flush master key '{}': {e}", key_path.display()))?;
    }

    Ok(())
}

#[cfg(unix)]
fn enforce_owner_only_permissions(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let metadata = fs::metadata(path)
        .map_err(|e| format!("Failed to inspect permissions on '{}': {e}", path.display()))?;
    if metadata.permissions().mode() & 0o777 != 0o600 {
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|e| {
            format!(
                "Failed to enforce 0600 permissions on '{}': {e}",
                path.display()
            )
        })?;
    }
    Ok(())
}

/// Derives a deterministic 256-bit key fingerprint or key from arbitrary bytes and salt via SHA-256.
pub fn derive_sha256_key(material: &[u8], context_salt: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(context_salt);
    hasher.update([0u8]);
    hasher.update(material);
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

/// Encrypts `plaintext` with AES-256-GCM using a fresh 12-byte random nonce,
/// prepends the nonce to the authenticated ciphertext, and returns standard Base64.
pub fn encrypt_str(key: &[u8; 32], plaintext: &str) -> Result<String, String> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| format!("Failed to initialize AES-256-GCM cipher: {e}"))?;

    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, plaintext.as_bytes())
        .map_err(|_| "AES-256-GCM encryption failed".to_string())?;

    let mut payload = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    payload.extend_from_slice(&nonce_bytes);
    payload.extend_from_slice(&ciphertext);

    Ok(BASE64.encode(payload))
}

/// Decodes a Base64 payload produced by [`encrypt_str`], extracts the 12-byte nonce,
/// verifies the AES-256-GCM authentication tag, and returns the UTF-8 plaintext.
pub fn decrypt_str(key: &[u8; 32], ciphertext_b64: &str) -> Result<String, String> {
    let payload = BASE64
        .decode(ciphertext_b64.trim())
        .map_err(|e| format!("Invalid base64 ciphertext: {e}"))?;

    if payload.len() < NONCE_LEN + GCM_TAG_LEN {
        return Err(format!(
            "Ciphertext payload too short: expected at least {} bytes, got {} bytes",
            NONCE_LEN + GCM_TAG_LEN,
            payload.len()
        ));
    }

    let (nonce_bytes, ciphertext) = payload.split_at(NONCE_LEN);
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| format!("Failed to initialize AES-256-GCM cipher: {e}"))?;

    let plaintext_bytes = cipher
        .decrypt(Nonce::from_slice(nonce_bytes), ciphertext)
        .map_err(|_| {
            "AES-256-GCM decryption failed: authentication tag mismatch or wrong key".to_string()
        })?;

    String::from_utf8(plaintext_bytes)
        .map_err(|e| format!("Decrypted plaintext is not valid UTF-8: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn unique_temp_dir() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("doctorapps-crypto-test-{}", Uuid::new_v4()))
    }

    #[test]
    fn roundtrip_encryption_handles_unicode_and_empty_strings() {
        let key = derive_sha256_key(b"unit-test-master-secret", b"doctorapps-v1");

        for sample in [
            "",
            "HbA1c: 7.8% (HIGH) — Hasil Laboratorium Pasien Budi Santoso",
            "Multiline\nClinical Note\twith emojis 🩺🧬 and Bahasa Indonesia",
        ] {
            let encrypted_a = encrypt_str(&key, sample).expect("encrypt a");
            let encrypted_b = encrypt_str(&key, sample).expect("encrypt b");

            // Distinct random 12-byte nonces ensure semantic security (different ciphertexts).
            assert_ne!(encrypted_a, encrypted_b);
            if !sample.is_empty() {
                assert!(!encrypted_a.contains(sample));
            }

            let decrypted_a = decrypt_str(&key, &encrypted_a).expect("decrypt a");
            let decrypted_b = decrypt_str(&key, &encrypted_b).expect("decrypt b");
            assert_eq!(decrypted_a, sample);
            assert_eq!(decrypted_b, sample);
        }
    }

    #[test]
    fn tampered_ciphertext_or_wrong_key_is_rejected() {
        let key_a = derive_sha256_key(b"key-alpha", b"salt");
        let key_b = derive_sha256_key(b"key-beta", b"salt");

        let ciphertext =
            encrypt_str(&key_a, "Confidential Lipid Panel: LDL 168 mg/dL").expect("encrypt");

        // Wrong key must fail GCM authentication.
        assert!(decrypt_str(&key_b, &ciphertext).is_err());

        // Flipping a bit in the payload must fail GCM authentication.
        let mut raw = BASE64.decode(&ciphertext).expect("decode b64");
        let last_idx = raw.len() - 1;
        raw[last_idx] ^= 0x01;
        let tampered_b64 = BASE64.encode(raw);
        assert!(decrypt_str(&key_a, &tampered_b64).is_err());

        // Truncated or invalid base64 payloads must fail cleanly.
        assert!(decrypt_str(&key_a, "dG9vc2hvcnQ=").is_err());
        assert!(decrypt_str(&key_a, "!!!not-base64!!!").is_err());
    }

    #[test]
    fn load_or_create_key_persists_and_enforces_unix_0600_permissions() {
        let dir = unique_temp_dir();
        let created_key = load_or_create_key(&dir).expect("create master key");
        assert_ne!(created_key, [0u8; 32]);

        let key_path = dir.join("master.key");
        assert!(key_path.exists());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&key_path)
                .expect("metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "master.key must have strict 0o600 permissions");
        }

        // Subsequent load must return the exact same 32-byte key.
        let loaded_key = load_or_create_key(&dir).expect("reload master key");
        assert_eq!(created_key, loaded_key);

        let _ = fs::remove_dir_all(&dir);
    }
}
