//! What the Gateway API returns.
//!
//! Field names are Rust-style; each one's doc names the JSON field it comes
//! from (`int_amount`, `txt_order_ref`…), as written in the API docs
//! (<https://api.jdtopup.com/docs>). Amounts are **satang** (`150000` =
//! 1,500.00 baht) and times are Unix seconds. Fields added to the API
//! later are ignored until this crate learns them, so a newer server never
//! breaks an older client.

use serde::{Deserialize, Deserializer, Serialize};

/// `""` (or `"#"`, the server's "none") becomes `None`.
fn empty_as_none<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let s = Option::<String>::deserialize(d)?;
    Ok(s.filter(|s| !s.is_empty() && s != "#"))
}

/// `0` becomes `None`.
fn zero_as_none<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    let n = Option::<i64>::deserialize(d)?;
    Ok(n.filter(|n| *n != 0))
}

macro_rules! string_enum {
    (
        $(#[$meta:meta])*
        $name:ident { $($(#[$vmeta:meta])* $variant:ident = $text:literal,)+ }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(from = "String", into = "String")]
        pub enum $name {
            $($(#[$vmeta])* $variant,)+
            /// A value this version of the crate does not know yet.
            Other(String),
        }

        impl $name {
            /// The value as the API writes it.
            pub fn as_str(&self) -> &str {
                match self {
                    $($name::$variant => $text,)+
                    $name::Other(s) => s,
                }
            }
        }

        impl From<String> for $name {
            fn from(s: String) -> Self {
                match s.as_str() {
                    $($text => $name::$variant,)+
                    _ => $name::Other(s),
                }
            }
        }

        impl From<$name> for String {
            fn from(v: $name) -> String {
                v.as_str().to_string()
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

string_enum! {
    /// Where a deposit stands (`txt_status`).
    ///
    /// ```text
    /// pending ──(staff take it)──▶ reviewing ──▶ approved
    ///    │                            └──▶ rejected
    ///    ├──(no slip in time)──▶ expired
    ///    └──(cancel_deposit, before a slip)──▶ cancelled
    /// ```
    DepositStatus {
        /// Waiting for the slip, or for staff to take it.
        Pending = "pending",
        /// A staff member is checking the slip.
        Reviewing = "reviewing",
        /// Credit the customer: `amount_confirmed` satang.
        Approved = "approved",
        /// Refused; `reason` says why.
        Rejected = "rejected",
        /// No slip arrived in time. A late slip can still open a new
        /// deposit ([Client::upload_late_slip](crate::Client::upload_late_slip)).
        Expired = "expired",
        /// The website cancelled it.
        Cancelled = "cancelled",
    }
}

impl DepositStatus {
    /// Whether the status can no longer change.
    pub fn is_final(&self) -> bool {
        matches!(
            self,
            DepositStatus::Approved
                | DepositStatus::Rejected
                | DepositStatus::Expired
                | DepositStatus::Cancelled
        )
    }
}

string_enum! {
    /// Where a withdrawal stands (`txt_status`).
    ///
    /// ```text
    /// pending ──▶ reviewing ──▶ transferred ──▶ approved
    ///    │            └──▶ rejected ◀───┘
    ///    └──(cancel_withdraw, before staff take it)──▶ cancelled
    /// ```
    WithdrawStatus {
        /// Waiting for staff to take it.
        Pending = "pending",
        /// A staff member took it and is paying it.
        Reviewing = "reviewing",
        /// Paid; waiting for approval.
        Transferred = "transferred",
        /// Paid and approved.
        Approved = "approved",
        /// Refused; give the amount back to the customer.
        Rejected = "rejected",
        /// The website cancelled it; give the amount back to the customer.
        Cancelled = "cancelled",
    }
}

impl WithdrawStatus {
    /// Whether the status can no longer change.
    pub fn is_final(&self) -> bool {
        matches!(
            self,
            WithdrawStatus::Approved | WithdrawStatus::Rejected | WithdrawStatus::Cancelled
        )
    }
}

string_enum! {
    /// How a transaction was made (`txt_channel`).
    Channel {
        /// Through the Gateway API.
        Api = "api",
        /// On the Hosted Pay Page.
        Hosted = "hosted",
    }
}

string_enum! {
    /// A deposit or a withdrawal (`txt_kind`).
    Kind {
        /// A deposit.
        Deposit = "deposit",
        /// A withdrawal.
        Withdraw = "withdraw",
    }
}

string_enum! {
    /// A webhook event (`txt_event`, header `X-JD-Event`).
    EventName {
        /// Credit the customer [Deposit::amount_confirmed].
        DepositApproved = "deposit.approved",
        /// Staff refused the slip.
        DepositRejected = "deposit.rejected",
        /// No slip arrived in time.
        DepositExpired = "deposit.expired",
        /// You cancelled it.
        DepositCancelled = "deposit.cancelled",
        /// The money was paid out.
        WithdrawApproved = "withdraw.approved",
        /// Give the amount back to the customer.
        WithdrawRejected = "withdraw.rejected",
        /// Give the amount back to the customer.
        WithdrawCancelled = "withdraw.cancelled",
        /// Sent by the owner from user-app to test your receiver.
        WebhookTest = "webhook.test",
    }
}

string_enum! {
    /// Language of a hosted page (`txt_language`).
    Language {
        /// Thai (the default).
        Thai = "th",
        /// English.
        English = "en",
    }
}

/// The API key's organization and its limits ([Client::account_info](crate::Client::account_info)).
/// Amounts are satang; `0` = no limit.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct AccountInfo {
    /// `txt_code`
    #[serde(rename = "txt_code")]
    pub code: String,
    /// `txt_name`
    #[serde(rename = "txt_name")]
    pub name: String,
    /// `txt_timezone`: IANA zone that days (limits, list dates) follow.
    #[serde(rename = "txt_timezone")]
    pub timezone: String,
    /// `int_utc_offset`: the zone's current offset in seconds (`25200` = UTC+7).
    #[serde(rename = "int_utc_offset")]
    pub utc_offset: i32,
    /// `int_server_time`: the server's clock. Your clock must be within 5
    /// minutes of it, or requests fail with `InvalidSignature`.
    #[serde(rename = "int_server_time")]
    pub server_time: i64,
    /// `int_deposit_min`
    #[serde(rename = "int_deposit_min")]
    pub deposit_min: i64,
    /// `int_deposit_max`
    #[serde(rename = "int_deposit_max")]
    pub deposit_max: i64,
    /// `int_deposit_expire_minutes`: how long a new deposit waits for its slip.
    #[serde(rename = "int_deposit_expire_minutes")]
    pub deposit_expire_minutes: i64,
    /// `int_late_slip_days`: days after expiry a late slip is taken (0 = off).
    #[serde(rename = "int_late_slip_days")]
    pub late_slip_days: i64,
    /// `int_withdraw_min`
    #[serde(rename = "int_withdraw_min")]
    pub withdraw_min: i64,
    /// `int_withdraw_max`
    #[serde(rename = "int_withdraw_max")]
    pub withdraw_max: i64,
    /// `jsa_return_hosts`: hosts the hosted pages may send customers back
    /// to. Empty = checkouts and history links cannot be made yet.
    #[serde(rename = "jsa_return_hosts")]
    pub return_hosts: Vec<String>,
}

/// A bank a customer's account can be at ([Client::banks](crate::Client::banks)).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Bank {
    /// `txt_code`: use it as the bank code, e.g. `kbank`.
    #[serde(rename = "txt_code")]
    pub code: String,
    /// `txt_name`
    #[serde(rename = "txt_name")]
    pub name: String,
    /// `txt_name_th`
    #[serde(rename = "txt_name_th")]
    pub name_th: String,
    /// `txt_logo_url`: path of the SVG logo on the API host
    /// (`/bank/logo/kbank.svg?v=…`).
    #[serde(rename = "txt_logo_url")]
    pub logo_url: String,
}

#[cfg(feature = "client")]
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct BankList {
    pub jsa_list: Vec<Bank>,
}

/// A customer of the website ([Client::upsert_client](crate::Client::upsert_client)).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct ClientInfo {
    /// `txt_uid`: JDTopup's id.
    #[serde(rename = "txt_uid")]
    pub uid: String,
    /// `int_stamp`: when it was created.
    #[serde(rename = "int_stamp")]
    pub stamp: i64,
    /// `txt_client_ref`: the website's id.
    #[serde(rename = "txt_client_ref")]
    pub client_ref: String,
    /// `txt_name`
    #[serde(rename = "txt_name")]
    pub name: String,
    /// `is_blocked`: staff blocked the customer; new transactions fail with
    /// `ClientBlocked`.
    #[serde(rename = "is_blocked")]
    pub is_blocked: bool,
}

/// One of a customer's bank accounts.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct ClientBankAccount {
    /// `txt_uid`: pass it to [Payout::Saved] to pay into this account.
    #[serde(rename = "txt_uid")]
    pub uid: String,
    /// `txt_bank_code`
    #[serde(rename = "txt_bank_code")]
    pub bank_code: String,
    /// `txt_number_masked`, e.g. `xxx-x-x1234-x`.
    #[serde(rename = "txt_number_masked")]
    pub number_masked: String,
    /// `txt_name`: the account holder.
    #[serde(rename = "txt_name")]
    pub name: String,
    /// `is_verified` (not used yet).
    #[serde(rename = "is_verified")]
    pub is_verified: bool,
}

/// A customer's saved accounts ([Client::client_bank_accounts](crate::Client::client_bank_accounts)).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct ClientBankAccounts {
    /// `txt_client_ref`
    #[serde(rename = "txt_client_ref")]
    pub client_ref: String,
    /// `jsa_list`: newest first, at most 50.
    #[serde(rename = "jsa_list")]
    pub accounts: Vec<ClientBankAccount>,
}

/// The account a customer must transfer a deposit to (`jso_pay_to`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct PayTo {
    /// `txt_bank_code`
    #[serde(rename = "txt_bank_code")]
    pub bank_code: String,
    /// `txt_bank_name`
    #[serde(rename = "txt_bank_name")]
    pub bank_name: String,
    /// `txt_bank_name_th`
    #[serde(rename = "txt_bank_name_th")]
    pub bank_name_th: String,
    /// `txt_account_number`: in full, to show the customer.
    #[serde(rename = "txt_account_number")]
    pub account_number: String,
    /// `txt_account_name`
    #[serde(rename = "txt_account_name")]
    pub account_name: String,
    /// `txt_promptpay_id`: PromptPay linked to the account, if any.
    #[serde(rename = "txt_promptpay_id", deserialize_with = "empty_as_none")]
    pub promptpay_id: Option<String>,
    /// `txt_promptpay_payload`: Thai QR text that pays exactly the deposit
    /// amount; draw it as a QR code for the customer to scan.
    #[serde(rename = "txt_promptpay_payload", deserialize_with = "empty_as_none")]
    pub promptpay_payload: Option<String>,
}

/// A deposit (`deposit/create`, `transaction/status`, webhooks…).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Deposit {
    /// `txt_uid`: JDTopup's id.
    #[serde(rename = "txt_uid")]
    pub uid: String,
    /// `txt_order_ref`: the website's id; a late-slip deposit has
    /// `<order>~<n>`.
    #[serde(rename = "txt_order_ref")]
    pub order_ref: String,
    /// `txt_client_ref`
    #[serde(rename = "txt_client_ref")]
    pub client_ref: String,
    /// `txt_channel`
    #[serde(rename = "txt_channel")]
    pub channel: Channel,
    /// `int_amount`: satang the customer should transfer.
    #[serde(rename = "int_amount")]
    pub amount: i64,
    /// `int_amount_confirmed`: satang staff confirmed (0 until approved).
    /// **Credit this amount**: it can differ from `amount`.
    #[serde(rename = "int_amount_confirmed")]
    pub amount_confirmed: i64,
    /// `txt_status`
    #[serde(rename = "txt_status")]
    pub status: DepositStatus,
    /// `txt_reason`: why it was rejected or cancelled.
    #[serde(rename = "txt_reason")]
    pub reason: String,
    /// `int_stamp`: when it was created.
    #[serde(rename = "int_stamp")]
    pub stamp: i64,
    /// `int_expire_at`: without a slip by then, it expires.
    #[serde(rename = "int_expire_at")]
    pub expire_at: i64,
    /// `int_reviewed_at`: when it was approved or rejected.
    #[serde(rename = "int_reviewed_at", deserialize_with = "zero_as_none")]
    pub reviewed_at: Option<i64>,
    /// `is_slip_uploaded`
    #[serde(rename = "is_slip_uploaded")]
    pub is_slip_uploaded: bool,
    /// `txt_late_of_order_ref`: on a deposit opened by a late slip, the
    /// expired order it belongs to. When such a deposit is approved,
    /// credit **that** order.
    #[serde(rename = "txt_late_of_order_ref", deserialize_with = "empty_as_none")]
    pub late_of_order_ref: Option<String>,
    /// `txt_late_order_ref`: on an expired deposit, its newest late-slip
    /// deposit.
    #[serde(rename = "txt_late_order_ref", deserialize_with = "empty_as_none")]
    pub late_order_ref: Option<String>,
    /// `jso_pay_to`
    #[serde(rename = "jso_pay_to")]
    pub pay_to: PayTo,
}

impl Default for Deposit {
    fn default() -> Self {
        Deposit {
            uid: String::new(),
            order_ref: String::new(),
            client_ref: String::new(),
            channel: Channel::Api,
            amount: 0,
            amount_confirmed: 0,
            status: DepositStatus::Pending,
            reason: String::new(),
            stamp: 0,
            expire_at: 0,
            reviewed_at: None,
            is_slip_uploaded: false,
            late_of_order_ref: None,
            late_order_ref: None,
            pay_to: PayTo::default(),
        }
    }
}

/// Where a withdrawal is paid to (`jso_payout`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct PayoutAccount {
    /// `txt_bank_code`
    #[serde(rename = "txt_bank_code")]
    pub bank_code: String,
    /// `txt_number_masked`
    #[serde(rename = "txt_number_masked")]
    pub number_masked: String,
    /// `txt_name`
    #[serde(rename = "txt_name")]
    pub name: String,
}

/// A withdrawal (`withdraw/create`, `transaction/status`, webhooks…).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Withdraw {
    /// `txt_uid`
    #[serde(rename = "txt_uid")]
    pub uid: String,
    /// `txt_order_ref`
    #[serde(rename = "txt_order_ref")]
    pub order_ref: String,
    /// `txt_client_ref`
    #[serde(rename = "txt_client_ref")]
    pub client_ref: String,
    /// `txt_channel`
    #[serde(rename = "txt_channel")]
    pub channel: Channel,
    /// `int_amount`: satang.
    #[serde(rename = "int_amount")]
    pub amount: i64,
    /// `txt_status`
    #[serde(rename = "txt_status")]
    pub status: WithdrawStatus,
    /// `txt_reason`: why it was rejected or cancelled.
    #[serde(rename = "txt_reason")]
    pub reason: String,
    /// `txt_transfer_ref`: the bank's reference once transferred.
    #[serde(rename = "txt_transfer_ref", deserialize_with = "empty_as_none")]
    pub transfer_ref: Option<String>,
    /// `int_stamp`
    #[serde(rename = "int_stamp")]
    pub stamp: i64,
    /// `int_transferred_at`
    #[serde(rename = "int_transferred_at", deserialize_with = "zero_as_none")]
    pub transferred_at: Option<i64>,
    /// `int_reviewed_at`: when it was approved or rejected.
    #[serde(rename = "int_reviewed_at", deserialize_with = "zero_as_none")]
    pub reviewed_at: Option<i64>,
    /// `jso_payout`
    #[serde(rename = "jso_payout")]
    pub payout: PayoutAccount,
}

impl Default for Withdraw {
    fn default() -> Self {
        Withdraw {
            uid: String::new(),
            order_ref: String::new(),
            client_ref: String::new(),
            channel: Channel::Api,
            amount: 0,
            status: WithdrawStatus::Pending,
            reason: String::new(),
            transfer_ref: None,
            stamp: 0,
            transferred_at: None,
            reviewed_at: None,
            payout: PayoutAccount::default(),
        }
    }
}

/// An uploaded deposit slip ([Client::upload_slip](crate::Client::upload_slip)).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Slip {
    /// `txt_uid`
    #[serde(rename = "txt_uid")]
    pub uid: String,
    /// `txt_deposit_uid`
    #[serde(rename = "txt_deposit_uid")]
    pub deposit_uid: String,
    /// `txt_order_ref`
    #[serde(rename = "txt_order_ref")]
    pub order_ref: String,
    /// `int_width`: of the stored JPEG.
    #[serde(rename = "int_width")]
    pub width: u32,
    /// `int_height`
    #[serde(rename = "int_height")]
    pub height: u32,
    /// `txt_slip_ref`: `<bank>-<transfer ref>` from the slip's verification
    /// QR; `None` when the image has no readable QR (staff then check it by
    /// eye).
    #[serde(rename = "txt_slip_ref", deserialize_with = "empty_as_none")]
    pub slip_ref: Option<String>,
}

/// A late slip and the deposit it opened ([Client::upload_late_slip](crate::Client::upload_late_slip)).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct LateSlip {
    /// `txt_uid`: the slip.
    #[serde(rename = "txt_uid")]
    pub uid: String,
    /// `int_width`
    #[serde(rename = "int_width")]
    pub width: u32,
    /// `int_height`
    #[serde(rename = "int_height")]
    pub height: u32,
    /// `txt_slip_ref`
    #[serde(rename = "txt_slip_ref", deserialize_with = "empty_as_none")]
    pub slip_ref: Option<String>,
    /// `jso_deposit`: the new pending deposit (`order_ref` is
    /// `<order>~<n>`, `late_of_order_ref` the expired order).
    #[serde(rename = "jso_deposit")]
    pub deposit: Deposit,
}

/// A Hosted Pay Page link ([Client::create_checkout](crate::Client::create_checkout)).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Checkout {
    /// `txt_uid`
    #[serde(rename = "txt_uid")]
    pub uid: String,
    /// `txt_kind`
    #[serde(rename = "txt_kind")]
    pub kind: Kind,
    /// `txt_order_ref`
    #[serde(rename = "txt_order_ref")]
    pub order_ref: String,
    /// `txt_client_ref`
    #[serde(rename = "txt_client_ref")]
    pub client_ref: String,
    /// `int_amount`
    #[serde(rename = "int_amount")]
    pub amount: i64,
    /// `txt_checkout_url`: send the customer here. Keep it private.
    #[serde(rename = "txt_checkout_url")]
    pub checkout_url: String,
    /// `int_expire_at`: after this the page only shows the status.
    #[serde(rename = "int_expire_at")]
    pub expire_at: i64,
    /// `txt_target_uid`: the deposit (made at once) or the withdrawal (made
    /// when the customer confirms it; `None` until then).
    #[serde(rename = "txt_target_uid", deserialize_with = "empty_as_none")]
    pub target_uid: Option<String>,
}

impl Default for Checkout {
    fn default() -> Self {
        Checkout {
            uid: String::new(),
            kind: Kind::Deposit,
            order_ref: String::new(),
            client_ref: String::new(),
            amount: 0,
            checkout_url: String::new(),
            expire_at: 0,
            target_uid: None,
        }
    }
}

/// A link to a customer's history page ([Client::create_history_link](crate::Client::create_history_link)).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct HistoryLink {
    /// `txt_client_ref`
    #[serde(rename = "txt_client_ref")]
    pub client_ref: String,
    /// `txt_history_url`: send the customer here. Keep it private.
    #[serde(rename = "txt_history_url")]
    pub url: String,
    /// `int_expire_at`: the link stops working after this (30 minutes).
    #[serde(rename = "int_expire_at")]
    pub expire_at: i64,
}

/// One page of [Client::list_deposits](crate::Client::list_deposits) or
/// [Client::list_withdraws](crate::Client::list_withdraws), newest first.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, bound(deserialize = "T: Deserialize<'de>"))]
#[non_exhaustive]
pub struct Page<T> {
    /// `txt_date_from`: the first day listed (`YYYY-MM-DD`, the
    /// organization's time zone).
    #[serde(rename = "txt_date_from")]
    pub date_from: String,
    /// `txt_date_to`
    #[serde(rename = "txt_date_to")]
    pub date_to: String,
    /// `jsa_items`
    #[serde(rename = "jsa_items")]
    pub items: Vec<T>,
    /// `txt_next_cursor`: pass it to [ListQuery::cursor](crate::ListQuery::cursor)
    /// for the next page; `None` = this was the last page.
    #[serde(rename = "txt_next_cursor", deserialize_with = "empty_as_none")]
    pub next_cursor: Option<String>,
}

impl<T> Default for Page<T> {
    fn default() -> Self {
        Page {
            date_from: String::new(),
            date_to: String::new(),
            items: Vec::new(),
            next_cursor: None,
        }
    }
}

/// Where a withdrawal is paid ([CreateWithdraw](crate::CreateWithdraw)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payout {
    /// An account saved for the customer, by [ClientBankAccount::uid].
    Saved(String),
    /// A new account; it is saved for the customer. Its holder name does
    /// **not** count for automatic deposit approval: register accounts
    /// with [Client::add_client_bank_account](crate::Client::add_client_bank_account)
    /// for that.
    New {
        /// Bank code from [Client::banks](crate::Client::banks), e.g. `kbank`.
        bank_code: String,
        /// 6-20 digits; spaces and dashes are removed.
        number: String,
        /// Account holder name as the bank shows it.
        name: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_deposit_as_the_server_writes_it() {
        let json = r#"{
            "txt_uid": "01JD0000000000000000000000",
            "txt_order_ref": "ORD-1001",
            "txt_client_ref": "C1001",
            "txt_channel": "api",
            "int_amount": 150000,
            "int_amount_confirmed": 0,
            "txt_status": "pending",
            "txt_reason": "",
            "int_stamp": 1700000000,
            "int_expire_at": 1700001800,
            "int_reviewed_at": 0,
            "is_slip_uploaded": false,
            "txt_late_of_order_ref": "",
            "txt_late_order_ref": "",
            "jso_pay_to": {
                "txt_bank_code": "kbank",
                "txt_bank_name": "Kasikornbank",
                "txt_bank_name_th": "ธนาคารกสิกรไทย",
                "txt_account_number": "1234567890",
                "txt_account_name": "JD Shop",
                "txt_promptpay_id": "",
                "txt_promptpay_payload": "",
                "txt_new_field": "ignored"
            }
        }"#;
        let d: Deposit = serde_json::from_str(json).unwrap();
        assert_eq!(d.amount, 150_000);
        assert_eq!(d.status, DepositStatus::Pending);
        assert!(!d.status.is_final());
        assert_eq!(d.channel, Channel::Api);
        assert_eq!(d.reviewed_at, None);
        assert_eq!(d.late_of_order_ref, None);
        assert_eq!(d.pay_to.promptpay_id, None);
        assert_eq!(d.pay_to.account_number, "1234567890");
    }

    #[test]
    fn keeps_values_it_does_not_know() {
        let s: DepositStatus = serde_json::from_str(r#""on_hold""#).unwrap();
        assert_eq!(s, DepositStatus::Other("on_hold".into()));
        assert_eq!(s.as_str(), "on_hold");
        assert_eq!(serde_json::to_string(&s).unwrap(), r#""on_hold""#);
        assert!(WithdrawStatus::from("cancelled".to_string()).is_final());
    }

    #[test]
    fn hash_means_none() {
        let c: Checkout =
            serde_json::from_str(r##"{"txt_kind":"withdraw","txt_target_uid":"#"}"##).unwrap();
        assert_eq!(c.kind, Kind::Withdraw);
        assert_eq!(c.target_uid, None);
    }
}
