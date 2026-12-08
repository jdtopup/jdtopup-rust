//! What you send to the Gateway API.
//!
//! Each request has a `new` with its required fields and setters for the
//! optional ones:
//!
//! ```
//! use jdtopup::CreateDeposit;
//!
//! let req = CreateDeposit::new("C1001", "ORD-1001", 150_000).client_name("Somchai");
//! ```
//!
//! Ids from your website (`client_ref`, `order_ref`) are 1-64 characters
//! of letters, digits and `. _ - : @`. Amounts are satang, above 0.

use serde::Serialize;

use crate::types::{Kind, Language, Payout};

/// [Client::create_deposit](crate::Client::create_deposit).
#[derive(Debug, Clone, Serialize)]
pub struct CreateDeposit {
    #[serde(rename = "txt_client_ref")]
    client_ref: String,
    #[serde(rename = "txt_client_name", skip_serializing_if = "Option::is_none")]
    client_name: Option<String>,
    #[serde(rename = "int_amount")]
    amount: i64,
    #[serde(rename = "txt_order_ref")]
    order_ref: String,
}

impl CreateDeposit {
    /// A deposit of `amount` satang for the customer `client_ref` (created
    /// if new). `order_ref` is your order id: sending the same order again
    /// returns the same deposit, so a timed-out call is safe to repeat.
    pub fn new(client_ref: impl Into<String>, order_ref: impl Into<String>, amount: i64) -> Self {
        CreateDeposit {
            client_ref: client_ref.into(),
            client_name: None,
            amount,
            order_ref: order_ref.into(),
        }
    }

    /// The name of a new customer.
    pub fn client_name(mut self, name: impl Into<String>) -> Self {
        self.client_name = Some(name.into());
        self
    }
}

/// [Client::create_withdraw](crate::Client::create_withdraw).
#[derive(Debug, Clone)]
pub struct CreateWithdraw {
    client_ref: String,
    client_name: Option<String>,
    amount: i64,
    order_ref: String,
    payout: Payout,
}

impl CreateWithdraw {
    /// A withdrawal of `amount` satang for `client_ref` into `payout`.
    /// Idempotent by `order_ref` like [CreateDeposit::new].
    pub fn new(
        client_ref: impl Into<String>,
        order_ref: impl Into<String>,
        amount: i64,
        payout: Payout,
    ) -> Self {
        CreateWithdraw {
            client_ref: client_ref.into(),
            client_name: None,
            amount,
            order_ref: order_ref.into(),
            payout,
        }
    }

    /// The name of a new customer.
    pub fn client_name(mut self, name: impl Into<String>) -> Self {
        self.client_name = Some(name.into());
        self
    }
}

impl Serialize for CreateWithdraw {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Wire<'a> {
            txt_client_ref: &'a str,
            #[serde(skip_serializing_if = "Option::is_none")]
            txt_client_name: Option<&'a str>,
            int_amount: i64,
            txt_order_ref: &'a str,
            #[serde(skip_serializing_if = "Option::is_none")]
            txt_client_bank_account_uid: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            txt_bank_code: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            txt_number: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            txt_name: Option<&'a str>,
        }
        let mut wire = Wire {
            txt_client_ref: &self.client_ref,
            txt_client_name: self.client_name.as_deref(),
            int_amount: self.amount,
            txt_order_ref: &self.order_ref,
            txt_client_bank_account_uid: None,
            txt_bank_code: None,
            txt_number: None,
            txt_name: None,
        };
        match &self.payout {
            Payout::Saved(uid) => wire.txt_client_bank_account_uid = Some(uid),
            Payout::New {
                bank_code,
                number,
                name,
            } => {
                wire.txt_bank_code = Some(bank_code);
                wire.txt_number = Some(number);
                wire.txt_name = Some(name);
            }
        }
        wire.serialize(s)
    }
}

/// [Client::add_client_bank_account](crate::Client::add_client_bank_account).
#[derive(Debug, Clone, Serialize)]
pub struct NewClientBankAccount {
    #[serde(rename = "txt_client_ref")]
    client_ref: String,
    #[serde(rename = "txt_bank_code")]
    bank_code: String,
    #[serde(rename = "txt_number")]
    number: String,
    #[serde(rename = "txt_name")]
    name: String,
}

impl NewClientBankAccount {
    /// The customer's account at `bank_code` (from [Client::banks](crate::Client::banks),
    /// e.g. `kbank`), `number` (6-20 digits; spaces and dashes are removed)
    /// and holder `name` **as the bank shows it**: automatic deposit
    /// approval compares it with the sender's name on the slip.
    pub fn new(
        client_ref: impl Into<String>,
        bank_code: impl Into<String>,
        number: impl Into<String>,
        name: impl Into<String>,
    ) -> Self {
        NewClientBankAccount {
            client_ref: client_ref.into(),
            bank_code: bank_code.into(),
            number: number.into(),
            name: name.into(),
        }
    }
}

/// [Client::create_checkout](crate::Client::create_checkout).
#[derive(Debug, Clone, Serialize)]
pub struct CreateCheckout {
    #[serde(rename = "txt_kind")]
    kind: Kind,
    #[serde(rename = "txt_client_ref")]
    client_ref: String,
    #[serde(rename = "txt_client_name", skip_serializing_if = "Option::is_none")]
    client_name: Option<String>,
    #[serde(rename = "int_amount")]
    amount: i64,
    #[serde(rename = "txt_order_ref")]
    order_ref: String,
    #[serde(rename = "txt_return_url")]
    return_url: String,
    #[serde(rename = "txt_language", skip_serializing_if = "Option::is_none")]
    language: Option<Language>,
}

impl CreateCheckout {
    /// A Hosted Pay Page for a deposit of `amount` satang. The page sends
    /// the customer back to `return_url`, whose host must be one of the
    /// organization's return hosts ([AccountInfo::return_hosts](crate::AccountInfo::return_hosts)).
    pub fn deposit(
        client_ref: impl Into<String>,
        order_ref: impl Into<String>,
        amount: i64,
        return_url: impl Into<String>,
    ) -> Self {
        Self::new(Kind::Deposit, client_ref, order_ref, amount, return_url)
    }

    /// A Hosted Pay Page where the customer asks to withdraw `amount`
    /// satang into an account they choose.
    pub fn withdraw(
        client_ref: impl Into<String>,
        order_ref: impl Into<String>,
        amount: i64,
        return_url: impl Into<String>,
    ) -> Self {
        Self::new(Kind::Withdraw, client_ref, order_ref, amount, return_url)
    }

    fn new(
        kind: Kind,
        client_ref: impl Into<String>,
        order_ref: impl Into<String>,
        amount: i64,
        return_url: impl Into<String>,
    ) -> Self {
        CreateCheckout {
            kind,
            client_ref: client_ref.into(),
            client_name: None,
            amount,
            order_ref: order_ref.into(),
            return_url: return_url.into(),
            language: None,
        }
    }

    /// The name of a new customer.
    pub fn client_name(mut self, name: impl Into<String>) -> Self {
        self.client_name = Some(name.into());
        self
    }

    /// The page's language (Thai when not set).
    pub fn language(mut self, language: Language) -> Self {
        self.language = Some(language);
        self
    }
}

/// [Client::create_history_link](crate::Client::create_history_link).
#[derive(Debug, Clone, Serialize)]
pub struct CreateHistoryLink {
    #[serde(rename = "txt_client_ref")]
    client_ref: String,
    #[serde(rename = "txt_return_url")]
    return_url: String,
    #[serde(rename = "txt_language", skip_serializing_if = "Option::is_none")]
    language: Option<Language>,
}

impl CreateHistoryLink {
    /// A 30-minute link to `client_ref`'s deposits and withdrawals of the
    /// last 90 days. The back button goes to `return_url` (a return host).
    pub fn new(client_ref: impl Into<String>, return_url: impl Into<String>) -> Self {
        CreateHistoryLink {
            client_ref: client_ref.into(),
            return_url: return_url.into(),
            language: None,
        }
    }

    /// The page's language (Thai when not set).
    pub fn language(mut self, language: Language) -> Self {
        self.language = Some(language);
        self
    }
}

/// Filters of [Client::list_deposits](crate::Client::list_deposits) and
/// [Client::list_withdraws](crate::Client::list_withdraws).
///
/// Without dates it lists the last 30 days. Status values are those of
/// [DepositStatus](crate::DepositStatus) or [WithdrawStatus](crate::WithdrawStatus).
#[derive(Debug, Clone, Default, Serialize)]
pub struct ListQuery {
    #[serde(rename = "txt_client_ref", skip_serializing_if = "Option::is_none")]
    client_ref: Option<String>,
    #[serde(rename = "txt_status", skip_serializing_if = "Option::is_none")]
    status: Option<String>,
    #[serde(rename = "txt_date_from", skip_serializing_if = "Option::is_none")]
    date_from: Option<String>,
    #[serde(rename = "txt_date_to", skip_serializing_if = "Option::is_none")]
    date_to: Option<String>,
    #[serde(rename = "int_limit", skip_serializing_if = "Option::is_none")]
    limit: Option<u32>,
    #[serde(rename = "txt_cursor", skip_serializing_if = "Option::is_none")]
    cursor: Option<String>,
}

impl ListQuery {
    /// Everything of the last 30 days, 50 a page.
    pub fn new() -> Self {
        Self::default()
    }

    /// Only this customer's.
    pub fn client_ref(mut self, client_ref: impl Into<String>) -> Self {
        self.client_ref = Some(client_ref.into());
        self
    }

    /// Only this status, e.g. `DepositStatus::Approved` or `"approved"`.
    pub fn status(mut self, status: impl Into<String>) -> Self {
        self.status = Some(status.into());
        self
    }

    /// Days `from` to `to` (`YYYY-MM-DD`, both included, in the
    /// organization's time zone), at most 93 days.
    pub fn dates(mut self, from: impl Into<String>, to: impl Into<String>) -> Self {
        self.date_from = Some(from.into());
        self.date_to = Some(to.into());
        self
    }

    /// Rows a page, 1-200 (default 50).
    pub fn limit(mut self, limit: u32) -> Self {
        self.limit = Some(limit);
        self
    }

    /// The page after the one whose [Page::next_cursor](crate::Page::next_cursor) this is.
    pub fn cursor(mut self, cursor: impl Into<String>) -> Self {
        self.cursor = Some(cursor.into());
        self
    }
}
