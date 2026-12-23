# `agent-data-tools`

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)
[![Standards: OADS v0.1](https://img.shields.io/badge/Standards-OADS_v0.1-informational.svg)](https://github.com/HeliosDatabase/open-agent-data-standards)

**Seven 60-second drop-in [Open Agent-Data Standards (`OADS v0.1`)](https://github.com/HeliosDatabase/open-agent-data-standards) proxy binaries** built on published `heliosdb-proxy` (`3.4.0`, `oads` seams) and `oads-core` (`v0.1.0`) under Apache-2.0 (`#![forbid(unsafe_code)]`).

```text
┌───────────────────┐     ┌───────────────────────────────────────────────┐     ┌─────────────────────────┐
│ Client / AI Agent ├────►│  OADS Drop-In Tool (PG v3 + HTTP /sql + /v1/*)├────►│ PostgreSQL / HeliosDB   │
└───────────────────┘     └───────────────────────────────────────────────┘     │ (+ optional shadow)     │
                                                                                └─────────────────────────┘
```

Every binary fronts any PostgreSQL wire-compatible backend with zero schema migrations and exposes:
- PostgreSQL v3 wire listener (`--listen`, default `127.0.0.1:6432`)
- HTTP SQL gateway (`POST /sql` on `--http-listen`, default `127.0.0.1:8080`)
- Standard discovery endpoint (`GET /v1/oads/standards`) plus tool-specific `/v1/*` control-plane routes
- Offline self-check demo (`--demo`)

## Included Binaries

### Wave 2

| Binary | Standard | Purpose | Tool-Specific Flags | Control-Plane Routes (`/v1/*`) |
|---|---|---|---|---|
| **`ghostbranch`** | `OADS-009` | On-read PII masking (`SYNTHETIC`, `REDACT`, `HASH`, `NULL`, `TOKENIZE`) | `--mask table.col=KIND` *(repeatable)* | `POST /v1/ghostbranch/branches`, `GET /v1/ghostbranch/branches` |
| **`semcache-proxy`** | `OADS-011` | Role/tenant/RLS-scoped semantic intent cache with per-table epoch invalidation | `--similarity <0..1>` *(default `0.8`)*, `--ttl-secs <n>` *(default `300`)* | `POST /v1/semcache/put`, `POST /v1/semcache/get`, `POST /v1/semcache/invalidate` |
| **`contractsql`** | `OADS-012` | Rolling `v1`/`v2` virtual schema rewrite lenses | `--contract <path.json>` | `POST /v1/contractsql/contracts`, `GET /v1/contractsql/contracts` |
| **`datalease`** | `OADS-013` | Short-lived HMAC-SHA256 `dl1.*` capability leases (`DL001`–`DL004`) | `--signing-key <secret>`, `--require-lease` | `POST /v1/datalease/leases`, `GET /v1/datalease/leases`, `POST /v1/datalease/revoke` |

### Wave 3

| Binary | Standard | Purpose | Tool-Specific Flags | Control-Plane Routes (`/v1/*`) |
|---|---|---|---|---|
| **`causaltrace`** | `OADS-016` | W3C `traceparent` propagation & SHA-256 deterministic replay receipts | `--max-spans <n>` *(default `1024`)* | `POST /v1/causaltrace/record`, `GET /v1/causaltrace/spans` |
| **`budgetsql-proxy`** | `OADS-017` | Hard row/latency/cost caps (`BS001`, HTTP `429` or `402` with `--ap2-402`) | `--signing-key <secret>`, `--budget <n>` *(`1000000`)*, `--max-rows <n>` *(`100000`)*, `--ap2-402` | `POST /v1/budgetsql/evaluate`, `GET /v1/budgetsql/usage` |
| **`shadowcut`** | `OADS-020` | Live traffic mirroring, parity checks, and fail-closed `SH001` cutover gate | `--shadow-upstream <host:port>`, `--min-parity <pct>` *(`99.9`)*, `--min-validated-rows <n>` *(`1`)* | `POST /v1/shadowcut/cuts`, `GET /v1/shadowcut/cuts` |

## Common CLI Flags (All 7 Binaries)

| Flag | Default | Description |
|---|---|---|
| `--listen <host:port>` | `127.0.0.1:6432` | PostgreSQL v3 wire listen address |
| `--http-listen <host:port>` | `127.0.0.1:8080` | HTTP gateway listen address (`/sql` + `/v1/*`) |
| `--upstream <host:port>` | `127.0.0.1:5432` | Upstream PostgreSQL or HeliosDB address |
| `--admin-listen <host:port>` | *(ephemeral)* | Optional HeliosProxy admin HTTP listener |
| `--user <user>` | `postgres` | Backend user for HTTP `/sql` |
| `--password <pass>` | *(none)* | Backend password for HTTP `/sql` |
| `--database <db>` | `postgres` | Backend database name for HTTP `/sql` |
| `--demo` | `false` | Run self-contained offline check and exit `0` |

## Installation

### From GitHub via Cargo

```bash
cargo install --git https://github.com/HeliosDatabase/agent-data-tools.git --tag v0.1.0 --locked
```

*(Install a single tool with `--bin ghostbranch`, `--bin semcache-proxy`, etc.)*

### From Source

```bash
git clone https://github.com/HeliosDatabase/agent-data-tools.git
cd agent-data-tools
cargo build --release --locked
```

### Docker (Multi-Binary Image)

```bash
docker build -t agent-data-tools:0.1.0 .
docker run --rm agent-data-tools:0.1.0 ghostbranch --demo
docker run --rm -p 6432:6432 -p 8080:8080 agent-data-tools:0.1.0 \
  budgetsql-proxy --upstream host.docker.internal:5432 --budget 500000 --max-rows 50000 --ap2-402
```

## Quick Examples

```bash
# Offline demos (no database required)
for tool in ghostbranch semcache-proxy contractsql datalease causaltrace budgetsql-proxy shadowcut; do
  "$tool" --demo
done

# Mask PII on read
ghostbranch --listen 127.0.0.1:6432 --http-listen 127.0.0.1:8080 \
  --upstream 127.0.0.1:5432 --mask users.email=SYNTHETIC

# Semantic cache with 300 s TTL
semcache-proxy --upstream 127.0.0.1:5432 --similarity 0.8 --ttl-secs 300

# Shadow cutover gate mirroring 100% of traffic to a candidate backend
shadowcut --upstream 127.0.0.1:5432 --shadow-upstream 127.0.0.1:5433 --min-parity 99.9 --min-validated-rows 100
```

## Verification & Conformance (`oads-tck`)

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --locked

# Run black-box OADS conformance against a running proxy tool
cargo install --git https://github.com/HeliosDatabase/open-agent-data-standards.git --tag v0.1.0 oads-tck
oads-tck --http http://127.0.0.1:8080 --suite ALL
```

## Scope Notes (`v0.1.0`)

- Control-plane registries, cache entries, trace spans, lease revocations, and shadow parity counters are held in memory inside each proxy process in `v0.1.0`.
- When running `datalease` or `budgetsql-proxy` in production, pass an explicit `--signing-key` (or signing secret env var) rather than relying on an ephemeral generated key.

## License

Licensed under the [Apache License, Version 2.0](LICENSE). Copyright 2026 HeliosDB Research & Engineering (`HeliosDatabase`). *Powered by HeliosDB.*
