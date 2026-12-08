//! Errors of [Client](crate::Client).

use std::time::Duration;

macro_rules! error_codes {
    ($($(#[$meta:meta])* $name:ident = $code:literal,)+) => {
        /// `int_error_code` of a refused request. The API docs list what
        /// each one means for each endpoint.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum ErrorCode {
            $($(#[$meta])* $name,)+
            /// A code this version of the crate does not know yet.
            Other(i64),
        }

        impl ErrorCode {
            /// The number the API sends.
            pub fn code(self) -> i64 {
                match self {
                    $(ErrorCode::$name => $code,)+
                    ErrorCode::Other(n) => n,
                }
            }
        }

        impl From<i64> for ErrorCode {
            fn from(n: i64) -> Self {
                match n {
                    $($code => ErrorCode::$name,)+
                    n => ErrorCode::Other(n),
                }
            }
        }
    };
}

error_codes! {
    /// 1: something unexpected failed on the server.
    UnknownError = 1,
    /// 2: the system is under maintenance; try again later.
    SystemMaintenance = 2,
    /// 101: no such order, customer or account in your organization.
    DataNotFound = 101,
    /// 102: a field has a wrong value; the message says which.
    InvalidInput = 102,
    /// 103: a required field is missing.
    MissingField = 103,
    /// 105: the order id was used before with different details.
    DuplicateOrder = 105,
    /// 106: this slip (the same file or the same transfer) was used before.
    DuplicateSlip = 106,
    /// 107: the file is too large (slips: at most 8 MB).
    FileTooLarge = 107,
    /// 108: the file is not a JPEG, PNG or WebP image.
    UnsupportedFileType = 108,
    /// 206: the organization is suspended.
    DomainSuspended = 206,
    /// 207: wrong API key or secret, a clock more than 5 minutes off, or a
    /// bad signature.
    InvalidSignature = 207,
    /// 208: too many requests; wait [ApiError::retry_after].
    TooManyRequests = 208,
    /// 209: the nonce was used before. [Client](crate::Client) makes a new
    /// one for every request, so this means the same request was replayed.
    ReplayedRequest = 209,
    /// 502: a database error on the server; safe to retry.
    DatabaseQueryError = 502,
    /// 503: a processing error on the server.
    ServerProcessingError = 503,
    /// 505: the body is not valid JSON.
    JsonParseError = 505,
    /// 902: the transaction's status does not allow this (e.g. a second
    /// slip, or cancelling a deposit that has a slip).
    InvalidStatus = 902,
    /// 903: an amount or daily limit refused it.
    LimitExceeded = 903,
    /// 904: staff blocked this customer.
    ClientBlocked = 904,
}

/// A request the API refused (`int_status` 0).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ApiError {
    /// `int_error_code`
    pub code: ErrorCode,
    /// `txt_error_name`, e.g. `DuplicateOrder`.
    pub name: String,
    /// `txt_message`: what was wrong, in English.
    pub message: String,
    /// The HTTP status (most refusals are 200; rate limits are 429).
    pub http_status: u16,
    /// How long to wait before trying again (`Retry-After`, with
    /// [ErrorCode::TooManyRequests]).
    pub retry_after: Option<Duration>,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({}): {}", self.name, self.code.code(), self.message)
    }
}

impl std::error::Error for ApiError {}

/// Why a [Client](crate::Client) call failed.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The API refused the request.
    Api(ApiError),
    /// The request did not reach the API or its answer did not arrive
    /// (DNS, TLS, timeout…). The request may or may not have been done:
    /// calls with an order id are safe to repeat.
    #[cfg(feature = "client")]
    Http(reqwest::Error),
    /// The answer was not the API's JSON (e.g. a proxy's error page).
    UnexpectedResponse {
        /// HTTP status.
        status: u16,
        /// The start of the body.
        body: String,
    },
}

impl Error {
    /// The API's error code, if the API refused the request.
    pub fn code(&self) -> Option<ErrorCode> {
        match self {
            Error::Api(e) => Some(e.code),
            _ => None,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Api(e) => write!(f, "JDTopup refused the request: {e}"),
            #[cfg(feature = "client")]
            Error::Http(e) => write!(f, "cannot reach JDTopup: {e}"),
            Error::UnexpectedResponse { status, body } => {
                write!(f, "unexpected answer from JDTopup (HTTP {status}): {body}")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Api(e) => Some(e),
            #[cfg(feature = "client")]
            Error::Http(e) => Some(e),
            Error::UnexpectedResponse { .. } => None,
        }
    }
}

impl From<ApiError> for Error {
    fn from(e: ApiError) -> Self {
        Error::Api(e)
    }
}

#[cfg(feature = "client")]
impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        Error::Http(e)
    }
}

/// `Result` with this crate's [Error].
pub type Result<T, E = Error> = std::result::Result<T, E>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_round_trip() {
        for n in [
            1, 2, 101, 102, 103, 105, 106, 107, 108, 206, 207, 208, 209, 502, 503, 505, 902, 903,
            904,
        ] {
            let code = ErrorCode::from(n);
            assert!(!matches!(code, ErrorCode::Other(_)), "{n}");
            assert_eq!(code.code(), n);
        }
        assert_eq!(ErrorCode::from(777), ErrorCode::Other(777));
    }
}
