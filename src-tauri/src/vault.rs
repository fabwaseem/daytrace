// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! The database key. It lives in Windows Credential Manager; the user can write
//! it down as a recovery key.

use zeroize::Zeroizing;

use crate::db::{KEY_LEN, Key};
use crate::error::{AppError, Result};

const SERVICE: &str = "Daytrace";

pub struct Vault {
    /// Separate data folders get separate keys.
    scope: String,
}

impl Vault {
    pub fn new(scope: &str) -> Self {
        Self {
            scope: scope.to_string(),
        }
    }

    fn entry(&self, what: &str) -> Result<keyring::Entry> {
        let user = if self.scope.is_empty() {
            what.to_string()
        } else {
            format!("{what} {}", self.scope)
        };
        keyring::Entry::new(SERVICE, &user).map_err(|e| AppError::Vault(e.to_string()))
    }

    pub fn load_key(&self) -> Result<Option<Key>> {
        match self.entry("database key")?.get_secret() {
            Ok(bytes) => {
                let bytes = Zeroizing::new(bytes);
                let key: [u8; KEY_LEN] = bytes
                    .as_slice()
                    .try_into()
                    .map_err(|_| AppError::KeyMissing)?;
                Ok(Some(Zeroizing::new(key)))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(AppError::Vault(e.to_string())),
        }
    }

    pub fn save_key(&self, key: &Key) -> Result<()> {
        self.entry("database key")?
            .set_secret(key.as_slice())
            .map_err(|e| AppError::Vault(e.to_string()))
    }
}

pub fn new_key() -> Result<Key> {
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    getrandom::fill(key.as_mut_slice())
        .map_err(|e| AppError::Internal(format!("no random numbers: {e}")))?;
    Ok(key)
}

/// 64 hexadecimal digits and four check digits, in groups of four.
pub fn to_recovery(key: &Key) -> Zeroizing<String> {
    let mut hex: String = key.iter().map(|b| format!("{b:02X}")).collect();
    hex.push_str(&format!("{:04X}", checksum(key.as_slice())));
    let groups: Vec<&str> = (0..hex.len()).step_by(4).map(|i| &hex[i..i + 4]).collect();
    Zeroizing::new(groups.join("-"))
}

pub fn from_recovery(text: &str) -> Result<Key> {
    let hex: Zeroizing<String> = Zeroizing::new(
        text.chars()
            .filter(char::is_ascii_hexdigit)
            .collect::<String>(),
    );
    if hex.len() != KEY_LEN * 2 + 4 {
        return Err(AppError::WrongKey);
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| AppError::WrongKey);
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    for i in 0..KEY_LEN {
        key[i] = byte(i * 2)?;
    }
    let check = u16::from_be_bytes([byte(KEY_LEN * 2)?, byte(KEY_LEN * 2 + 2)?]);
    if check == checksum(key.as_slice()) {
        Ok(key)
    } else {
        Err(AppError::WrongKey)
    }
}

/// CRC-16, only to catch typing mistakes.
fn checksum(data: &[u8]) -> u16 {
    data.iter().fold(0xFFFF, |mut crc, b| {
        crc ^= u16::from(*b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 == 0 {
                crc << 1
            } else {
                (crc << 1) ^ 0x1021
            };
        }
        crc
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recovery_key_round_trips_and_catches_typos() {
        let key = new_key().unwrap();
        let text = to_recovery(&key);
        assert_eq!(from_recovery(&text.to_lowercase()).unwrap(), key);
        let mut wrong: Vec<char> = text.chars().collect();
        wrong[0] = if wrong[0] == 'A' { 'B' } else { 'A' };
        let wrong: String = wrong.into_iter().collect();
        assert!(from_recovery(&wrong).is_err());
        assert!(from_recovery("").is_err());
    }
}
