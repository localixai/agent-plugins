//! JavaScript's built-in objects that a function of the npm package takes or returns and JSON has
//! no value for: a `Set`, a `Map`, a `RegExp` and a `Uint8Array`, each in the order it holds.
//! Their serde spelling is the recorded vectors' (`scripts/rust/recorder/encode.ts`):
//! `{"$set": [...]}`, `{"$map": [[key, value]…]}`, `{"$regexp": source, "flags": flags}` and
//! `{"$bytes": base64}`.

use serde::{Deserialize, Serialize};

/// A JavaScript `Set`, its members in insertion order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Set<T> {
    /// The members.
    #[serde(rename = "$set")]
    pub members: Vec<T>,
}

/// A JavaScript `Map`, its entries in insertion order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Map<K, V> {
    /// The entries.
    #[serde(rename = "$map")]
    pub entries: Vec<(K, V)>,
}

/// A JavaScript `RegExp`: its pattern's source and its flags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegExp {
    /// The pattern's source.
    #[serde(rename = "$regexp")]
    pub source: String,
    /// Its flags.
    pub flags: String,
}

/// A JavaScript `Uint8Array`: its bytes, spelt `{"$bytes": base64}` (RFC 4648, padded).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "BytesText", into = "BytesText")]
pub struct Bytes(pub Vec<u8>);

/// The spelling of [`Bytes`].
#[derive(Serialize, Deserialize)]
struct BytesText {
    #[serde(rename = "$bytes")]
    base64: String,
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

impl From<Bytes> for BytesText {
    fn from(bytes: Bytes) -> Self {
        let mut base64 = String::new();
        for chunk in bytes.0.chunks(3) {
            let word = chunk.iter().enumerate().fold(0u32, |word, (at, byte)| {
                word | u32::from(*byte) << (16 - 8 * at)
            });
            for at in 0..4 {
                let sextet = (word >> (18 - 6 * at)) & 63;
                let letter = ALPHABET.get(sextet as usize).copied().unwrap_or(b'=');
                base64.push(if at <= chunk.len() {
                    char::from(letter)
                } else {
                    '='
                });
            }
        }
        Self { base64 }
    }
}

impl TryFrom<BytesText> for Bytes {
    type Error = String;

    fn try_from(text: BytesText) -> Result<Self, String> {
        let digits = text.base64.trim_end_matches('=');
        let mut bytes = Vec::with_capacity(digits.len() * 3 / 4);
        let (mut word, mut bits) = (0u32, 0u32);
        for letter in digits.bytes() {
            let Some(sextet) = ALPHABET.iter().position(|&known| known == letter) else {
                return Err(format!("`{}` is not base64", text.base64));
            };
            #[expect(clippy::cast_possible_truncation, reason = "a position in 64 letters")]
            let sextet = sextet as u32;
            word = (word << 6) | sextet;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                #[expect(clippy::cast_possible_truncation, reason = "the byte above `bits`")]
                bytes.push((word >> bits) as u8);
                word &= (1 << bits) - 1;
            }
        }
        Ok(Self(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::{Bytes, BytesText};

    #[test]
    fn bytes_read_and_write_padded_base64() {
        for (bytes, text) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"\xef\xbb\xbf{", "77u/ew=="),
        ] {
            assert_eq!(BytesText::from(Bytes(bytes.to_vec())).base64, text);
            let read = Bytes::try_from(BytesText {
                base64: text.to_owned(),
            });
            assert_eq!(read, Ok(Bytes(bytes.to_vec())));
        }
        assert!(
            Bytes::try_from(BytesText {
                base64: "*".to_owned()
            })
            .is_err()
        );
    }
}
