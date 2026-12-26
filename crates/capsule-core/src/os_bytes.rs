//! Lossless JSON representation for Unix `OsStr` / raw byte values.
//!
//! Unix executable names, arguments, paths, and environment entries are not
//! required to be valid UTF-8. Serializing them through [`EncodedOsBytes`]
//! preserves exact bytes instead of rejecting or silently corrupting them.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

/// Tagged encoding for an arbitrary OS string / raw byte sequence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "encoding", content = "value", rename_all = "snake_case")]
pub enum EncodedOsBytes {
    Utf8(String),
    BytesBase64(String),
}

impl EncodedOsBytes {
    /// Encodes raw bytes losslessly: valid UTF-8 stays readable, everything
    /// else is base64-encoded.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        match std::str::from_utf8(bytes) {
            Ok(s) => Self::Utf8(s.to_owned()),
            Err(_) => Self::BytesBase64(STANDARD.encode(bytes)),
        }
    }

    /// Encodes an [`OsStr`] losslessly on Unix.
    pub fn from_os_str(value: &OsStr) -> Self {
        Self::from_bytes(value.as_bytes())
    }

    /// Decodes back into raw bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>, base64::DecodeError> {
        match self {
            Self::Utf8(s) => Ok(s.as_bytes().to_vec()),
            Self::BytesBase64(b64) => STANDARD.decode(b64),
        }
    }

    /// Decodes back into an [`OsString`].
    pub fn to_os_string(&self) -> Result<OsString, base64::DecodeError> {
        Ok(OsString::from_vec(self.to_bytes()?))
    }

    /// Returns a human-safe display string (invalid UTF-8 replaced with U+FFFD).
    pub fn display_lossy(&self) -> String {
        match self {
            Self::Utf8(s) => s.clone(),
            Self::BytesBase64(b64) => match STANDARD.decode(b64) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(_) => format!("<invalid-base64:{b64}>"),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_utf8_and_non_utf8() {
        let utf8 = EncodedOsBytes::from_bytes(b"hello world");
        assert!(matches!(utf8, EncodedOsBytes::Utf8(_)));
        assert_eq!(utf8.to_bytes().unwrap(), b"hello world");

        let raw = b"bad-\xff-\xfe-bytes";
        let non_utf8 = EncodedOsBytes::from_bytes(raw);
        assert!(matches!(non_utf8, EncodedOsBytes::BytesBase64(_)));
        assert_eq!(non_utf8.to_bytes().unwrap(), raw);
        assert!(non_utf8.display_lossy().contains('\u{FFFD}'));
    }
}
