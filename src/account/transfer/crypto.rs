//! Password-based authenticated encryption for exported account bundles.
//!
//! Uses Argon2id (v0x13) for key derivation and ChaCha20-Poly1305 for AEAD encryption.
//! The full outer header is authenticated as associated data (AAD) so tampering with
//! format metadata, KDF parameters, salt, or nonce fails decryption.

use anyhow::{anyhow, bail, Context, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use inquire::{Password, PasswordDisplayMode};
use serde::{Deserialize, Serialize};
use std::io::{self, IsTerminal, Read};
use zeroize::Zeroizing;

/// Identifier written to the outer envelope `format` field.
pub const ENCRYPTED_FORMAT: &str = "agym-encrypted-accounts";
/// Current encrypted envelope schema version.
pub const ENCRYPTED_VERSION: u32 = 1;
/// KDF algorithm label stored in the envelope.
pub const KDF_ALGORITHM: &str = "argon2id";
/// AEAD cipher algorithm label stored in the envelope.
pub const CIPHER_ALGORITHM: &str = "chacha20poly1305";
/// Default environment variable checked when no explicit password flag is provided.
pub const DEFAULT_PASSWORD_ENV: &str = "AGYM_PASSWORD";

/// Default Argon2id memory cost in KiB (64 MiB).
pub const DEFAULT_M_COST_KIB: u32 = 65_536;
/// Default Argon2id iteration count.
pub const DEFAULT_T_COST: u32 = 3;
/// Default Argon2id parallelism factor.
pub const DEFAULT_P_COST: u32 = 1;

const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;

const MIN_M_COST_KIB: u32 = 8;
const MAX_M_COST_KIB: u32 = 262_144;
const MIN_T_COST: u32 = 1;
const MAX_T_COST: u32 = 10;
const MIN_P_COST: u32 = 1;
const MAX_P_COST: u32 = 16;
const MIN_SALT_LEN: usize = 16;
const MAX_SALT_LEN: usize = 64;

/// Argon2id parameters used when encrypting a bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfConfig {
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for KdfConfig {
    fn default() -> Self {
        Self {
            m_cost_kib: DEFAULT_M_COST_KIB,
            t_cost: DEFAULT_T_COST,
            p_cost: DEFAULT_P_COST,
        }
    }
}

/// Authenticated outer header serialized deterministically as AEAD associated data.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct EnvelopeHeader {
    format: String,
    version: u32,
    kdf: KdfHeader,
    cipher: CipherHeader,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct KdfHeader {
    algorithm: String,
    m_cost_kib: u32,
    t_cost: u32,
    p_cost: u32,
    salt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CipherHeader {
    algorithm: String,
    nonce: String,
}

/// On-disk JSON representation of an encrypted `agym` account bundle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedEnvelope {
    pub format: String,
    pub version: u32,
    kdf: KdfHeader,
    cipher: CipherHeader,
    ciphertext: String,
}

impl EncryptedEnvelope {
    fn header(&self) -> EnvelopeHeader {
        EnvelopeHeader {
            format: self.format.clone(),
            version: self.version,
            kdf: self.kdf.clone(),
            cipher: self.cipher.clone(),
        }
    }
}

/// Generates `len` cryptographically secure random bytes.
pub(crate) fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let mut buf = [0u8; N];
    getrandom::getrandom(&mut buf).map_err(|e| anyhow!("OS random generation failed: {e}"))?;
    Ok(buf)
}

fn derive_key(password: &str, salt: &[u8], cfg: KdfConfig) -> Result<Zeroizing<[u8; KEY_LEN]>> {
    validate_kdf_params(cfg, salt.len())?;
    let params = Params::new(cfg.m_cost_kib, cfg.t_cost, cfg.p_cost, Some(KEY_LEN))
        .map_err(|e| anyhow!("Invalid Argon2id parameters: {e}"))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    argon2
        .hash_password_into(password.as_bytes(), salt, key.as_mut())
        .map_err(|e| anyhow!("Key derivation failed: {e}"))?;
    Ok(key)
}

fn validate_kdf_params(cfg: KdfConfig, salt_len: usize) -> Result<()> {
    if !(MIN_M_COST_KIB..=MAX_M_COST_KIB).contains(&cfg.m_cost_kib) {
        bail!(
            "Unsupported KDF memory cost {} KiB (allowed: {MIN_M_COST_KIB}..={MAX_M_COST_KIB})",
            cfg.m_cost_kib
        );
    }
    if !(MIN_T_COST..=MAX_T_COST).contains(&cfg.t_cost) {
        bail!(
            "Unsupported KDF time cost {} (allowed: {MIN_T_COST}..={MAX_T_COST})",
            cfg.t_cost
        );
    }
    if !(MIN_P_COST..=MAX_P_COST).contains(&cfg.p_cost) {
        bail!(
            "Unsupported KDF parallelism {} (allowed: {MIN_P_COST}..={MAX_P_COST})",
            cfg.p_cost
        );
    }
    if !(MIN_SALT_LEN..=MAX_SALT_LEN).contains(&salt_len) {
        bail!(
            "Invalid KDF salt length {} bytes (expected {MIN_SALT_LEN}..={MAX_SALT_LEN})",
            salt_len
        );
    }
    Ok(())
}

fn validate_envelope_algorithms(env: &EncryptedEnvelope) -> Result<()> {
    if env.format != ENCRYPTED_FORMAT {
        bail!(
            "Unsupported bundle format '{}' (expected '{ENCRYPTED_FORMAT}')",
            env.format
        );
    }
    if env.version != ENCRYPTED_VERSION {
        bail!(
            "Unsupported encrypted bundle version {} (expected {ENCRYPTED_VERSION})",
            env.version
        );
    }
    if env.kdf.algorithm != KDF_ALGORITHM {
        bail!("Unsupported KDF algorithm '{}'", env.kdf.algorithm);
    }
    if env.cipher.algorithm != CIPHER_ALGORITHM {
        bail!("Unsupported cipher algorithm '{}'", env.cipher.algorithm);
    }
    Ok(())
}

/// Encrypts `plaintext` with `password` using default Argon2id + ChaCha20-Poly1305 parameters.
pub fn encrypt_payload(plaintext: &[u8], password: &str) -> Result<String> {
    encrypt_payload_with_config(plaintext, password, KdfConfig::default())
}

/// Encrypts `plaintext` with `password` and explicit Argon2id parameters.
pub fn encrypt_payload_with_config(
    plaintext: &[u8],
    password: &str,
    cfg: KdfConfig,
) -> Result<String> {
    if password.is_empty() {
        bail!("Encryption password must not be empty");
    }
    let salt = random_bytes::<SALT_LEN>()?;
    let nonce_bytes = random_bytes::<NONCE_LEN>()?;
    let key = derive_key(password, &salt, cfg)?;

    let header = EnvelopeHeader {
        format: ENCRYPTED_FORMAT.to_string(),
        version: ENCRYPTED_VERSION,
        kdf: KdfHeader {
            algorithm: KDF_ALGORITHM.to_string(),
            m_cost_kib: cfg.m_cost_kib,
            t_cost: cfg.t_cost,
            p_cost: cfg.p_cost,
            salt: STANDARD.encode(salt),
        },
        cipher: CipherHeader {
            algorithm: CIPHER_ALGORITHM.to_string(),
            nonce: STANDARD.encode(nonce_bytes),
        },
    };
    let aad = serde_json::to_vec(&header).context("Failed to serialize envelope header")?;

    let cipher = ChaCha20Poly1305::new(key.as_slice().into());
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(
            nonce,
            Payload {
                msg: plaintext,
                aad: &aad,
            },
        )
        .map_err(|_| anyhow!("Failed to encrypt account bundle"))?;

    let envelope = EncryptedEnvelope {
        format: header.format,
        version: header.version,
        kdf: header.kdf,
        cipher: header.cipher,
        ciphertext: STANDARD.encode(ciphertext),
    };
    serde_json::to_string_pretty(&envelope).context("Failed to encode encrypted envelope")
}

/// Parses, validates, and decrypts an encrypted `agym` account bundle.
pub fn decrypt_payload(envelope_json: &str, password: &str) -> Result<Zeroizing<Vec<u8>>> {
    if password.is_empty() {
        bail!("Decryption password must not be empty");
    }
    let envelope: EncryptedEnvelope = serde_json::from_str(envelope_json).map_err(|_| {
        anyhow!("Input is not an encrypted agym account bundle (expected encrypted JSON envelope)")
    })?;
    validate_envelope_algorithms(&envelope)?;

    let salt = STANDARD
        .decode(&envelope.kdf.salt)
        .context("Invalid base64 salt in encrypted bundle")?;
    let nonce_bytes = STANDARD
        .decode(&envelope.cipher.nonce)
        .context("Invalid base64 nonce in encrypted bundle")?;
    if nonce_bytes.len() != NONCE_LEN {
        bail!(
            "Invalid nonce length {} bytes (expected {NONCE_LEN})",
            nonce_bytes.len()
        );
    }
    let ciphertext = STANDARD
        .decode(&envelope.ciphertext)
        .context("Invalid base64 ciphertext in encrypted bundle")?;

    let cfg = KdfConfig {
        m_cost_kib: envelope.kdf.m_cost_kib,
        t_cost: envelope.kdf.t_cost,
        p_cost: envelope.kdf.p_cost,
    };
    let key = derive_key(password, &salt, cfg)?;
    let aad =
        serde_json::to_vec(&envelope.header()).context("Failed to serialize envelope header")?;

    let cipher = ChaCha20Poly1305::new(key.as_slice().into());
    let nonce = Nonce::from_slice(&nonce_bytes);
    let plaintext = cipher
        .decrypt(
            nonce,
            Payload {
                msg: &ciphertext,
                aad: &aad,
            },
        )
        .map_err(|_| anyhow!("Decryption failed: wrong password or tampered bundle"))?;

    Ok(Zeroizing::new(plaintext))
}

fn read_password_from_env(var_name: &str) -> Result<Zeroizing<String>> {
    let val = std::env::var(var_name)
        .map_err(|_| anyhow!("Environment variable '{var_name}' is not set"))?;
    let trimmed = Zeroizing::new(val);
    if trimmed.is_empty() {
        bail!("Password in environment variable '{var_name}' must not be empty");
    }
    Ok(trimmed)
}

fn read_password_from_stdin() -> Result<Zeroizing<String>> {
    let mut buf = Zeroizing::new(String::new());
    io::stdin()
        .read_to_string(&mut buf)
        .context("Failed to read password from stdin")?;
    while buf.ends_with(['\n', '\r']) {
        buf.pop();
    }
    if buf.is_empty() {
        bail!("Password read from stdin must not be empty");
    }
    Ok(buf)
}

fn prompt_password(confirm: bool) -> Result<Zeroizing<String>> {
    let prompt_text = if confirm {
        "Export encryption password:"
    } else {
        "Import decryption password:"
    };
    let mut prompt = Password::new(prompt_text).with_display_mode(PasswordDisplayMode::Masked);
    if confirm {
        prompt = prompt
            .with_custom_confirmation_message("Confirm password:")
            .with_custom_confirmation_error_message("Passwords do not match.");
    } else {
        prompt = prompt.without_confirmation();
    }
    let pw = Zeroizing::new(
        prompt
            .prompt()
            .map_err(|e| anyhow!("Password prompt cancelled or failed: {e}"))?,
    );
    if pw.is_empty() {
        bail!("Password must not be empty");
    }
    Ok(pw)
}

/// Resolves the password for export or import without accepting secrets on CLI arguments.
pub fn resolve_password(
    password_env: Option<&str>,
    password_stdin: bool,
    confirm: bool,
) -> Result<Zeroizing<String>> {
    if password_stdin {
        return read_password_from_stdin();
    }
    if let Some(var_name) = password_env {
        return read_password_from_env(var_name);
    }
    if std::env::var_os(DEFAULT_PASSWORD_ENV).is_some() {
        return read_password_from_env(DEFAULT_PASSWORD_ENV);
    }
    if io::stdin().is_terminal() {
        return prompt_password(confirm);
    }
    bail!(
        "No password source available in non-interactive mode. Set {DEFAULT_PASSWORD_ENV}, \
         pass --password-env <VAR>, or pass --password-stdin."
    )
}
