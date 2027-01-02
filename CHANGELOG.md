# Changelog

All notable changes to `agent-data-tools` are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed
- Upgraded `heliosdb-proxy` dependency from `3.6` to `4.2` (targeting `4.2.0` on crates.io).
- Upgraded `heliosdb-proxy` dependency from `3.5` to `3.6` (matching published `3.6.0` on crates.io).

## [0.1.0] - 2026-12-23

### Added
- Seven `#![forbid(unsafe_code)]` drop-in `OADS v0.1` proxy binaries wired to published `heliosdb-proxy` `3.4.0` (`oads` seams) and `oads-core` `v0.1.0`:
  - Wave 2: `ghostbranch` (`OADS-009`), `semcache-proxy` (`OADS-011`), `contractsql` (`OADS-012`), `datalease` (`OADS-013`).
  - Wave 3: `causaltrace` (`OADS-016`), `budgetsql-proxy` (`OADS-017`), `shadowcut` (`OADS-020`).
- Offline `--demo` mode, shared `CommonProxyArgs` CLI flags, PostgreSQL v3 + HTTP `/sql` + `/v1/*` routes on every tool.
- CI workflow (`.github/workflows/ci.yml`), multi-binary `Dockerfile`, `CONTRIBUTING.md`, and complete CLI/route documentation.
