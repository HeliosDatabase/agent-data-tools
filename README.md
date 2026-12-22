# agent-data-tools

60-second drop-in Open Agent Data Standards (OADS v0.1) proxy tools built on
`heliosdb-proxy` and `oads-core` under Apache-2.0 (`#![forbid(unsafe_code)]`).

## Included Binaries

### Wave 2
- **`ghostbranch` (`OADS-009`)** — On-read PII masking proxy (`SYNTHETIC`, `REDACT`, `HASH`, `NULL`, `TOKENIZE`)
- **`semcache-proxy` (`OADS-011`)** — Role/tenant/RLS-scoped semantic intent cache with per-table epoch invalidation
- **`contractsql` (`OADS-012`)** — Rolling `v1`/`v2` virtual schema rewrite lenses
- **`datalease` (`OADS-013`)** — Signed HMAC-SHA256 `dl1.*` capability leases (`DL001`–`DL004`)

### Wave 3
- **`causaltrace` (`OADS-016`)** — W3C `traceparent` propagation and SHA-256 deterministic causal replay receipts
- **`budgetsql-proxy` (`OADS-017`)** — Hard row/latency/cost caps emitting `BS001` (HTTP `429`, or `402` with `--ap2-402`)
- **`shadowcut` (`OADS-020`)** — Live shadow traffic mirroring, parity tracking, and fail-closed `SH001` cutover gate

## Quick Start

Every binary accepts `--listen`, `--http-listen`, `--upstream`, `--user`, `--password`, `--database`, and `--demo`:

```bash
ghostbranch --demo
ghostbranch --listen 127.0.0.1:6432 --http-listen 127.0.0.1:8080 \
  --upstream 127.0.0.1:5432 --user postgres --database postgres \
  --mask users.email=SYNTHETIC
```

Each running proxy exposes both the PostgreSQL v3 wire listener, `POST /sql`,
`GET /v1/oads/standards`, and its tool-specific `/v1/*` control-plane endpoints.
