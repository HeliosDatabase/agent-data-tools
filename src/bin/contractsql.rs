#![forbid(unsafe_code)]
//! `contractsql` (`OADS-012`) — Rolling `v1`/`v2` virtual schema rewrite lens proxy.

use std::collections::BTreeMap;
use std::sync::Arc;

use agent_data_tools::{contractsql_registry, init_tracing, serve_proxy, CommonProxyArgs};
use anyhow::{Context, Result};
use clap::Parser;
use heliosdb_proxy::oads::engines::{ContractSqlEngine, SchemaContract};
use heliosdb_proxy::oads::session::{OadsProtocol, OadsSessionState};
use heliosdb_proxy::oads::OadsContractRewriteHook;

#[derive(Debug, Parser)]
#[command(
    name = "contractsql",
    about = "OADS-012 rolling v1/v2 virtual schema contract proxy"
)]
struct Cli {
    #[command(flatten)]
    common: CommonProxyArgs,

    /// Optional JSON schema contract file loaded at startup.
    #[arg(long)]
    contract: Option<std::path::PathBuf>,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();
    let engine = Arc::new(ContractSqlEngine::new());
    if let Some(path) = &cli.contract {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("read contract '{}'", path.display()))?;
        let contract: SchemaContract =
            serde_json::from_str(&raw).with_context(|| "parse SchemaContract JSON")?;
        engine.register_contract(contract);
    }

    if cli.common.demo {
        let mut renames = BTreeMap::new();
        renames.insert("full_name".into(), "display_name".into());
        engine.register_contract(SchemaContract {
            name: "users_v1".into(),
            version: 1,
            table: "users".into(),
            required_columns: vec!["id".into()],
            column_renames: renames,
            table_rename: None,
        });
        let sess = Arc::new(OadsSessionState::new("demo-cs", "127.0.0.1"));
        let ctx = sess.request_context(OadsProtocol::PgSimple, Default::default());
        let rewritten = engine
            .rewrite_for_contract(&ctx, "SELECT id, full_name FROM users", Some("v1"))
            .await
            .map_err(|e| anyhow::anyhow!(e.message))?;
        println!(
            "contractsql (OADS-012) demo: v1 rewrite -> {}",
            rewritten.as_deref().unwrap_or("<unchanged>")
        );
        anyhow::ensure!(rewritten.as_deref() == Some("SELECT id, display_name FROM users"));
        return Ok(());
    }

    serve_proxy(
        &cli.common,
        None,
        contractsql_registry(engine),
        "contractsql",
    )
    .await
}
