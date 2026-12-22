#![forbid(unsafe_code)]
//! `budgetsql-proxy` (`OADS-017`) — Hard cost/row/latency budget enforcement proxy.

use std::sync::Arc;

use agent_data_tools::{
    budgetsql_registry, init_tracing, resolve_signing_secret, serve_proxy, CommonProxyArgs,
};
use anyhow::Result;
use clap::Parser;
use heliosdb_proxy::oads::engines::BudgetSqlEngine;
use heliosdb_proxy::oads::session::{OadsProtocol, OadsSessionState};
use heliosdb_proxy::oads::OadsHttpHook;

#[derive(Debug, Parser)]
#[command(
    name = "budgetsql-proxy",
    about = "OADS-017 cost/row/latency budget guard proxy (BS001)"
)]
struct Cli {
    #[command(flatten)]
    common: CommonProxyArgs,

    /// HMAC signing secret for `Query-Cost-Receipt` headers.
    #[arg(long)]
    signing_key: Option<String>,

    /// Total cost budget units granted to this proxy instance.
    #[arg(long, default_value_t = 1_000_000)]
    budget: u64,

    /// Default max rows scanned per statement.
    #[arg(long, default_value_t = 100_000)]
    max_rows: u64,

    /// Emit HTTP `402` (AP2 payment-required) instead of canonical `429` on `BS001`.
    #[arg(long, default_value_t = false)]
    ap2_402: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();
    let engine = Arc::new(BudgetSqlEngine::new(
        resolve_signing_secret(cli.signing_key.as_deref()),
        cli.budget,
        cli.max_rows,
        cli.ap2_402,
    ));

    if cli.common.demo {
        let sess = Arc::new(OadsSessionState::new("demo-budget", "127.0.0.1"));
        let ctx = sess.request_context(OadsProtocol::HttpSql, Default::default());
        let resp = engine
            .handle_custom_route(
                &ctx,
                "POST",
                "/v1/budgetsql/evaluate",
                br#"{"max_latency_ms":50,"max_rows_scanned":10,"estimated_rows":100,"allow_approximate":false}"#,
            )
            .await
            .expect("evaluate route");
        println!(
            "budgetsql-proxy (OADS-017) demo: status={} body={}",
            resp.status, resp.body
        );
        anyhow::ensure!(resp.body.to_string().contains("BS001"));
        return Ok(());
    }

    serve_proxy(
        &cli.common,
        None,
        budgetsql_registry(engine),
        "budgetsql-proxy",
    )
    .await
}
