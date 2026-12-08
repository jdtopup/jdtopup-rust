//! Rust client for the [JDTopup](https://api.jdtopup.com/docs) Gateway API v1.
//!
//! JDTopup checks bank-transfer deposits and withdrawals for your website:
//! your customer transfers money to one of your organization's bank
//! accounts and uploads the slip, your staff approve it in JDTopup, and
//! JDTopup tells your server with a webhook.
//!
//! * [Client] calls the Gateway API from your server: customers, deposits,
//!   slips, withdrawals, status, history and Hosted Pay Page links. Every
//!   request is signed (HMAC-SHA256 with a new timestamp and nonce).
//! * [webhook::verify] checks and reads the webhooks JDTopup sends you.
//!
//! Amounts are whole **satang** (`i64`): `150000` = 1,500.00 baht. Times
//! are Unix seconds.
//!
//! ```no_run
//! # #[cfg(feature = "client")]
//! # async fn run() -> jdtopup::Result<()> {
//! use jdtopup::{Client, CreateDeposit};
//!
//! let jd = Client::new(std::env::var("JD_KEY").unwrap(), std::env::var("JD_SECRET").unwrap());
//!
//! // Your order ORD-1001: customer C1001 deposits 1,500.00 baht.
//! let deposit = jd.create_deposit(&CreateDeposit::new("C1001", "ORD-1001", 150_000)).await?;
//! let to = &deposit.pay_to;
//! println!("Transfer to {} {} ({})", to.bank_name, to.account_number, to.account_name);
//!
//! // The customer's slip.
//! let image = std::fs::read("slip.jpg").unwrap();
//! jd.upload_slip("ORD-1001", &image).await?;
//! # Ok(()) }
//! ```
//!
//! # Features
//!
//! * `client` (default): [Client], on `reqwest`.
//! * `rustls` (default) / `native-tls`: the client's TLS.
//! * `http`: [webhook::verify_http] for an `http::HeaderMap`.
//!
//! With `default-features = false` the crate only has [signature] and
//! [webhook], for a server that just receives webhooks.

#![cfg_attr(docsrs, feature(doc_auto_cfg))]
#![warn(missing_docs)]

#[cfg(feature = "client")]
mod client;
mod error;
#[cfg(feature = "client")]
mod requests;
pub mod signature;
mod types;
pub mod webhook;

#[cfg(feature = "client")]
pub use client::{Client, ClientBuilder, DEFAULT_BASE_URL};
pub use error::{ApiError, Error, ErrorCode, Result};
#[cfg(feature = "client")]
pub use requests::{
    CreateCheckout, CreateDeposit, CreateHistoryLink, CreateWithdraw, ListQuery,
    NewClientBankAccount,
};
pub use types::{
    AccountInfo, Bank, Channel, Checkout, ClientBankAccount, ClientBankAccounts, ClientInfo,
    Deposit, DepositStatus, EventName, HistoryLink, Kind, Language, LateSlip, Page, PayTo, Payout,
    PayoutAccount, Slip, Withdraw, WithdrawStatus,
};
