# Changelog

All notable changes to this crate. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate
follows [Semantic Versioning](https://semver.org/) (while it is `0.x`, a
breaking change raises the minor version).

## [0.1.1] - 2026-12-08

First release on crates.io.

### Fixed

- The docs.rs build: `doc_auto_cfg` was removed from nightly Rust; the
  crate now uses `doc_cfg`.

## [0.1.0] - 2026-12-08

First release, for Gateway API v1.

### Added

- `Client`: `account_info`, `banks`, `upsert_client`,
  `add_client_bank_account`, `client_bank_accounts`, `create_deposit`,
  `upload_slip`, `upload_late_slip`, `cancel_deposit`, `deposit_status`,
  `list_deposits`, `create_withdraw`, `cancel_withdraw`, `withdraw_status`,
  `list_withdraws`, `create_checkout` and `create_history_link`. Every
  request is signed with a new timestamp and nonce.
- `webhook::verify` and `webhook::verify_http` (feature `http`): check and
  read webhooks.
- `signature`: sign and verify by hand.
- Features `client`, `rustls` (default), `native-tls`, `http`.
