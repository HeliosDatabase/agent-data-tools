#![forbid(unsafe_code)]
//! `shadowcut` (`OADS-020`) — Live traffic mirroring, parity verification, and `SH001` cutover gate.

use std::sync::Arc;

use agent_data_tools::{init_tracing, serve_proxy, shadowcut_registry, CommonProxyArgs};
use anyhow::Result;
use clap::Parser;
use heliosdb_proxy::oads::engines::ShadowCutEngine;
use heliosdb_proxy::oads::{OadsShadowCutHook, OadsShadowParityEvent};

#[derive(Debug, Parser)]
#[command(
    name = "shadowcut",
    about = "OADS-020 shadow parity verification and SH001 cutover gate proxy"
)]
struct Cli {
    #[command(flatten)]
    common: CommonProxyArgs,

    /// Optional shadow upstream (`host:port`) to mirror traffic to.
    #[arg(long)]
    shadow_upstream: Option<String>,

    /// Minimum row-hash parity percentage required to approve cutover.
    #[arg(long, default_value_t = 99.9)]
    min_parity: f64,

    /// Minimum validated row count required before approving cutover.
    #[arg(long, default_value_t = 1)]
    min_validated_rows: u64,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();
    let engine = Arc::new(ShadowCutEngine::new(cli.min_parity, cli.min_validated_rows));

    if cli.common.demo {
        engine.on_shadow_parity(&OadsShadowParityEvent {
            sql: "SELECT 1".into(),
            both_succeeded: true,
            row_count_match: true,
            row_hash_match: true,
            primary_elapsed_us: 120,
            shadow_elapsed_us: 135,
            budget_exceeded: false,
            primary_error: None,
            shadow_error: None,
        });
        let ok = engine
            .approve_cutover(uuid::Uuid::new_v4(), "primary", "shadow", 10)
            .is_ok();
        println!(
            "shadowcut (OADS-020) demo: parity={:.1}% cutover_approved={ok}",
            engine.parity_pct()
        );
        anyhow::ensure!(ok);
        return Ok(());
    }

    serve_proxy(
        &cli.common,
        cli.shadow_upstream.as_deref(),
        shadowcut_registry(engine),
        "shadowcut",
    )
    .await
}
