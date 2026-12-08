//! Receiving webhooks.
//!
//! When a deposit or withdrawal reaches a final status, JDTopup POSTs a
//! JSON event to the organization's webhook URL, signed like a Gateway
//! request (see [`crate::signature`]) plus two headers:
//!
//! ```text
//! X-JD-Event:    deposit.approved
//! X-JD-Delivery: <event id, the same on every retry>
//! ```
//!
//! Answer any 2xx once you have handled it; anything else is retried for
//! about 32 hours. The same event can therefore arrive more than once:
//! in one database transaction, skip [Event::delivery_id] if you handled
//! it before, otherwise record it and apply the event.
//!
//! **Verify the raw body**: the signature is over the bytes as received,
//! so read the body as bytes, not as parsed JSON.
//!
//! ```
//! use jdtopup::webhook::{self, EventData};
//!
//! fn receive(secret: &str, headers: &[(&str, &str)], body: &[u8]) -> u16 {
//!     let lookup = |name: &str| {
//!         headers
//!             .iter()
//!             .find(|(n, _)| n.eq_ignore_ascii_case(name))
//!             .map(|(_, v)| v.to_string())
//!     };
//!     let event = match webhook::verify(secret, lookup, body) {
//!         Ok(event) => event,
//!         Err(_) => return 401,
//!     };
//!     match &event.data {
//!         EventData::Deposit(d) if d.status == jdtopup::DepositStatus::Approved => {
//!             // credit d.amount_confirmed satang to d.client_ref for d.order_ref
//!         }
//!         _ => {}
//!     }
//!     200
//! }
//! ```

use serde::{Deserialize, Serialize};

use crate::{
    signature::{self, SignatureError},
    types::{Deposit, EventName, Withdraw},
};

/// Header names besides those in [`crate::signature`].
/// `X-JD-Event`.
pub const HEADER_EVENT: &str = "x-jd-event";
/// `X-JD-Delivery`.
pub const HEADER_DELIVERY: &str = "x-jd-delivery";

/// A verified webhook.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Event {
    /// `X-JD-Delivery` (= `txt_uid`): the same on every retry of this
    /// event. Use it to handle each event once.
    pub delivery_id: String,
    /// `txt_event`
    pub name: EventName,
    /// `int_stamp`: when the event happened.
    pub stamp: i64,
    /// `X-JD-Key`: the API key it was signed for.
    pub api_key: String,
    /// `jso_data`
    pub data: EventData,
}

/// What an event is about.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum EventData {
    /// `deposit.*`: the deposit as [Client::deposit_status](crate::Client::deposit_status)
    /// returns it.
    Deposit(Box<Deposit>),
    /// `withdraw.*`: the withdrawal as [Client::withdraw_status](crate::Client::withdraw_status)
    /// returns it.
    Withdraw(Box<Withdraw>),
    /// `webhook.test`.
    Test(TestData),
    /// An event this version of the crate does not know yet.
    Other(serde_json::Value),
}

/// `jso_data` of `webhook.test`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct TestData {
    /// `txt_message`
    #[serde(rename = "txt_message")]
    pub message: String,
    /// `txt_domain_code`: the organization's code.
    #[serde(rename = "txt_domain_code")]
    pub domain_code: String,
}

/// Why a webhook was refused. Answer 401 to all of them.
#[derive(Debug)]
#[non_exhaustive]
pub enum WebhookError {
    /// A required header is missing.
    MissingHeader(&'static str),
    /// The signature, timestamp or nonce is wrong.
    Signature(SignatureError),
    /// The body is not an event (it was signed, so this should not happen).
    Body(serde_json::Error),
}

impl std::fmt::Display for WebhookError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WebhookError::MissingHeader(h) => write!(f, "the {h} header is missing"),
            WebhookError::Signature(e) => write!(f, "webhook refused: {e}"),
            WebhookError::Body(e) => write!(f, "the webhook body is not an event: {e}"),
        }
    }
}

impl std::error::Error for WebhookError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            WebhookError::MissingHeader(_) => None,
            WebhookError::Signature(e) => Some(e),
            WebhookError::Body(e) => Some(e),
        }
    }
}

#[derive(Deserialize)]
struct Body {
    #[serde(default)]
    txt_uid: String,
    txt_event: EventName,
    #[serde(default)]
    int_stamp: i64,
    #[serde(default)]
    jso_data: serde_json::Value,
}

/// Verifies a webhook with your API secret and reads it.
///
/// `header` looks up a request header by its lowercase name (`x-jd-nonce`…)
/// — header names are case-insensitive, so look them up that way. `body` is
/// the raw request body.
pub fn verify(
    secret: &str,
    header: impl Fn(&str) -> Option<String>,
    body: &[u8],
) -> Result<Event, WebhookError> {
    verify_at(secret, header, body, signature::now())
}

/// [verify] against the clock `now` (Unix seconds), for tests.
pub fn verify_at(
    secret: &str,
    header: impl Fn(&str) -> Option<String>,
    body: &[u8],
    now: i64,
) -> Result<Event, WebhookError> {
    let get = |name: &'static str| header(name).ok_or(WebhookError::MissingHeader(name));
    let timestamp = get(signature::HEADER_TIMESTAMP)?;
    let nonce = get(signature::HEADER_NONCE)?;
    let sig = get(signature::HEADER_SIGNATURE)?;
    signature::verify(secret, &timestamp, &nonce, body, &sig, now)
        .map_err(WebhookError::Signature)?;

    let parsed: Body = serde_json::from_slice(body).map_err(WebhookError::Body)?;
    let data = match &parsed.txt_event {
        EventName::WebhookTest => {
            EventData::Test(serde_json::from_value(parsed.jso_data).map_err(WebhookError::Body)?)
        }
        EventName::Other(_) => EventData::Other(parsed.jso_data),
        name if name.as_str().starts_with("deposit.") => EventData::Deposit(Box::new(
            serde_json::from_value(parsed.jso_data).map_err(WebhookError::Body)?,
        )),
        _ => EventData::Withdraw(Box::new(
            serde_json::from_value(parsed.jso_data).map_err(WebhookError::Body)?,
        )),
    };
    let delivery_id = header(HEADER_DELIVERY)
        .filter(|d| !d.trim().is_empty())
        .unwrap_or(parsed.txt_uid);
    Ok(Event {
        delivery_id,
        name: parsed.txt_event,
        stamp: parsed.int_stamp,
        api_key: header(signature::HEADER_KEY).unwrap_or_default(),
        data,
    })
}

/// [verify] with an `http::HeaderMap` (axum, hyper, reqwest, warp…).
#[cfg(feature = "http")]
pub fn verify_http(
    secret: &str,
    headers: &http::HeaderMap,
    body: &[u8],
) -> Result<Event, WebhookError> {
    verify(
        secret,
        |name| {
            headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        },
        body,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DepositStatus;

    const SECRET: &str = "jds_test_secret";
    const NOW: i64 = 1_700_000_000;

    fn signed(body: &str, event: &str) -> Vec<(&'static str, String)> {
        let nonce = "0123456789abcdef0123";
        vec![
            ("X-JD-Key", "jdk_test".to_string()),
            ("X-JD-Timestamp", NOW.to_string()),
            ("X-JD-Nonce", nonce.to_string()),
            (
                "X-JD-Signature",
                signature::sign(SECRET, NOW, nonce, body.as_bytes()),
            ),
            ("X-JD-Event", event.to_string()),
            ("X-JD-Delivery", "01JDEVENT0000000000000000".to_string()),
        ]
    }

    fn lookup<'a>(headers: &'a [(&'static str, String)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| {
            headers
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.clone())
        }
    }

    #[test]
    fn reads_an_approved_deposit() {
        let body = r#"{"txt_uid":"01JDEVENT0000000000000000","txt_event":"deposit.approved","int_stamp":1700000000,
            "jso_data":{"txt_order_ref":"ORD-1001","txt_client_ref":"C1001","int_amount":150000,
            "int_amount_confirmed":150000,"txt_status":"approved","txt_channel":"hosted"}}"#;
        let headers = signed(body, "deposit.approved");
        let event = verify_at(SECRET, lookup(&headers), body.as_bytes(), NOW + 10).unwrap();
        assert_eq!(event.name, EventName::DepositApproved);
        assert_eq!(event.delivery_id, "01JDEVENT0000000000000000");
        assert_eq!(event.api_key, "jdk_test");
        let EventData::Deposit(d) = event.data else {
            panic!()
        };
        assert_eq!(d.status, DepositStatus::Approved);
        assert_eq!(d.amount_confirmed, 150_000);
    }

    #[test]
    fn reads_test_and_unknown_events() {
        let body = r#"{"txt_uid":"u","txt_event":"webhook.test","int_stamp":1,"jso_data":{"txt_message":"hi","txt_domain_code":"SHOP"}}"#;
        let headers = signed(body, "webhook.test");
        let event = verify_at(SECRET, lookup(&headers), body.as_bytes(), NOW).unwrap();
        assert!(matches!(event.data, EventData::Test(ref t) if t.domain_code == "SHOP"));

        let body = r#"{"txt_uid":"u","txt_event":"payout.later","int_stamp":1,"jso_data":{"x":1}}"#;
        let headers = signed(body, "payout.later");
        let event = verify_at(SECRET, lookup(&headers), body.as_bytes(), NOW).unwrap();
        assert!(matches!(event.data, EventData::Other(_)));
    }

    #[test]
    fn refuses_a_changed_body_or_an_old_one() {
        let body = r#"{"txt_uid":"u","txt_event":"webhook.test","jso_data":{}}"#;
        let headers = signed(body, "webhook.test");
        let changed = body.replace("u", "v");
        assert!(matches!(
            verify_at(SECRET, lookup(&headers), changed.as_bytes(), NOW),
            Err(WebhookError::Signature(SignatureError::Mismatch))
        ));
        assert!(matches!(
            verify_at(SECRET, lookup(&headers), body.as_bytes(), NOW + 301),
            Err(WebhookError::Signature(SignatureError::Expired))
        ));
        assert!(matches!(
            verify_at("other", lookup(&headers), body.as_bytes(), NOW),
            Err(WebhookError::Signature(SignatureError::Mismatch))
        ));
        assert!(matches!(
            verify_at(SECRET, |_| None, body.as_bytes(), NOW),
            Err(WebhookError::MissingHeader("x-jd-timestamp"))
        ));
    }
}
