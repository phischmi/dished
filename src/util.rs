//! Small shared helpers.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

/// Install `ring` as the process-wide rustls crypto provider (idempotent).
/// Must run before any reqwest client is built.
pub fn init_crypto() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // rustls 0.23.48 deprecates the ring provider because it lacks
        // post-quantum key exchange. We stay on ring on purpose: it is pure
        // Rust/asm and cross-compiles to musl without a C toolchain, which
        // aws-lc-rs would add to the image build.
        // Err only means another provider was installed first, which is fine.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// Cryptographically random URL-safe token with `bytes` bytes of entropy.
pub fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::fill(&mut buf[..]);
    URL_SAFE_NO_PAD.encode(buf)
}

/// Lower-case hex, two digits per byte.
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

pub fn sha256_hex(s: &str) -> String {
    hex(&Sha256::digest(s.as_bytes()))
}

/// SHA-256 as unpadded base64url (PKCE S256).
pub fn sha256_b64url(s: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(s.as_bytes()))
}

/// Constant-time string comparison.
pub fn ct_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Format a number without needless decimals: 18 → "18", 2.5 → "2.5",
/// 2.25 → "2.25".
pub fn num(v: impl std::borrow::Borrow<f64>) -> String {
    let v = *v.borrow();
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

/// Like [`num`] for optional values; empty when missing (for form fields).
pub fn opt_num(v: impl std::borrow::Borrow<Option<f64>>) -> String {
    v.borrow().map(num).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Form fields: browsers send "" for empty number inputs, and people type a
// decimal comma. These deserializers accept both.

/// Parse "18", "18.5", "18,5" or " 18 g" into a number; empty → `None`.
pub fn parse_num(s: &str) -> Option<f64> {
    let t: String = s
        .trim()
        .trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace())
        .replace(',', ".");
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn de_opt_f64<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    let s: Option<String> = serde::Deserialize::deserialize(d)?;
    Ok(s.as_deref().and_then(parse_num))
}

pub fn de_opt_i64<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    Ok(de_opt_f64(d)?.map(|v| v.round() as i64))
}

pub fn de_f64<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    de_opt_f64(d)?.ok_or_else(|| serde::de::Error::custom("number expected"))
}

pub fn de_i64<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    de_opt_i64(d)?.ok_or_else(|| serde::de::Error::custom("number expected"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_hex_is_stable() {
        assert_eq!(
            sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(hex(&[0, 15, 255]), "000fff");
    }

    #[test]
    fn numbers_without_noise() {
        assert_eq!(num(18.0), "18");
        assert_eq!(num(2.5), "2.5");
        assert_eq!(num(2.25), "2.25");
        assert_eq!(num(-0.001), "0");
        assert_eq!(opt_num(None), "");
    }

    #[test]
    fn form_numbers() {
        assert_eq!(parse_num("18,5"), Some(18.5));
        assert_eq!(parse_num(" 36 g"), Some(36.0));
        assert_eq!(parse_num(""), None);
        assert_eq!(parse_num("abc"), None);
        assert_eq!(parse_num("NaN"), None);
    }
}
