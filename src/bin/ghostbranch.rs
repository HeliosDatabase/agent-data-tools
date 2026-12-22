#![forbid(unsafe_code)]
//! `ghostbranch` (`OADS-009`) — On-read PII masking drop-in proxy.

use std::sync::Arc;

use agent_data_tools::{
    ghostbranch_registry, init_tracing, parse_mask_spec, resolve_signing_secret, serve_proxy,
    CommonProxyArgs,
};
use anyhow::Result;
use clap::Parser;
use heliosdb_proxy::oads::engines::{GhostBranchEngine, GhostMaskKind, GhostMaskRule};
use heliosdb_proxy::oads::session::{OadsProtocol, OadsSessionState};
use heliosdb_proxy::oads::{OadsColumnMeta, OadsResponseHook, OadsRowAction};

#[derive(Debug, Parser)]
#[command(name = "ghostbranch", about = "OADS-009 on-read PII masking proxy")]
struct Cli {
    #[command(flatten)]
    common: CommonProxyArgs,

    /// Default masking rule (`table.column=SYNTHETIC|REDACT|HASH|NULL|TOKENIZE`).
    #[arg(long = "mask")]
    masks: Vec<String>,

    /// HMAC signing secret for deterministic synthetic/tokenized masking.
    #[arg(long)]
    signing_key: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();
    let engine = Arc::new(GhostBranchEngine::new(resolve_signing_secret(
        cli.signing_key.as_deref(),
    )));
    for raw in &cli.masks {
        engine.add_default_mask(parse_mask_spec(raw)?);
    }

    if cli.common.demo {
        engine.add_default_mask(GhostMaskRule {
            table: "users".into(),
            column: "email".into(),
            kind: GhostMaskKind::Synthetic,
        });
        let sess = Arc::new(OadsSessionState::new("demo-ghost", "127.0.0.1"));
        let ctx = sess.request_context(OadsProtocol::PgSimple, Default::default());
        let cols = vec![OadsColumnMeta {
            name: "email".into(),
            table_oid: 0,
            column_attr: 1,
            type_oid: 25,
            format_code: 0,
        }];
        let action = engine.on_data_row(
            &ctx,
            &["users".into()],
            &cols,
            &[Some(b"alice@example.com".to_vec())],
        );
        let OadsRowAction::Transform(row) = action else {
            anyhow::bail!("expected masked DataRow");
        };
        let masked = String::from_utf8_lossy(row[0].as_deref().unwrap_or_default());
        println!("ghostbranch (OADS-009) demo: alice@example.com -> {masked}");
        return Ok(());
    }

    serve_proxy(
        &cli.common,
        None,
        ghostbranch_registry(engine),
        "ghostbranch",
    )
    .await
}
