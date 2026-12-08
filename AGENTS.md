# AGENTS.md — jdtopup-rust

The public Rust client for the JDTopup Gateway API v1. Customers' websites
use it. The server lives in the private monorepo `jdtopup/workspace`; this
repo only has the client side of the contract.

## Rules

- **Bump `version` in `Cargo.toml` on every change that ships**, with a
  `CHANGELOG.md` entry, in the same commit. Compare against the latest
  `v*` tag (`git describe --tags --abbrev=0 --match 'v*'`):
  - a fix, or a docs change that alters behavior people rely on → PATCH;
  - a new call, field, type or feature → MINOR (PATCH back to 0);
  - a breaking change to the public API → MAJOR, but while the crate is
    `0.x`, raise MINOR and mark it **Breaking** in the changelog;
  - if the version was already raised to that level or higher since the
    last tag, do not raise it again;
  - changes that do not ship (tests, CI, README typos) need no bump.
- Tag each release `v<version>` after it is pushed.
- Follow the server's contract exactly: field names, error codes and
  the signature are in the server's `/docs` page
  (<https://api.jdtopup.com/docs>). When the Gateway API gains something,
  add it here and bump MINOR.
- Never copy server code (secret encryption, database, staff API) into this
  repo: it is public.
- Never commit API keys or secrets, even test ones.
- Response types ignore unknown fields and keep unknown enum values
  (`Other(String)`), so an older crate keeps working with a newer server.
  Keep it that way.

## Checks before a commit

```sh
cargo fmt --check
cargo clippy --all-targets --features http -- -D warnings
cargo test --features http
cargo test --no-default-features
```

and `tests/live.rs` against a local test server (never production) when
the client changes:

```sh
JD_LIVE_BASE_URL=http://127.0.0.1:18081 JD_KEY=... JD_SECRET=... cargo test --test live
```
