#![forbid(unsafe_code)]
//! Shared runtime builder for Wave 2 and Wave 3 OADS v0.1 drop-in proxy tools.

use std::sync::Arc;

use anyhow::{Context, Result};
use clap::Args;
use heliosdb_proxy::config::{NodeConfig, NodeRole, ProxyConfig};
use heliosdb_proxy::oads::engines::{
    default_signing_secret_from_env, BudgetSqlEngine, CausalTraceEngine, ContractSqlEngine,
    GhostBranchEngine, GhostMaskKind, GhostMaskRule, OadsCatalogHook, SemCacheWireEngine,
    ShadowCutEngine,
};
use heliosdb_proxy::oads::{
    OadsAuthLeaseHook, OadsBudgetHook, OadsCausalTraceHook, OadsContractRewriteHook, OadsHttpHook,
    OadsQueryHook, OadsRegistry, OadsRegistryBuilder, OadsResponseHook, OadsSemCacheHook,
    OadsShadowCutHook,
};
use heliosdb_proxy::server::ProxyServer;

/// Shared CLI flags accepted by all 7 drop-in OADS proxy binaries.
#[derive(Debug, Clone, Args)]
pub struct CommonProxyArgs {
    /// PostgreSQL wire listen address (`host:port`).
    #[arg(long, default_value = "127.0.0.1:6432")]
    pub listen: String,

    /// HTTP gateway listen address (`host:port`) serving `/sql` and `/v1/*`.
    #[arg(long, default_value = "127.0.0.1:8080")]
    pub http_listen: String,

    /// Upstream PostgreSQL/HeliosDB host:port.
    #[arg(long, default_value = "127.0.0.1:5432")]
    pub upstream: String,

    /// Optional admin HTTP listen address (`host:port`). Defaults to an ephemeral port.
    #[arg(long)]
    pub admin_listen: Option<String>,

    /// Backend user for HTTP `/sql`.
    #[arg(long, default_value = "postgres")]
    pub user: String,

    /// Optional backend password for HTTP `/sql`.
    #[arg(long)]
    pub password: Option<String>,

    /// Backend database name for HTTP `/sql`.
    #[arg(long, default_value = "postgres")]
    pub database: String,

    /// Run a self-contained offline demonstration and exit 0.
    #[arg(long)]
    pub demo: bool,
}

/// Split `host:port` into `(host, port)`.
pub fn parse_host_port(addr: &str) -> Result<(String, u16)> {
    let (host, port_s) = addr
        .rsplit_once(':')
        .with_context(|| format!("expected host:port, got '{addr}'"))?;
    let port: u16 = port_s
        .parse()
        .with_context(|| format!("invalid port in '{addr}'"))?;
    Ok((host.to_string(), port))
}

fn free_loopback_addr() -> String {
    let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let a = l.local_addr().expect("local addr").to_string();
    drop(l);
    a
}

/// Build a [`ProxyConfig`] wired to `args.upstream` and optional shadow upstream.
pub fn build_proxy_config(
    args: &CommonProxyArgs,
    shadow_upstream: Option<&str>,
) -> Result<ProxyConfig> {
    let (up_host, up_port) = parse_host_port(&args.upstream)?;
    let mut cfg = ProxyConfig {
        listen_address: args.listen.clone(),
        admin_address: args.admin_listen.clone().unwrap_or_else(free_loopback_addr),
        ..ProxyConfig::default()
    };
    cfg.oads.enabled = true;
    let mut primary = NodeConfig::new(up_host.clone(), up_port);
    primary.role = NodeRole::Primary;
    primary.weight = 1;
    primary.enabled = true;
    primary.name = Some("primary".into());
    cfg.nodes = vec![primary];

    cfg.http_gateway.enabled = true;
    cfg.http_gateway.listen_address = args.http_listen.clone();
    cfg.http_gateway.backend_host = up_host;
    cfg.http_gateway.backend_port = up_port;
    cfg.http_gateway.backend_user = args.user.clone();
    cfg.http_gateway.backend_password = args.password.clone().filter(|p| !p.is_empty());
    cfg.http_gateway.backend_database = Some(args.database.clone());

    if let Some(shadow) = shadow_upstream {
        let (sh_host, sh_port) = parse_host_port(shadow)?;
        cfg.mirror.enabled = true;
        cfg.mirror.sample_rate = 1.0;
        cfg.mirror.backend_host = sh_host;
        cfg.mirror.backend_port = sh_port;
        cfg.mirror.backend_user = args.user.clone();
        cfg.mirror.backend_password = args.password.clone().filter(|p| !p.is_empty());
    }
    Ok(cfg)
}

/// Build and run a [`ProxyServer`] with the supplied OADS hook registry until SIGINT/SIGTERM.
pub async fn serve_proxy(
    args: &CommonProxyArgs,
    shadow_upstream: Option<&str>,
    registry: Arc<OadsRegistry>,
    tool_name: &str,
) -> Result<()> {
    let cfg = build_proxy_config(args, shadow_upstream)?;
    let server = ProxyServer::new(cfg)?.with_oads_registry(registry);
    tracing::info!(
        tool = tool_name,
        pg_listen = %args.listen,
        http_listen = %args.http_listen,
        upstream = %args.upstream,
        "starting OADS drop-in proxy"
    );
    server.run().await?;
    Ok(())
}

/// Initialize tracing for CLI binaries.
pub fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();
}

/// Parse a CLI mask specification `table.column=SYNTHETIC|REDACT|HASH|NULL|TOKENIZE`.
pub fn parse_mask_spec(spec: &str) -> Result<GhostMaskRule> {
    let (lhs, kind_s) = spec
        .split_once('=')
        .with_context(|| format!("expected table.column=KIND, got '{spec}'"))?;
    let (table, column) = lhs
        .rsplit_once('.')
        .with_context(|| format!("expected table.column=KIND, got '{spec}'"))?;
    let kind = match kind_s.trim().to_ascii_uppercase().as_str() {
        "SYNTHETIC" => GhostMaskKind::Synthetic,
        "REDACT" => GhostMaskKind::Redact,
        "HASH" => GhostMaskKind::Hash,
        "NULL" => GhostMaskKind::Null,
        "TOKENIZE" => GhostMaskKind::Tokenize,
        other => anyhow::bail!("unsupported mask kind '{other}'"),
    };
    Ok(GhostMaskRule {
        table: table.trim().to_string(),
        column: column.trim().to_string(),
        kind,
    })
}

/// Parse signing key string or load from `OADS_SIGNING_SECRET` / random default.
pub fn resolve_signing_secret(cli_key: Option<&str>) -> Vec<u8> {
    cli_key
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.as_bytes().to_vec())
        .unwrap_or_else(default_signing_secret_from_env)
}

/// Build an [`OadsRegistry`] for `ghostbranch` (`OADS-009`).
pub fn ghostbranch_registry(engine: Arc<GhostBranchEngine>) -> Arc<OadsRegistry> {
    OadsRegistryBuilder::new()
        .with_http_hook(Arc::new(OadsCatalogHook))
        .with_response_hook(Arc::clone(&engine) as Arc<dyn OadsResponseHook>)
        .with_http_hook(engine)
        .build()
}

/// Build an [`OadsRegistry`] for `semcache-proxy` (`OADS-011`).
pub fn semcache_registry(engine: Arc<SemCacheWireEngine>) -> Arc<OadsRegistry> {
    OadsRegistryBuilder::new()
        .with_http_hook(Arc::new(OadsCatalogHook))
        .with_sem_cache_hook(Arc::clone(&engine) as Arc<dyn OadsSemCacheHook>)
        .with_http_hook(engine)
        .build()
}

/// Build an [`OadsRegistry`] for `contractsql` (`OADS-012`).
pub fn contractsql_registry(engine: Arc<ContractSqlEngine>) -> Arc<OadsRegistry> {
    OadsRegistryBuilder::new()
        .with_http_hook(Arc::new(OadsCatalogHook))
        .with_contract_rewrite_hook(Arc::clone(&engine) as Arc<dyn OadsContractRewriteHook>)
        .with_http_hook(engine)
        .build()
}

/// Build an [`OadsRegistry`] for `datalease` (`OADS-013`).
pub fn datalease_registry(
    engine: Arc<heliosdb_proxy::oads::engines::DataLeaseEngine>,
) -> Arc<OadsRegistry> {
    OadsRegistryBuilder::new()
        .with_http_hook(Arc::new(OadsCatalogHook))
        .with_auth_lease_hook(Arc::clone(&engine) as Arc<dyn OadsAuthLeaseHook>)
        .with_query_hook(Arc::clone(&engine) as Arc<dyn OadsQueryHook>)
        .with_response_hook(Arc::clone(&engine) as Arc<dyn OadsResponseHook>)
        .with_http_hook(engine as Arc<dyn OadsHttpHook>)
        .build()
}

/// Build an [`OadsRegistry`] for `causaltrace` (`OADS-016`).
pub fn causaltrace_registry(engine: Arc<CausalTraceEngine>) -> Arc<OadsRegistry> {
    OadsRegistryBuilder::new()
        .with_http_hook(Arc::new(OadsCatalogHook))
        .with_causal_trace_hook(Arc::clone(&engine) as Arc<dyn OadsCausalTraceHook>)
        .with_http_hook(engine)
        .build()
}

/// Build an [`OadsRegistry`] for `budgetsql-proxy` (`OADS-017`).
pub fn budgetsql_registry(engine: Arc<BudgetSqlEngine>) -> Arc<OadsRegistry> {
    OadsRegistryBuilder::new()
        .with_http_hook(Arc::new(OadsCatalogHook))
        .with_budget_hook(Arc::clone(&engine) as Arc<dyn OadsBudgetHook>)
        .with_http_hook(engine)
        .build()
}

/// Build an [`OadsRegistry`] for `shadowcut` (`OADS-020`).
pub fn shadowcut_registry(engine: Arc<ShadowCutEngine>) -> Arc<OadsRegistry> {
    OadsRegistryBuilder::new()
        .with_http_hook(Arc::new(OadsCatalogHook))
        .with_shadow_cut_hook(Arc::clone(&engine) as Arc<dyn OadsShadowCutHook>)
        .with_http_hook(engine)
        .build()
}
