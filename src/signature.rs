//! Request and webhook signatures.
//!
//! Every Gateway API request and every webhook carries four headers:
//!
//! ```text
//! X-JD-Key:       <API key>
//! X-JD-Timestamp: <Unix seconds>
//! X-JD-Nonce:     <16-64 of A-Z a-z 0-9 _ -, new for every request>
//! X-JD-Signature: hex(HMAC-SHA256(API secret, "<timestamp>.<nonce>." + raw body))
//! ```
//!
//! The server accepts a timestamp within [MAX_SKEW_SECONDS] of its clock
//! and each nonce once, so a captured request cannot be sent again.
//! [Client](crate::Client) signs for you; this module is for code that
//! sends requests some other way, and for [webhook](crate::webhook)
//! verification.

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

/// `X-JD-Key` (HTTP header names are case-insensitive).
pub const HEADER_KEY: &str = "x-jd-key";
/// `X-JD-Timestamp`.
pub const HEADER_TIMESTAMP: &str = "x-jd-timestamp";
/// `X-JD-Nonce`.
pub const HEADER_NONCE: &str = "x-jd-nonce";
/// `X-JD-Signature`.
pub const HEADER_SIGNATURE: &str = "x-jd-signature";

/// Largest difference, in seconds, between a signed timestamp and the
/// receiver's clock.
pub const MAX_SKEW_SECONDS: i64 = 300;

/// Shortest nonce, in characters.
pub const NONCE_MIN_LEN: usize = 16;
/// Longest nonce, in characters.
pub const NONCE_MAX_LEN: usize = 64;

type HmacSha256 = Hmac<Sha256>;

fn mac(secret: &str, timestamp: i64, nonce: &str, body: &[u8]) -> HmacSha256 {
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC takes a key of any length");
    mac.update(timestamp.to_string().as_bytes());
    mac.update(b".");
    mac.update(nonce.as_bytes());
    mac.update(b".");
    mac.update(body);
    mac
}

/// The lowercase hex signature of `body` sent at `timestamp` (Unix
/// seconds) with `nonce`.
///
/// ```
/// let sig = jdtopup::signature::sign("jds_secret", 1700000000, "0123456789abcdef", b"{}");
/// assert_eq!(sig.len(), 64);
/// ```
pub fn sign(secret: &str, timestamp: i64, nonce: &str, body: &[u8]) -> String {
    to_hex(&mac(secret, timestamp, nonce, body).finalize().into_bytes())
}

/// A new random nonce: 32 lowercase hex characters.
pub fn new_nonce() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("the system random source works");
    to_hex(&bytes)
}

/// Whether `nonce` has the shape the server accepts: 16-64 characters of
/// `A-Z a-z 0-9 _ -`.
pub fn is_valid_nonce(nonce: &str) -> bool {
    (NONCE_MIN_LEN..=NONCE_MAX_LEN).contains(&nonce.len())
        && nonce
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Why a signature was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureError {
    /// The timestamp is not a whole number of seconds.
    BadTimestamp,
    /// The timestamp is more than [MAX_SKEW_SECONDS] from now.
    Expired,
    /// The nonce is not 16-64 characters of `A-Z a-z 0-9 _ -`.
    BadNonce,
    /// The signature is not hex or does not match.
    Mismatch,
}

impl std::fmt::Display for SignatureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            SignatureError::BadTimestamp => "X-JD-Timestamp is not Unix seconds",
            SignatureError::Expired => "X-JD-Timestamp is more than 5 minutes from now",
            SignatureError::BadNonce => "X-JD-Nonce is not valid",
            SignatureError::Mismatch => "X-JD-Signature does not match",
        })
    }
}

impl std::error::Error for SignatureError {}

/// Checks `signature` over `body`, sent at `timestamp` with `nonce`, against
/// the clock `now` (Unix seconds), comparing in constant time.
///
/// Whether the nonce was seen before is the caller's check: it needs
/// storage.
pub fn verify(
    secret: &str,
    timestamp: &str,
    nonce: &str,
    body: &[u8],
    signature: &str,
    now: i64,
) -> Result<(), SignatureError> {
    let ts: i64 = timestamp
        .trim()
        .parse()
        .map_err(|_| SignatureError::BadTimestamp)?;
    if (now - ts).abs() > MAX_SKEW_SECONDS {
        return Err(SignatureError::Expired);
    }
    let nonce = nonce.trim();
    if !is_valid_nonce(nonce) {
        return Err(SignatureError::BadNonce);
    }
    let expected = from_hex(signature.trim()).ok_or(SignatureError::Mismatch)?;
    mac(secret, ts, nonce, body)
        .verify_slice(&expected)
        .map_err(|_| SignatureError::Mismatch)
}

/// The current time in Unix seconds.
pub(crate) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    let digit = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    text.as_bytes()
        .chunks(2)
        .map(|pair| Some((digit(pair[0])? << 4) | digit(pair[1])?))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "jds_test_secret";
    const NONCE: &str = "n0nce-0123456789abcdef";
    const BODY: &[u8] =
        br#"{"txt_client_ref":"C1001","int_amount":150000,"txt_order_ref":"ORD-1001"}"#;

    #[test]
    fn signs_like_the_server() {
        // printf '%s.%s.%s' 1700000000 n0nce-0123456789abcdef "$BODY" \
        //   | openssl dgst -sha256 -hmac jds_test_secret -hex
        assert_eq!(
            sign(SECRET, 1_700_000_000, NONCE, BODY),
            "98e19debc5eb9b52ca6c3c73d64744416707fd92a05248365dd6ab041faa8918"
        );
    }

    #[test]
    fn verifies_its_own_signature() {
        let sig = sign(SECRET, 1_700_000_000, NONCE, BODY);
        assert_eq!(
            verify(SECRET, "1700000000", NONCE, BODY, &sig, 1_700_000_100),
            Ok(())
        );
        let upper = sig.to_uppercase();
        assert_eq!(
            verify(SECRET, "1700000000", NONCE, BODY, &upper, 1_700_000_100),
            Ok(())
        );
    }

    #[test]
    fn refuses_what_the_server_refuses() {
        let sig = sign(SECRET, 1_700_000_000, NONCE, BODY);
        let check = |ts: &str, nonce: &str, body: &[u8], sig: &str, now: i64| {
            verify(SECRET, ts, nonce, body, sig, now)
        };
        assert_eq!(
            check("x", NONCE, BODY, &sig, 1_700_000_000),
            Err(SignatureError::BadTimestamp)
        );
        assert_eq!(
            check("1700000000", NONCE, BODY, &sig, 1_700_000_301),
            Err(SignatureError::Expired)
        );
        assert_eq!(
            check("1700000000", NONCE, BODY, &sig, 1_699_999_699),
            Err(SignatureError::Expired)
        );
        assert_eq!(
            check("1700000000", "short", BODY, &sig, 1_700_000_000),
            Err(SignatureError::BadNonce)
        );
        assert_eq!(
            check("1700000000", NONCE, b"{}", &sig, 1_700_000_000),
            Err(SignatureError::Mismatch)
        );
        assert_eq!(
            check("1700000000", NONCE, BODY, "zz", 1_700_000_000),
            Err(SignatureError::Mismatch)
        );
        assert_eq!(
            verify("other", "1700000000", NONCE, BODY, &sig, 1_700_000_000),
            Err(SignatureError::Mismatch)
        );
    }

    #[test]
    fn nonces_are_new_and_valid() {
        let (a, b) = (new_nonce(), new_nonce());
        assert!(is_valid_nonce(&a) && is_valid_nonce(&b));
        assert_ne!(a, b);
        assert!(!is_valid_nonce("has space 0123456789"));
        assert!(!is_valid_nonce(&"a".repeat(65)));
    }
}
