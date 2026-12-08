//! The async Gateway API client.

use std::time::Duration;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    error::{ApiError, Error, ErrorCode, Result},
    requests::{
        CreateCheckout, CreateDeposit, CreateHistoryLink, CreateWithdraw, ListQuery,
        NewClientBankAccount,
    },
    signature,
    types::{
        AccountInfo, Bank, BankList, Checkout, ClientBankAccount, ClientBankAccounts, ClientInfo,
        Deposit, HistoryLink, LateSlip, Page, Slip, Withdraw,
    },
};

/// The production API.
pub const DEFAULT_BASE_URL: &str = "https://api.jdtopup.com";

const USER_AGENT: &str = concat!("jdtopup-rust/", env!("CARGO_PKG_VERSION"));

/// A Gateway API client for one organization's API key.
///
/// Make one and share it (it is cheap to clone): it keeps connections open
/// between calls. Every call is signed with a new timestamp and nonce.
///
/// ```no_run
/// # async fn run() -> jdtopup::Result<()> {
/// let jd = jdtopup::Client::new("jdk_...", "jds_...");
/// let deposit = jd
///     .create_deposit(&jdtopup::CreateDeposit::new("C1001", "ORD-1001", 150_000))
///     .await?;
/// println!("transfer to {}", deposit.pay_to.account_number);
/// # Ok(()) }
/// ```
///
/// Keep the API secret on your server: never send it to a browser or app.
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base_url: String,
    api_key: String,
    api_secret: String,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key)
            .field("api_secret", &"…")
            .finish()
    }
}

/// Settings of a [Client] ([Client::builder]).
#[derive(Debug)]
pub struct ClientBuilder {
    base_url: String,
    api_key: String,
    api_secret: String,
    timeout: Duration,
    http: Option<reqwest::Client>,
}

impl ClientBuilder {
    /// Another API host, e.g. a test server (default [DEFAULT_BASE_URL]).
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into();
        self
    }

    /// How long a call may take (default 30 seconds; slip uploads need
    /// time on slow links).
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Use your own `reqwest::Client` (proxy, TLS settings…). [Self::timeout]
    /// is then ignored: set it on your client.
    pub fn http_client(mut self, http: reqwest::Client) -> Self {
        self.http = Some(http);
        self
    }

    /// The client.
    pub fn build(self) -> Result<Client> {
        let http = match self.http {
            Some(http) => http,
            None => reqwest::Client::builder()
                .timeout(self.timeout)
                .user_agent(USER_AGENT)
                .build()?,
        };
        Ok(Client {
            http,
            base_url: self.base_url.trim_end_matches('/').to_string(),
            api_key: self.api_key.trim().to_string(),
            api_secret: self.api_secret.trim().to_string(),
        })
    }
}

/// The JSON envelope every endpoint answers with.
#[derive(Deserialize)]
struct Envelope {
    int_status: i64,
    #[serde(default)]
    txt_error_name: Option<String>,
    #[serde(default)]
    int_error_code: Option<i64>,
    #[serde(default)]
    txt_message: Option<String>,
    #[serde(default)]
    jso_data: Option<serde_json::Value>,
}

#[derive(Serialize)]
struct ClientRef<'a> {
    txt_client_ref: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    txt_name: Option<&'a str>,
}

#[derive(Serialize)]
struct OrderRef<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    txt_kind: Option<&'a str>,
    txt_order_ref: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    txt_reason: Option<&'a str>,
}

#[derive(Serialize)]
struct KindQuery<'a> {
    txt_kind: &'a str,
    #[serde(flatten)]
    query: &'a ListQuery,
}

impl Client {
    /// A client for the production API with the organization's API key and
    /// secret (owner → user-app → API key).
    ///
    /// # Panics
    ///
    /// When the HTTP client cannot be made (no TLS backend). Use
    /// [Client::builder] to get an error instead.
    pub fn new(api_key: impl Into<String>, api_secret: impl Into<String>) -> Self {
        Self::builder(api_key, api_secret)
            .build()
            .expect("the HTTP client can be made")
    }

    /// A client with other settings.
    pub fn builder(api_key: impl Into<String>, api_secret: impl Into<String>) -> ClientBuilder {
        ClientBuilder {
            base_url: DEFAULT_BASE_URL.to_string(),
            api_key: api_key.into(),
            api_secret: api_secret.into(),
            timeout: Duration::from_secs(30),
            http: None,
        }
    }

    /// The API host this client calls.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    // ---------------------------------------------------------------- account

    /// `account/info`: the organization of the API key, its time zone and
    /// limits, and the server's clock. A good first call to check the key,
    /// the secret and your clock.
    pub async fn account_info(&self) -> Result<AccountInfo> {
        self.call("account/info", &serde_json::json!({})).await
    }

    /// `bank/list`: banks a customer's account can be at.
    pub async fn banks(&self) -> Result<Vec<Bank>> {
        let list: BankList = self.call("bank/list", &serde_json::json!({})).await?;
        Ok(list.jsa_list)
    }

    // ---------------------------------------------------------------- clients

    /// `client/upsert`: creates the customer `client_ref` or renames it
    /// (`None` keeps the stored name).
    pub async fn upsert_client(&self, client_ref: &str, name: Option<&str>) -> Result<ClientInfo> {
        let body = ClientRef {
            txt_client_ref: client_ref,
            txt_name: name,
        };
        self.call("client/upsert", &body).await
    }

    /// `client/bank_account`: registers an account of the customer. It
    /// receives withdrawals, and its holder name is what automatic deposit
    /// approval compares with the sender on a slip. The customer must exist
    /// ([Client::upsert_client]); the same bank and number again returns
    /// the saved account.
    pub async fn add_client_bank_account(
        &self,
        account: &NewClientBankAccount,
    ) -> Result<ClientBankAccount> {
        self.call("client/bank_account", account).await
    }

    /// `client/bank_account/list`: the customer's saved accounts.
    pub async fn client_bank_accounts(&self, client_ref: &str) -> Result<ClientBankAccounts> {
        let body = ClientRef {
            txt_client_ref: client_ref,
            txt_name: None,
        };
        self.call("client/bank_account/list", &body).await
    }

    // --------------------------------------------------------------- deposits

    /// `deposit/create`: opens a deposit and returns the account the
    /// customer must transfer to ([Deposit::pay_to]). The same order id
    /// with the same details returns the same deposit; different details →
    /// [ErrorCode::DuplicateOrder].
    pub async fn create_deposit(&self, deposit: &CreateDeposit) -> Result<Deposit> {
        self.call("deposit/create", deposit).await
    }

    /// `deposit/slip`: uploads the transfer slip (JPEG, PNG or WebP, at
    /// most 8 MB) of a pending deposit. A slip used before →
    /// [ErrorCode::DuplicateSlip]; expired or already has a slip →
    /// [ErrorCode::InvalidStatus].
    pub async fn upload_slip(&self, order_ref: &str, image: impl AsRef<[u8]>) -> Result<Slip> {
        self.upload("deposit/slip", order_ref, image.as_ref()).await
    }

    /// `deposit/late_slip`: the slip of a deposit that expired before the
    /// customer sent it. Opens a new pending deposit (`<order>~<n>`) for the
    /// same customer, account and amount; when it is approved, credit the
    /// original order ([Deposit::late_of_order_ref]).
    pub async fn upload_late_slip(
        &self,
        order_ref: &str,
        image: impl AsRef<[u8]>,
    ) -> Result<LateSlip> {
        self.upload("deposit/late_slip", order_ref, image.as_ref())
            .await
    }

    /// `deposit/cancel`: cancels a deposit still waiting for its slip
    /// (`reason` at most 200 characters, shown to staff). Has a slip or not
    /// pending → [ErrorCode::InvalidStatus]; cancelling again returns the
    /// cancelled deposit.
    pub async fn cancel_deposit(&self, order_ref: &str, reason: Option<&str>) -> Result<Deposit> {
        let body = OrderRef {
            txt_kind: None,
            txt_order_ref: order_ref,
            txt_reason: reason,
        };
        self.call("deposit/cancel", &body).await
    }

    /// `transaction/status` of a deposit by your order id (or a late-slip
    /// deposit's `<order>~<n>`).
    pub async fn deposit_status(&self, order_ref: &str) -> Result<Deposit> {
        let body = OrderRef {
            txt_kind: Some("deposit"),
            txt_order_ref: order_ref,
            txt_reason: None,
        };
        self.call("transaction/status", &body).await
    }

    /// `transaction/list` of deposits, newest first.
    pub async fn list_deposits(&self, query: &ListQuery) -> Result<Page<Deposit>> {
        let body = KindQuery {
            txt_kind: "deposit",
            query,
        };
        self.call("transaction/list", &body).await
    }

    // ------------------------------------------------------------ withdrawals

    /// `withdraw/create`: opens a withdrawal. Take the amount from the
    /// customer's balance now, and give it back if it ends `rejected` or
    /// `cancelled`.
    pub async fn create_withdraw(&self, withdraw: &CreateWithdraw) -> Result<Withdraw> {
        self.call("withdraw/create", withdraw).await
    }

    /// `withdraw/cancel`: cancels a withdrawal no staff member has taken yet.
    /// Taken already → [ErrorCode::InvalidStatus].
    pub async fn cancel_withdraw(&self, order_ref: &str, reason: Option<&str>) -> Result<Withdraw> {
        let body = OrderRef {
            txt_kind: None,
            txt_order_ref: order_ref,
            txt_reason: reason,
        };
        self.call("withdraw/cancel", &body).await
    }

    /// `transaction/status` of a withdrawal by your order id.
    pub async fn withdraw_status(&self, order_ref: &str) -> Result<Withdraw> {
        let body = OrderRef {
            txt_kind: Some("withdraw"),
            txt_order_ref: order_ref,
            txt_reason: None,
        };
        self.call("transaction/status", &body).await
    }

    /// `transaction/list` of withdrawals, newest first.
    pub async fn list_withdraws(&self, query: &ListQuery) -> Result<Page<Withdraw>> {
        let body = KindQuery {
            txt_kind: "withdraw",
            query,
        };
        self.call("transaction/list", &body).await
    }

    // ----------------------------------------------------------- hosted pages

    /// `checkout/create`: a Hosted Pay Page link for one deposit or
    /// withdrawal. Redirect the customer to [Checkout::checkout_url]. The same
    /// kind and order id return the same link.
    pub async fn create_checkout(&self, checkout: &CreateCheckout) -> Result<Checkout> {
        self.call("checkout/create", checkout).await
    }

    /// `history/create`: a 30-minute link to the customer's history page.
    /// Each call makes a new link.
    pub async fn create_history_link(&self, link: &CreateHistoryLink) -> Result<HistoryLink> {
        self.call("history/create", link).await
    }

    // ------------------------------------------------------------------ wire

    async fn call<B: Serialize + ?Sized, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T> {
        let body = serde_json::to_vec(body).expect("request bodies serialize");
        self.send(path, body, "application/json").await
    }

    async fn upload<T: DeserializeOwned>(
        &self,
        path: &str,
        order_ref: &str,
        image: &[u8],
    ) -> Result<T> {
        let boundary = format!("jdtopup-{}", signature::new_nonce());
        let mut body = Vec::with_capacity(image.len() + 512);
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"txt_order_ref\"\r\n\r\n{order_ref}\r\n\
                 --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"slip\"\r\n\
                 Content-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(image);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let content_type = format!("multipart/form-data; boundary={boundary}");
        self.send(path, body, &content_type).await
    }

    async fn send<T: DeserializeOwned>(
        &self,
        path: &str,
        body: Vec<u8>,
        content_type: &str,
    ) -> Result<T> {
        let timestamp = signature::now();
        let nonce = signature::new_nonce();
        let sig = signature::sign(&self.api_secret, timestamp, &nonce, &body);
        let response = self
            .http
            .post(format!("{}/gateway/v1/{path}", self.base_url))
            .header("content-type", content_type)
            .header(signature::HEADER_KEY, &self.api_key)
            .header(signature::HEADER_TIMESTAMP, timestamp.to_string())
            .header(signature::HEADER_NONCE, &nonce)
            .header(signature::HEADER_SIGNATURE, sig)
            .body(body)
            .send()
            .await?;
        let status = response.status().as_u16();
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse().ok())
            .map(Duration::from_secs);
        let bytes = response.bytes().await?;
        decode(status, retry_after, &bytes)
    }
}

/// Reads an answer: the envelope's data, or the refusal.
pub(crate) fn decode<T: DeserializeOwned>(
    status: u16,
    retry_after: Option<Duration>,
    bytes: &[u8],
) -> Result<T> {
    let unexpected = || Error::UnexpectedResponse {
        status,
        body: String::from_utf8_lossy(&bytes[..bytes.len().min(300)]).into_owned(),
    };
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(|_| unexpected())?;
    if envelope.int_status != 1 {
        let code = envelope.int_error_code.unwrap_or(1);
        return Err(Error::Api(ApiError {
            code: ErrorCode::from(code),
            name: envelope.txt_error_name.unwrap_or_default(),
            message: envelope.txt_message.unwrap_or_default(),
            http_status: status,
            retry_after,
        }));
    }
    serde_json::from_value(envelope.jso_data.unwrap_or(serde_json::Value::Null))
        .map_err(|_| unexpected())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_refusal() {
        let body = br#"{"int_status":0,"txt_error_name":"TooManyRequests","int_error_code":208,"txt_message":"Wait."}"#;
        let err = decode::<AccountInfo>(429, Some(Duration::from_secs(12)), body).unwrap_err();
        let Error::Api(e) = err else { panic!("{err}") };
        assert_eq!(e.code, ErrorCode::TooManyRequests);
        assert_eq!(e.name, "TooManyRequests");
        assert_eq!(e.http_status, 429);
        assert_eq!(e.retry_after, Some(Duration::from_secs(12)));
    }

    #[test]
    fn a_page_that_is_not_the_api_is_unexpected() {
        let err = decode::<AccountInfo>(502, None, b"<html>Bad gateway</html>").unwrap_err();
        assert!(
            matches!(err, Error::UnexpectedResponse { status: 502, .. }),
            "{err}"
        );
    }

    #[test]
    fn debug_hides_the_secret() {
        let c = Client::new("jdk_key", "jds_very_secret");
        assert!(!format!("{c:?}").contains("very_secret"));
    }
}
