//! A webhook receiver with axum.
//!
//! ```sh
//! JD_SECRET=jds_... cargo run --example webhook_axum --features http
//! ```
//! Then set `https://<your host>/jdtopup/webhook` as the webhook URL in
//! user-app (Organization settings) and press "Send test event".

use axum::{Router, body::Bytes, extract::State, http::HeaderMap, http::StatusCode, routing::post};
use jdtopup::{
    DepositStatus, WithdrawStatus,
    webhook::{self, EventData},
};

#[derive(Clone)]
struct AppState {
    secret: String,
}

async fn receive(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> StatusCode {
    // The signature is over the raw body: take it as bytes.
    let event = match webhook::verify_http(&state.secret, &headers, &body) {
        Ok(event) => event,
        Err(e) => {
            eprintln!("refused: {e}");
            return StatusCode::UNAUTHORIZED;
        }
    };
    // In one database transaction: skip event.delivery_id if you handled
    // it before, otherwise record it and apply the event.
    match &event.data {
        EventData::Deposit(d) if d.status == DepositStatus::Approved => {
            // A late slip's deposit belongs to the expired order.
            let order = d.late_of_order_ref.as_deref().unwrap_or(&d.order_ref);
            println!(
                "credit {} satang to {} for {order}",
                d.amount_confirmed, d.client_ref
            );
        }
        EventData::Withdraw(w)
            if matches!(
                w.status,
                WithdrawStatus::Rejected | WithdrawStatus::Cancelled
            ) =>
        {
            println!(
                "give {} satang back to {} ({})",
                w.amount, w.client_ref, w.order_ref
            );
        }
        EventData::Test(t) => println!("test event from {}: {}", t.domain_code, t.message),
        _ => println!("{} {}", event.name, event.delivery_id),
    }
    StatusCode::OK
}

#[tokio::main]
async fn main() {
    let state = AppState {
        secret: std::env::var("JD_SECRET").expect("set JD_SECRET"),
    };
    let app = Router::new()
        .route("/jdtopup/webhook", post(receive))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000")
        .await
        .unwrap();
    println!("listening on http://127.0.0.1:3000/jdtopup/webhook");
    axum::serve(listener, app).await.unwrap();
}
