//! Opens a deposit, uploads its slip and prints its status.
//!
//! ```sh
//! JD_KEY=jdk_... JD_SECRET=jds_... cargo run --example deposit -- slip.jpg
//! ```
//! `JD_BASE_URL` points it at another server (default the production API).

use jdtopup::{Client, CreateDeposit, ErrorCode};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut builder = Client::builder(std::env::var("JD_KEY")?, std::env::var("JD_SECRET")?);
    if let Ok(url) = std::env::var("JD_BASE_URL") {
        builder = builder.base_url(url);
    }
    let jd = builder.build()?;

    let info = jd.account_info().await?;
    println!(
        "Organization {} ({}), time zone {}",
        info.name, info.code, info.timezone
    );

    // Your order id: the same id again returns the same deposit, so a call
    // that timed out is safe to repeat.
    let order = format!("EXAMPLE-{}", std::process::id());
    let deposit = jd
        .create_deposit(&CreateDeposit::new("C1001", &order, 150_000).client_name("Example"))
        .await?;
    let to = &deposit.pay_to;
    println!(
        "Deposit {order}: transfer {} satang to {} {} ({}) before {}",
        deposit.amount, to.bank_name, to.account_number, to.account_name, deposit.expire_at
    );

    if let Some(path) = std::env::args().nth(1) {
        match jd.upload_slip(&order, std::fs::read(path)?).await {
            Ok(slip) => println!("Slip {} uploaded, QR ref {:?}", slip.uid, slip.slip_ref),
            Err(e) if e.code() == Some(ErrorCode::DuplicateSlip) => {
                println!("This slip was used before.")
            }
            Err(e) => return Err(e.into()),
        }
    }

    let now = jd.deposit_status(&order).await?;
    println!("Status: {}", now.status);
    Ok(())
}
