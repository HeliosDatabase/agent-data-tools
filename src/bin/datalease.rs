#![forbid(unsafe_code)]
//! `datalease` (`OADS-013`) — Short-lived signed `dl1.*` capability lease proxy.

use std::sync::Arc;

use agent_data_tools::{
    datalease_registry, init_tracing, resolve_signing_secret, serve_proxy, CommonProxyArgs,
};
use anyhow::Result;
use clap::Parser;
use heliosdb_proxy::oads::engines::{DataLeaseEngine, DataLeaseRecord};

#[derive(Debug, Parser)]
#[command(
    name = "datalease",
    about = "OADS-013 HMAC-signed dl1.* capability lease proxy"
)]
struct Cli {
    #[command(flatten)]
    common: CommonProxyArgs,

    /// HMAC signing secret for `dl1.*` capability leases.
    #[arg(long)]
    signing_key: Option<String>,

    /// Require every request/session to present a valid `dl1.*` capability lease.
    #[arg(long, default_value_t = false)]
    require_lease: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();
    let engine = Arc::new(DataLeaseEngine::new(
        resolve_signing_secret(cli.signing_key.as_deref()),
        cli.require_lease,
    ));

    if cli.common.demo {
        let token = engine.issue_lease(DataLeaseRecord {
            lease_id: "demo_l1".into(),
            principal: "agent".into(),
            tables: vec!["orders".into()],
            max_rows: 50,
            ttl_secs: 60,
            expires_at_unix: 0,
            revoked: false,
        });
        let verified = engine
            .verify_token(&token)
            .map_err(|e| anyhow::anyhow!(e.message))?;
        engine.revoke(&verified.lease_id);
        let revoked_code = engine.verify_token(&token).unwrap_err().sqlstate;
        println!(
            "datalease (OADS-013) demo: issued={} verified={} after_revoke={revoked_code}",
            &token[..24.min(token.len())],
            verified.lease_id
        );
        anyhow::ensure!(revoked_code == "DL002");
        return Ok(());
    }

    serve_proxy(&cli.common, None, datalease_registry(engine), "datalease").await
}
