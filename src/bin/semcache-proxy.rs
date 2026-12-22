#![forbid(unsafe_code)]
//! `semcache-proxy` (`OADS-011`) — RLS/tenant-scoped semantic intent cache proxy.

use std::sync::Arc;

use agent_data_tools::{init_tracing, semcache_registry, serve_proxy, CommonProxyArgs};
use anyhow::Result;
use clap::Parser;
use heliosdb_proxy::oads::engines::SemCacheWireEngine;
use heliosdb_proxy::oads::OadsSyntheticResult;

#[derive(Debug, Parser)]
#[command(
    name = "semcache-proxy",
    about = "OADS-011 RLS-scoped semantic intent cache proxy"
)]
struct Cli {
    #[command(flatten)]
    common: CommonProxyArgs,

    /// Minimum token Jaccard similarity for cache hits (`0.0`..=`1.0`).
    #[arg(long, default_value_t = 0.8)]
    similarity: f32,

    /// Cache entry TTL in seconds (`0` disables expiry).
    #[arg(long, default_value_t = 300)]
    ttl_secs: u64,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();
    let engine = Arc::new(SemCacheWireEngine::new(cli.similarity, cli.ttl_secs));

    if cli.common.demo {
        let key = engine.put_scoped(
            "agent",
            "tenant_a",
            "rls_a",
            "SELECT balance FROM accounts WHERE id = 1",
            vec!["accounts".into()],
            OadsSyntheticResult::single_text("balance", "4200", "SELECT 1"),
        );
        let hit = engine
            .lookup_scoped(
                "agent",
                "tenant_a",
                "rls_a",
                "SELECT balance FROM accounts WHERE id = 1",
            )
            .is_some();
        let leaked = engine
            .lookup_scoped(
                "agent",
                "tenant_b",
                "rls_a",
                "SELECT balance FROM accounts WHERE id = 1",
            )
            .is_some();
        engine.bump_tables(&["accounts".into()]);
        let after_inval = engine
            .lookup_scoped(
                "agent",
                "tenant_a",
                "rls_a",
                "SELECT balance FROM accounts WHERE id = 1",
            )
            .is_some();
        println!(
            "semcache-proxy (OADS-011) demo: key={key} hit={hit} cross_tenant_leak={leaked} after_invalidation={after_inval}"
        );
        anyhow::ensure!(hit && !leaked && !after_inval);
        return Ok(());
    }

    serve_proxy(
        &cli.common,
        None,
        semcache_registry(engine),
        "semcache-proxy",
    )
    .await
}
