// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Locked drawers. Files use the open age format, so they can be opened with the free `age` tool too.
//!
//! Each drawer has its own key pair. The public half files new documents without a passphrase; the
//! private half is itself locked with the passphrase and stored beside the documents.
use crate::error::{AppError, Res};
use age::pq::{Identity, Recipient};
use age::secrecy::{ExposeSecret, SecretString};

pub struct NewKey {
    pub recipient: String,
    /// The private key, encrypted with the passphrase. A normal age file.
    pub locked: Vec<u8>,
    pub open: Identity,
}

fn failed(e: impl std::fmt::Display) -> AppError {
    tracing::error!(%e, "sealing");
    AppError::new("seal", "This document could not be encrypted.", "It was left where it was. Try again.")
}

pub fn check_passphrase(p: &str) -> Res<()> {
    if p.chars().count() < 10 {
        return Err(AppError::new("short", "Use at least 10 characters.", "A few unrelated words are easy to remember and hard to guess."));
    }
    Ok(())
}

pub fn lock_key(id: &Identity, passphrase: &str) -> Res<Vec<u8>> {
    let r = age::scrypt::Recipient::new(SecretString::from(passphrase.to_owned()));
    age::encrypt(&r, id.to_string().expose_secret().as_bytes()).map_err(failed)
}

pub fn create(passphrase: &str) -> Res<NewKey> {
    check_passphrase(passphrase)?;
    let open = Identity::generate();
    Ok(NewKey { recipient: open.to_public().to_string(), locked: lock_key(&open, passphrase)?, open })
}

pub fn unlock(locked: &[u8], passphrase: &str) -> Res<Identity> {
    let id = age::scrypt::Identity::new(SecretString::from(passphrase.to_owned()));
    let raw = age::decrypt(&id, locked).map_err(|e| match e {
        age::DecryptError::DecryptionFailed | age::DecryptError::NoMatchingKeys => AppError::new("passphrase", "That passphrase does not open this drawer.", "Check capital letters and try again."),
        e => {
            tracing::warn!(%e, "drawer key");
            AppError::new("key", "The key of this drawer is damaged.", "Restore the file “drawer key.age” in its folder from a backup.")
        }
    })?;
    String::from_utf8(raw).ok().and_then(|s| s.trim().parse().ok()).ok_or_else(|| AppError::new("key", "The key of this drawer is damaged.", "Restore the file “drawer key.age” in its folder from a backup."))
}

pub fn encrypt(recipient: &str, data: &[u8]) -> Res<Vec<u8>> {
    let r: Recipient = recipient.parse().map_err(failed)?;
    age::encrypt(&r, data).map_err(failed)
}

pub fn decrypt(id: &Identity, data: &[u8]) -> Res<Vec<u8>> {
    age::decrypt(id, data).map_err(|e| {
        tracing::warn!(%e, "locked document");
        AppError::new("sealed_damaged", "This locked document is damaged.", "Restore it from a backup of your archive folder.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_wrong_passphrase_and_damage() {
        let k = create("four plain wooden drawers").unwrap();
        let data = vec![7u8; 200_000];
        let c = encrypt(&k.recipient, &data).unwrap();
        assert!(c.starts_with(b"age-encryption.org/v1"));
        assert!(!c.windows(50).any(|w| w == &data[..50]));
        let id = unlock(&k.locked, "four plain wooden drawers").unwrap();
        assert_eq!(decrypt(&id, &c).unwrap(), data);
        assert_eq!(unlock(&k.locked, "Four plain wooden drawers").err().unwrap().code, "passphrase");
        let mut bad = c.clone();
        let n = bad.len() - 20;
        bad[n] ^= 1;
        assert_eq!(decrypt(&id, &bad).unwrap_err().code, "sealed_damaged");
        assert!(decrypt(&create("another drawer here").unwrap().open, &c).is_err());
        assert!(create("short").is_err());
    }
}
