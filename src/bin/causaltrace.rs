#![forbid(unsafe_code)]
//! `causaltrace` (`OADS-016`) — W3C `traceparent` & SHA-256 deterministic replay proxy.

use std::sync::Arc;

use agent_data_tools::{causaltrace_registry, init_tracing, serve_proxy, CommonProxyArgs};
use anyhow::Result;
use clap::Parser;
use heliosdb_proxy::oads::engines::CausalTraceEngine;
use heliosdb_proxy::oads::session::{OadsProtocol, OadsSessionState};
use heliosdb_proxy::oads::OadsCausalTraceHook;

#[derive(Debug, Parser)]
#[command(
    name = "causaltrace",
    about = "OADS-016 W3C traceparent and deterministic causal receipt proxy"
)]
struct Cli {
    #[command(flatten)]
    common: CommonProxyArgs,

    /// Maximum number of recent trace spans retained in memory.
    #[arg(long, default_value_t = 1024)]
    max_spans: usize,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();
    let engine = Arc::new(CausalTraceEngine::new(cli.max_spans));

    if cli.common.demo {
        let sess = Arc::new(OadsSessionState::new("demo-trace", "127.0.0.1"));
        let ctx = sess.request_context(OadsProtocol::HttpSql, Default::default());
        let span = engine.on_span_start(&ctx, "SELECT 1");
        let hdrs = engine.on_span_end(&ctx, span, 42, 1, None);
        println!("causaltrace (OADS-016) demo: headers={hdrs:?}");
        anyhow::ensure!(hdrs
            .iter()
            .any(|(k, v)| k == "X-Causal-Trace-Digest" && v.starts_with("sha256:")));
        return Ok(());
    }

    serve_proxy(
        &cli.common,
        None,
        causaltrace_registry(engine),
        "causaltrace",
    )
    .await
}
