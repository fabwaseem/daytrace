// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use serde::{Serialize, Serializer, ser::SerializeStruct};

/// Every variant reads as a plain sentence with a next step, because it is shown
/// to the user as it is.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("The database could not be read or written. Restart Daytrace, and check that the disk is not full. ({0})")]
    Db(#[from] rusqlite::Error),
    #[error("{0}")]
    Invalid(String),
    #[error("That item no longer exists. Refresh and try again.")]
    NotFound,
    #[error("The file could not be saved. It may be open in another program, or the folder may be read-only. ({0})")]
    Io(#[from] std::io::Error),
    #[error("Your key could not be read from Windows Credential Manager. Sign out of Windows and back in, or open the data with your recovery key.")]
    KeyMissing,
    #[error("This recovery key does not open the database. Check it for typing mistakes.")]
    WrongKey,
    #[error("Windows Credential Manager refused the request. ({0})")]
    Vault(String),
    #[error("Your data is still locked. Enter your recovery key first.")]
    Locked,
    #[error("The file could not be created. ({0})")]
    Export(String),
    #[error("Something went wrong inside Daytrace. Restart it and try again. ({0})")]
    Internal(String),
}

impl AppError {
    pub fn invalid(msg: impl Into<String>) -> Self {
        Self::Invalid(msg.into())
    }

    fn code(&self) -> &'static str {
        match self {
            Self::Db(_) => "db",
            Self::Invalid(_) => "invalid",
            Self::NotFound => "not_found",
            Self::Io(_) => "io",
            Self::KeyMissing => "key_missing",
            Self::WrongKey => "wrong_key",
            Self::Vault(_) => "vault",
            Self::Locked => "locked",
            Self::Export(_) => "export",
            Self::Internal(_) => "internal",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut st = s.serialize_struct("AppError", 2)?;
        st.serialize_field("code", self.code())?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}

impl From<tauri::Error> for AppError {
    fn from(e: tauri::Error) -> Self {
        Self::Internal(e.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        Self::Internal(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, AppError>;
