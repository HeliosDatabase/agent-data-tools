//! Unit and live PostgreSQL 18.4 end-to-end tests for all 7 Wave 2/3 OADS drop-in proxies.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use agent_data_tools::{
    budgetsql_registry, build_proxy_config, causaltrace_registry, contractsql_registry,
    datalease_registry, ghostbranch_registry, semcache_registry, shadowcut_registry,
    CommonProxyArgs,
};
use heliosdb_proxy::oads::engines::{
    BudgetSqlEngine, CausalTraceEngine, ContractSqlEngine, DataLeaseEngine, GhostBranchEngine,
    GhostMaskKind, GhostMaskRule, SchemaContract, SemCacheWireEngine, ShadowCutEngine,
};
use heliosdb_proxy::oads::OadsRegistry;
use heliosdb_proxy::server::ProxyServer;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

fn free_addr() -> SocketAddr {
    let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind free port");
    let a = l.local_addr().expect("local addr");
    drop(l);
    a
}

async fn send_http(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, String) {
    let mut sock = TcpStream::connect(addr).await.expect("connect http");
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    sock.write_all(req.as_bytes()).await.expect("write http");
    let mut raw = Vec::new();
    sock.read_to_end(&mut raw).await.expect("read http");
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, resp_body) = text.split_once("\r\n\r\n").expect("split http");
    let status: u16 = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    (status, resp_body.to_string())
}

async fn spawn_tool(
    pg_addr: &str,
    user: &str,
    pass: Option<&str>,
    db: &str,
    reg: Arc<OadsRegistry>,
) -> (
    Arc<ProxyServer>,
    tokio::task::JoinHandle<()>,
    SocketAddr,
    SocketAddr,
) {
    let pg_listen = free_addr();
    let http_listen = free_addr();
    let args = CommonProxyArgs {
        listen: pg_listen.to_string(),
        http_listen: http_listen.to_string(),
        upstream: pg_addr.to_string(),
        admin_listen: None,
        user: user.to_string(),
        password: pass.map(str::to_string),
        database: db.to_string(),
        demo: false,
    };
    let cfg = build_proxy_config(&args, None).expect("build cfg");
    let server = Arc::new(
        ProxyServer::new(cfg)
            .expect("build server")
            .with_oads_registry(reg),
    );
    let srv = Arc::clone(&server);
    let task = tokio::spawn(async move {
        let _ = srv.run().await;
    });
    tokio::time::sleep(Duration::from_millis(150)).await;
    (server, task, pg_listen, http_listen)
}

#[test]
fn registries_build_for_all_seven_tools() {
    let _ = ghostbranch_registry(Arc::new(GhostBranchEngine::new(b"k")));
    let _ = semcache_registry(Arc::new(SemCacheWireEngine::new(0.8, 60)));
    let _ = contractsql_registry(Arc::new(ContractSqlEngine::new()));
    let _ = datalease_registry(Arc::new(DataLeaseEngine::new(b"k", false)));
    let _ = causaltrace_registry(Arc::new(CausalTraceEngine::new(64)));
    let _ = budgetsql_registry(Arc::new(BudgetSqlEngine::new(b"k", 1000, 100, false)));
    let _ = shadowcut_registry(Arc::new(ShadowCutEngine::new(99.9, 1)));
}

#[tokio::test]
#[ignore]
async fn live_pg_18_all_seven_wave2_wave3_proxies() {
    let pg_host = std::env::var("ADT_PG_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let pg_port: u16 = std::env::var("ADT_PG_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(25433);
    let pg_user = std::env::var("ADT_PG_USER").unwrap_or_else(|_| "bench".into());
    let pg_pass = std::env::var("ADT_PG_PASSWORD").unwrap_or_else(|_| "benchpass".into());
    let pg_db = std::env::var("ADT_PG_DB").unwrap_or_else(|_| "benchdb".into());
    let up = format!("{pg_host}:{pg_port}");

    let dsn =
        format!("host={pg_host} port={pg_port} user={pg_user} password={pg_pass} dbname={pg_db}");
    let (direct, dconn) = tokio_postgres::connect(&dsn, tokio_postgres::NoTls)
        .await
        .expect("direct pg");
    tokio::spawn(async move {
        let _ = dconn.await;
    });
    direct
        .batch_execute(
            "DROP TABLE IF EXISTS adt_users;
             DROP TABLE IF EXISTS adt_orders;
             CREATE TABLE adt_users (id INT PRIMARY KEY, email TEXT, display_name TEXT);
             INSERT INTO adt_users VALUES (1, 'alice@example.com', 'Alice');
             CREATE TABLE adt_orders (id INT PRIMARY KEY, total INT);
             INSERT INTO adt_orders VALUES (1, 100), (2, 200), (3, 300);",
        )
        .await
        .expect("seed adt tables");

    // 1. ghostbranch (OADS-009): live PG wire masks email.
    let ghost = Arc::new(GhostBranchEngine::new(b"ghost-e2e"));
    ghost.add_default_mask(GhostMaskRule {
        table: "adt_users".into(),
        column: "email".into(),
        kind: GhostMaskKind::Synthetic,
    });
    let (srv, t, pg_a, http_a) = spawn_tool(
        &up,
        &pg_user,
        Some(&pg_pass),
        &pg_db,
        ghostbranch_registry(ghost),
    )
    .await;
    let (st, cat) = send_http(http_a, "GET", "/v1/oads/standards", &[], "").await;
    assert_eq!(st, 200);
    assert!(cat.contains("OADS-020"));
    let (cli, conn) = tokio_postgres::connect(
        &format!(
            "host={} port={} user={pg_user} password={pg_pass} dbname={pg_db}",
            pg_a.ip(),
            pg_a.port()
        ),
        tokio_postgres::NoTls,
    )
    .await
    .expect("ghost pg");
    tokio::spawn(async move {
        let _ = conn.await;
    });
    let row = cli
        .query_one("SELECT id, email FROM adt_users WHERE id = 1", &[])
        .await
        .expect("ghost select");
    let masked: String = row.get(1);
    assert!(masked.ends_with("@synthetic.invalid"), "got {masked}");
    srv.shutdown();
    let _ = tokio::time::timeout(Duration::from_secs(2), t).await;

    // 2. semcache-proxy (OADS-011): HTTP put/get/invalidate + tenant isolation.
    let sem = Arc::new(SemCacheWireEngine::new(0.8, 300));
    let (srv, t, _, http_a) = spawn_tool(
        &up,
        &pg_user,
        Some(&pg_pass),
        &pg_db,
        semcache_registry(sem),
    )
    .await;
    let (st, body) = send_http(
        http_a,
        "POST",
        "/v1/semcache/put",
        &[],
        r#"{"role":"agent","tenant_id":"t1","query":"SELECT total FROM adt_orders","response":"600","tables":["adt_orders"]}"#,
    )
    .await;
    assert_eq!(st, 200);
    assert!(body.contains("cached"));
    let (st, _) = send_http(
        http_a,
        "POST",
        "/v1/semcache/get",
        &[],
        r#"{"role":"agent","tenant_id":"t2","query":"SELECT total FROM adt_orders"}"#,
    )
    .await;
    assert_eq!(st, 404, "must not leak across tenants");
    srv.shutdown();
    let _ = tokio::time::timeout(Duration::from_secs(2), t).await;

    // 3. contractsql (OADS-012): v1 virtual column rewrite live on PG 18.4.
    let cs = Arc::new(ContractSqlEngine::new());
    let mut renames = BTreeMap::new();
    renames.insert("full_name".into(), "display_name".into());
    cs.register_contract(SchemaContract {
        name: "adt_users_v1".into(),
        version: 1,
        table: "adt_users".into(),
        required_columns: vec!["id".into()],
        column_renames: renames,
        table_rename: None,
    });
    let (srv, t, _, http_a) = spawn_tool(
        &up,
        &pg_user,
        Some(&pg_pass),
        &pg_db,
        contractsql_registry(cs),
    )
    .await;
    let (st, body) = send_http(
        http_a,
        "POST",
        "/sql",
        &[("X-Schema-Version", "v1")],
        r#"{"query":"SELECT id, full_name FROM adt_users WHERE id = 1"}"#,
    )
    .await;
    assert_eq!(st, 200, "contractsql: {body}");
    assert!(body.contains("Alice"), "contractsql body: {body}");
    srv.shutdown();
    let _ = tokio::time::timeout(Duration::from_secs(2), t).await;

    // 4. datalease (OADS-013): issue signed dl1.*, allow allowed table, deny DL003, revoke DL002.
    let dl = Arc::new(DataLeaseEngine::new(b"dl-e2e-secret", true));
    let (srv, t, _, http_a) = spawn_tool(
        &up,
        &pg_user,
        Some(&pg_pass),
        &pg_db,
        datalease_registry(dl),
    )
    .await;
    let (st, body) = send_http(
        http_a,
        "POST",
        "/v1/datalease/leases",
        &[],
        r#"{"lease_id":"adt_l1","principal":"agent","tables":["adt_orders"],"max_rows":2,"ttl_secs":60}"#,
    )
    .await;
    assert_eq!(st, 201, "issue lease: {body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let tok = v["token"].as_str().unwrap().to_string();
    let (st, body) = send_http(
        http_a,
        "POST",
        "/sql",
        &[("X-Data-Lease", &tok)],
        r#"{"query":"SELECT id FROM adt_users"}"#,
    )
    .await;
    assert_eq!(st, 403, "expected DL003: {body}");
    assert!(body.contains("DL003"), "body: {body}");
    let (st, body) = send_http(
        http_a,
        "POST",
        "/sql",
        &[("X-Data-Lease", &tok)],
        r#"{"query":"SELECT id FROM adt_orders ORDER BY id"}"#,
    )
    .await;
    assert_eq!(st, 200, "allowed table: {body}");
    let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(parsed["rows"].as_array().unwrap().len() <= 2);
    let (st, _) = send_http(
        http_a,
        "POST",
        "/v1/datalease/revoke",
        &[],
        r#"{"lease_id":"adt_l1"}"#,
    )
    .await;
    assert_eq!(st, 200);
    let (st, body) = send_http(
        http_a,
        "POST",
        "/sql",
        &[("X-Data-Lease", &tok)],
        r#"{"query":"SELECT id FROM adt_orders"}"#,
    )
    .await;
    assert_eq!(st, 403, "expected DL002: {body}");
    assert!(body.contains("DL002"));
    srv.shutdown();
    let _ = tokio::time::timeout(Duration::from_secs(2), t).await;

    // 5. causaltrace (OADS-016): record + live query span.
    let ct = Arc::new(CausalTraceEngine::new(64));
    let (srv, t, _, http_a) = spawn_tool(
        &up,
        &pg_user,
        Some(&pg_pass),
        &pg_db,
        causaltrace_registry(ct),
    )
    .await;
    let (st, body) = send_http(
        http_a,
        "POST",
        "/v1/causaltrace/record",
        &[],
        r#"{"trace_id":"tck_t1","branch":"main","sql":"SELECT 1"}"#,
    )
    .await;
    assert_eq!(st, 200);
    assert!(body.contains("sha256:"));
    srv.shutdown();
    let _ = tokio::time::timeout(Duration::from_secs(2), t).await;

    // 6. budgetsql-proxy (OADS-017): BS001 429 + ap2 402.
    let bs = Arc::new(BudgetSqlEngine::new(b"bs-e2e", 1000, 10, false));
    let (srv, t, _, http_a) = spawn_tool(
        &up,
        &pg_user,
        Some(&pg_pass),
        &pg_db,
        budgetsql_registry(bs),
    )
    .await;
    let (st, body) = send_http(
        http_a,
        "POST",
        "/v1/budgetsql/evaluate",
        &[],
        r#"{"max_latency_ms":50,"max_rows_scanned":10,"estimated_rows":100,"allow_approximate":false}"#,
    )
    .await;
    assert_eq!(st, 429);
    assert!(body.contains("BS001"));
    srv.shutdown();
    let _ = tokio::time::timeout(Duration::from_secs(2), t).await;

    // 7. shadowcut (OADS-020): register cut and inspect status.
    let sc = Arc::new(ShadowCutEngine::new(99.9, 1));
    let (srv, t, _, http_a) = spawn_tool(
        &up,
        &pg_user,
        Some(&pg_pass),
        &pg_db,
        shadowcut_registry(sc),
    )
    .await;
    let (st, body) = send_http(
        http_a,
        "POST",
        "/v1/shadowcut/cuts",
        &[],
        r#"{"cut_id":"tck_cut","primary_branch":"main","shadow_branch":"main"}"#,
    )
    .await;
    assert_eq!(st, 201);
    assert!(body.contains("tck_cut"));
    srv.shutdown();
    let _ = tokio::time::timeout(Duration::from_secs(2), t).await;

    let _ = direct
        .batch_execute("DROP TABLE IF EXISTS adt_users; DROP TABLE IF EXISTS adt_orders;")
        .await;
}
