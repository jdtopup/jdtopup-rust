//! Calls a real JDTopup test server. Skipped unless these are set:
//!
//! ```sh
//! JD_LIVE_BASE_URL=http://127.0.0.1:18081 JD_KEY=jdk_... JD_SECRET=jds_... \
//!   cargo test --test live -- --nocapture
//! ```
//!
//! The organization needs an active receiving account, a deposit minimum
//! of at most 1,000.00 baht and `shop.example` among its return hosts.
//! Never point it at production: it opens real transactions.

#![cfg(feature = "client")]

use jdtopup::{
    Client, CreateCheckout, CreateDeposit, CreateHistoryLink, CreateWithdraw, DepositStatus,
    ErrorCode, Kind, Language, ListQuery, NewClientBankAccount, Payout, WithdrawStatus,
};

fn client() -> Option<Client> {
    let base = std::env::var("JD_LIVE_BASE_URL").ok()?;
    let key = std::env::var("JD_KEY").ok()?;
    let secret = std::env::var("JD_SECRET").ok()?;
    Some(Client::builder(key, secret).base_url(base).build().unwrap())
}

const SLIP_A: &[u8] = include_bytes!("fixtures/slip-a.png");
const SLIP_B: &[u8] = include_bytes!("fixtures/slip-b.png");

#[tokio::test]
async fn every_endpoint_against_a_test_server() {
    let Some(jd) = client() else {
        eprintln!("JD_LIVE_BASE_URL, JD_KEY and JD_SECRET are not set: skipped");
        return;
    };
    // A run id keeps order ids new on every run.
    let run = format!(
        "{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    );
    let client_ref = format!("RS-{run}");

    // account/info, bank/list
    let info = jd.account_info().await.unwrap();
    assert!(!info.code.is_empty());
    assert!((info.server_time - jdtopup_now()).abs() < 300);
    let banks = jd.banks().await.unwrap();
    assert!(banks.iter().any(|b| b.code == "kbank"));

    // client/upsert, client/bank_account, client/bank_account/list
    let c = jd
        .upsert_client(&client_ref, Some("Rust Test"))
        .await
        .unwrap();
    assert_eq!(c.client_ref, client_ref);
    assert_eq!(c.name, "Rust Test");
    let acc = jd
        .add_client_bank_account(&NewClientBankAccount::new(
            &client_ref,
            "kbank",
            "123-4-56789-0",
            "นาย ทดสอบ รัสต์",
        ))
        .await
        .unwrap();
    assert!(
        acc.number_masked.ends_with("7890-x") || acc.number_masked.contains("789"),
        "{}",
        acc.number_masked
    );
    let accounts = jd.client_bank_accounts(&client_ref).await.unwrap();
    assert_eq!(accounts.accounts.len(), 1);
    assert_eq!(accounts.accounts[0].uid, acc.uid);

    // deposit/create is idempotent; different details are refused.
    let order = format!("RSD-{run}");
    let req = CreateDeposit::new(&client_ref, &order, 150_000);
    let d = jd.create_deposit(&req).await.unwrap();
    assert_eq!(d.status, DepositStatus::Pending);
    assert_eq!(d.amount, 150_000);
    assert!(!d.pay_to.account_number.is_empty());
    assert!(
        d.pay_to.promptpay_payload.is_some(),
        "the test account has PromptPay"
    );
    let again = jd.create_deposit(&req).await.unwrap();
    assert_eq!(again.uid, d.uid);
    let err = jd
        .create_deposit(&CreateDeposit::new(&client_ref, &order, 150_001))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Some(ErrorCode::DuplicateOrder), "{err}");

    // Below the minimum.
    let err = jd
        .create_deposit(&CreateDeposit::new(&client_ref, format!("RSL-{run}"), 1))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Some(ErrorCode::LimitExceeded), "{err}");

    // deposit/slip (multipart), then a second slip is refused.
    let slip = jd.upload_slip(&order, SLIP_A).await;
    let slip = match slip {
        Ok(s) => s,
        // The fixture was used by an earlier run on this database.
        Err(e) if e.code() == Some(ErrorCode::DuplicateSlip) => {
            jd.upload_slip(&order, unique_png(&run)).await.unwrap()
        }
        Err(e) => panic!("{e}"),
    };
    assert_eq!(slip.order_ref, order);
    assert_eq!(slip.deposit_uid, d.uid);
    assert!(slip.width > 0 && slip.height > 0);
    let err = jd.upload_slip(&order, SLIP_B).await.unwrap_err();
    assert_eq!(err.code(), Some(ErrorCode::InvalidStatus), "{err}");
    let status = jd.deposit_status(&order).await.unwrap();
    assert!(status.is_slip_uploaded);

    // A cancelled deposit; cancelling again answers the same.
    let order2 = format!("RSC-{run}");
    jd.create_deposit(&CreateDeposit::new(&client_ref, &order2, 20_000))
        .await
        .unwrap();
    let cancelled = jd
        .cancel_deposit(&order2, Some("customer gave up"))
        .await
        .unwrap();
    assert_eq!(cancelled.status, DepositStatus::Cancelled);
    assert_eq!(cancelled.reason, "customer gave up");
    assert!(cancelled.status.is_final());
    jd.cancel_deposit(&order2, None).await.unwrap();
    // The slip's deposit cannot be cancelled.
    let err = jd.cancel_deposit(&order, None).await.unwrap_err();
    assert_eq!(err.code(), Some(ErrorCode::InvalidStatus), "{err}");

    // late_slip on a deposit that is not expired.
    let err = jd.upload_late_slip(&order2, SLIP_B).await.unwrap_err();
    assert_eq!(err.code(), Some(ErrorCode::InvalidStatus), "{err}");

    // Unknown order.
    let err = jd.deposit_status("RS-NOPE").await.unwrap_err();
    assert_eq!(err.code(), Some(ErrorCode::DataNotFound), "{err}");

    // withdraw/create to a saved account and to a new one; cancel one.
    let w_order = format!("RSW-{run}");
    let w = jd
        .create_withdraw(&CreateWithdraw::new(
            &client_ref,
            &w_order,
            50_000,
            Payout::Saved(acc.uid.clone()),
        ))
        .await
        .unwrap();
    assert_eq!(w.status, WithdrawStatus::Pending);
    assert_eq!(w.payout.bank_code, "kbank");
    let w2_order = format!("RSW2-{run}");
    let w2 = jd
        .create_withdraw(&CreateWithdraw::new(
            &client_ref,
            &w2_order,
            30_000,
            Payout::New {
                bank_code: "scb".into(),
                number: "9876543210".into(),
                name: "Rust Test".into(),
            },
        ))
        .await
        .unwrap();
    assert_eq!(w2.payout.bank_code, "scb");
    let wc = jd
        .cancel_withdraw(&w2_order, Some("changed mind"))
        .await
        .unwrap();
    assert_eq!(wc.status, WithdrawStatus::Cancelled);
    assert_eq!(jd.withdraw_status(&w_order).await.unwrap().uid, w.uid);
    assert_eq!(
        jd.client_bank_accounts(&client_ref)
            .await
            .unwrap()
            .accounts
            .len(),
        2
    );

    // transaction/list with a filter and pages of one.
    let page = jd
        .list_deposits(&ListQuery::new().client_ref(&client_ref).limit(1))
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].order_ref, order2, "newest first");
    let cursor = page.next_cursor.expect("a second page");
    let page2 = jd
        .list_deposits(
            &ListQuery::new()
                .client_ref(&client_ref)
                .limit(1)
                .cursor(cursor),
        )
        .await
        .unwrap();
    assert_eq!(page2.items[0].order_ref, order);
    assert!(page2.next_cursor.is_none());
    let cancelled_only = jd
        .list_withdraws(
            &ListQuery::new()
                .client_ref(&client_ref)
                .status(WithdrawStatus::Cancelled),
        )
        .await
        .unwrap();
    assert_eq!(cancelled_only.items.len(), 1);
    assert_eq!(cancelled_only.items[0].order_ref, w2_order);
    let err = jd
        .list_deposits(&ListQuery::new().status("nope"))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Some(ErrorCode::InvalidInput), "{err}");

    // checkout/create (deposit and withdraw), history/create.
    let co = jd
        .create_checkout(
            &CreateCheckout::deposit(
                &client_ref,
                format!("RSH-{run}"),
                30_000,
                "https://shop.example/back",
            )
            .language(Language::English),
        )
        .await
        .unwrap();
    assert_eq!(co.kind, Kind::Deposit);
    assert!(co.checkout_url.contains("/pay/"), "{}", co.checkout_url);
    assert!(co.target_uid.is_some());
    let cw = jd
        .create_checkout(&CreateCheckout::withdraw(
            &client_ref,
            format!("RSHW-{run}"),
            30_000,
            "https://shop.example/back",
        ))
        .await
        .unwrap();
    assert_eq!(cw.target_uid, None, "made when the customer confirms");
    let err = jd
        .create_checkout(&CreateCheckout::deposit(
            &client_ref,
            format!("RSHX-{run}"),
            30_000,
            "https://evil.example/",
        ))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Some(ErrorCode::InvalidInput), "{err}");
    let h = jd
        .create_history_link(&CreateHistoryLink::new(
            &client_ref,
            "https://shop.example/account",
        ))
        .await
        .unwrap();
    assert!(h.url.contains("/pay/history/"), "{}", h.url);

    // A wrong secret.
    let bad = Client::builder(std::env::var("JD_KEY").unwrap(), "wrong")
        .base_url(jd.base_url())
        .build()
        .unwrap();
    let err = bad.account_info().await.unwrap_err();
    assert_eq!(err.code(), Some(ErrorCode::InvalidSignature), "{err}");
}

fn jdtopup_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

/// SLIP_A with a different last byte of image data is a different file but
/// may not decode; use SLIP_B's pixels with the run id in a text chunk.
fn unique_png(run: &str) -> Vec<u8> {
    let iend = SLIP_B.len() - 12;
    let mut out = SLIP_B[..iend].to_vec();
    let mut chunk = b"tEXt".to_vec();
    chunk.extend_from_slice(format!("run\0{run}").as_bytes());
    out.extend_from_slice(&((chunk.len() - 4) as u32).to_be_bytes());
    out.extend_from_slice(&chunk);
    out.extend_from_slice(&crc32(&chunk).to_be_bytes());
    out.extend_from_slice(&SLIP_B[iend..]);
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
