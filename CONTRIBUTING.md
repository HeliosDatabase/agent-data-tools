# Contributing to `agent-data-tools`

Thank you for contributing to the `OADS v0.1` drop-in proxy tools.

## Guidelines

- Retain `#![forbid(unsafe_code)]` across the library and all 7 binaries.
- Keep `README.md` synchronized with actual CLI flags and `/v1/*` routes.

## Local Checks

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
for tool in ghostbranch semcache-proxy contractsql datalease causaltrace budgetsql-proxy shadowcut; do
  cargo run --locked --bin "$tool" -- --demo
done
```
