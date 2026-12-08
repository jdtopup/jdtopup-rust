# jdtopup-rust

Official Rust client for the **JDTopup Gateway API v1**. Use it to create deposits, withdrawals and Hosted Pay Page checkouts, upload slips, check status, and verify webhooks. Every request is signed with HMAC-SHA256 and a nonce. Amounts are in satang.

[![crates.io](https://img.shields.io/crates/v/jdtopup.svg)](https://crates.io/crates/jdtopup) [![docs.rs](https://img.shields.io/docsrs/jdtopup)](https://docs.rs/jdtopup)

Full API reference, in Thai and English: <https://api.jdtopup.com/docs>

## How JDTopup works

1. Your server opens a deposit. JDTopup answers with the bank account the customer must transfer to.
2. The customer transfers the money and uploads the slip.
3. Your staff approve the slip in the JDTopup app.
4. JDTopup sends a webhook to your server, and you credit the customer.

Withdrawals work the same way in the other direction. Your staff transfer the money and approve it, and the webhook tells you the result.

JDTopup does not keep customer balances: your website does.

## Install

```toml
[dependencies]
jdtopup = "0.1"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

Requires Rust 1.85 or newer.

| Feature | Default | What it adds |
| --- | :-: | --- |
| `client` | ✓ | `jdtopup::Client`, the async API client (built on `reqwest`) |
| `rustls` | ✓ | TLS for the client through rustls |
| `native-tls` | | TLS for the client through the platform's TLS (OpenSSL, Schannel, Security.framework) instead of rustls |
| `http` | | `webhook::verify_http`, which takes an `http::HeaderMap` (works with axum, hyper and warp) |

If a service only receives webhooks, it can turn the client off: `default-features = false`.

## Credentials

The organization owner creates an API key in the JDTopup app: **user-app → API key**.

- The **secret** is shown only once.
- Keep the secret on your server, for example in an environment variable.
- Never send the secret to a browser or a mobile app.

```rust
let jd = jdtopup::Client::new(std::env::var("JD_KEY")?, std::env::var("JD_SECRET")?);

// The first call to make: it checks the key, the secret and your clock.
let info = jd.account_info().await?;
println!("{} ({})", info.name, info.timezone);
```

The server's clock and yours must be within 5 minutes of each other. If they are not, every call fails with `InvalidSignature`. Keep NTP on.

## Deposits

```rust
use jdtopup::{CreateDeposit, ErrorCode};

// Your order ORD-1001: customer C1001 deposits 1,500.00 baht (150000 satang).
let deposit = jd
    .create_deposit(&CreateDeposit::new("C1001", "ORD-1001", 150_000))
    .await?;

let to = &deposit.pay_to;
println!("Transfer to {} {} ({})", to.bank_name, to.account_number, to.account_name);
if let Some(qr) = &to.promptpay_payload {
    // Draw `qr` as a QR code: scanning it pays the exact amount by PromptPay.
}

// Upload the customer's slip (JPEG, PNG or WebP, at most 8 MB).
match jd.upload_slip("ORD-1001", std::fs::read("slip.jpg")?).await {
    Ok(slip) => println!("slip {} received", slip.uid),
    Err(e) if e.code() == Some(ErrorCode::DuplicateSlip) => println!("this slip was used before"),
    Err(e) => return Err(e.into()),
}
```

**The order id makes a call safe to repeat.** If a call times out, send it again with the same order id: you get the same deposit back. The same order id with a different amount fails with `DuplicateOrder`.

The other deposit calls:

| Call | What it does |
| --- | --- |
| `deposit_status` | The current state of a deposit |
| `cancel_deposit` | Cancels a deposit that has no slip yet |
| `upload_late_slip` | For a deposit that expired before the customer sent the slip. It opens a new deposit, `<order>~<n>`. |
| `list_deposits` | Your deposits, by customer, status and date |

## Withdrawals

```rust
use jdtopup::{CreateWithdraw, NewClientBankAccount, Payout};

// Register the customer's account once. Use the holder's name exactly as
// the bank shows it: automatic deposit approval compares it with the
// sender's name on the slip.
jd.upsert_client("C1001", Some("Somchai Jaidee")).await?;
let account = jd
    .add_client_bank_account(&NewClientBankAccount::new("C1001", "kbank", "1234567890", "นาย สมชาย ใจดี"))
    .await?;

// Take 500.00 baht from the customer's balance on your side, then:
let w = jd
    .create_withdraw(&CreateWithdraw::new("C1001", "WD-2001", 50_000, Payout::Saved(account.uid)))
    .await?;
```

Give the amount back to the customer if the withdrawal ends `rejected` or `cancelled`.

## Hosted Pay Page

If you would rather not build the payment pages yourself, send the customer to JDTopup's page:

```rust
use jdtopup::{CreateCheckout, Language};

let checkout = jd
    .create_checkout(
        &CreateCheckout::deposit("C1001", "ORD-1002", 150_000, "https://shop.example/orders/1002")
            .language(Language::English),
    )
    .await?;
// Redirect the customer to checkout.checkout_url.
```

The host of the return URL must be in the organization's return hosts (`account_info().return_hosts`). The owner sets them in user-app.

`create_history_link` gives a 30-minute link to a page with the customer's deposits and withdrawals.

## Webhooks

When a deposit or withdrawal reaches a final status, JDTopup POSTs an event to your webhook URL. The owner sets the URL in user-app, and can send a test event from there.

```rust
use jdtopup::webhook::{self, EventData};
use jdtopup::DepositStatus;

// `body` must be the raw request body, as bytes.
let event = match webhook::verify_http(&secret, &headers, &body) {
    Ok(event) => event,
    Err(_) => return StatusCode::UNAUTHORIZED,
};
// In one database transaction:
// - skip the event if you handled event.delivery_id before;
// - otherwise record event.delivery_id and apply the event.
if let EventData::Deposit(d) = &event.data {
    if d.status == DepositStatus::Approved {
        // A deposit opened by a late slip belongs to the expired order.
        let order = d.late_of_order_ref.as_deref().unwrap_or(&d.order_ref);
        // Credit d.amount_confirmed satang to d.client_ref for `order`.
    }
}
StatusCode::OK
```

Two rules for the receiver:

- **Answer 2xx only after you have handled the event.** Any other answer is retried for about 32 hours.
- **Expect the same event more than once.** Use `delivery_id` so it is applied only once.

See [`examples/webhook_axum.rs`](examples/webhook_axum.rs) for a complete receiver.

## Errors

When the API refuses a request, the call returns `Error::Api`. Its `code` field is the API's error code:

| Code | Meaning |
| --- | --- |
| `DuplicateOrder` | The order id was used with different details |
| `DuplicateSlip` | This slip, or the same transfer, was used before |
| `InvalidStatus` | The transaction's status does not allow this |
| `LimitExceeded` | An amount or daily limit refused it |
| `ClientBlocked` | Staff blocked this customer |
| `DataNotFound` | No such order, customer or account |
| `InvalidSignature` | Wrong key or secret, or your clock is off |
| `TooManyRequests` | Too many requests: wait for `retry_after` |

`Error::Http` means the request did not reach JDTopup, or its answer did not arrive. Calls that carry an order id are safe to repeat.

## Examples

```sh
JD_KEY=jdk_... JD_SECRET=jds_... cargo run --example deposit -- slip.jpg
JD_SECRET=jds_... cargo run --example webhook_axum --features http
```

`JD_BASE_URL` points the deposit example at a test server.

## Tests

```sh
cargo test
```

`tests/live.rs` calls every endpoint of a real test server. It is skipped unless you set `JD_LIVE_BASE_URL`, `JD_KEY` and `JD_SECRET`. Never point it at production: it opens real transactions.

## License

MIT
