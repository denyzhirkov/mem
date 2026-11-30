//! Drives the server in-process over newline-delimited JSON-RPC, as a stdio
//! client would, and asserts on the raw wire shape.

use mem_mcp::MemServer;
use rmcp::ServiceExt;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines, ReadHalf, WriteHalf};

struct Client {
    tx: WriteHalf<DuplexStream>,
    rx: Lines<BufReader<ReadHalf<DuplexStream>>>,
    next_id: u64,
}

impl Client {
    async fn start() -> Self {
        let (client_io, server_io) = tokio::io::duplex(64 * 1024);
        tokio::spawn(async move {
            let service = MemServer::new().serve(tokio::io::split(server_io)).await?;
            service.waiting().await?;
            anyhow::Ok(())
        });
        let (rx, tx) = tokio::io::split(client_io);
        Self {
            tx,
            rx: BufReader::new(rx).lines(),
            next_id: 1,
        }
    }

    async fn send(&mut self, msg: Value) {
        let mut line = serde_json::to_vec(&msg).unwrap();
        line.push(b'\n');
        self.tx.write_all(&line).await.unwrap();
    }

    async fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await;
        loop {
            let line = self.rx.next_line().await.unwrap().expect("server closed stream");
            let msg: Value = serde_json::from_str(&line).unwrap();
            if msg.get("id") == Some(&json!(id)) {
                return msg;
            }
        }
    }

    async fn call_tool(&mut self, name: &str, arguments: Value) -> Value {
        let resp = self
            .request("tools/call", json!({"name": name, "arguments": arguments}))
            .await;
        assert!(resp.get("error").is_none(), "unexpected JSON-RPC error: {resp}");
        resp["result"].clone()
    }
}

async fn initialized_client() -> (Client, Value) {
    let mut c = Client::start().await;
    let init = c
        .request(
            "initialize",
            json!({
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "wire-test", "version": "0"}
            }),
        )
        .await;
    c.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
        .await;
    (c, init["result"].clone())
}

#[tokio::test]
async fn initialize_reports_server_identity_and_current_protocol() {
    let (_c, init) = initialized_client().await;
    assert_eq!(init["serverInfo"]["name"], "mem");
    assert_eq!(init["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(init["protocolVersion"], "2025-11-25");
}

#[tokio::test]
async fn tool_failure_is_error_result_and_success_is_structured() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault");
    let (mut c, _) = initialized_client().await;

    let init = c.call_tool("vault_init", json!({"path": vault})).await;
    assert_ne!(init["isError"], json!(true), "vault_init failed: {init}");

    let created = c
        .call_tool("note_new", json!({"title": "Hello wire", "vault_path": vault}))
        .await;
    assert_ne!(created["isError"], json!(true), "note_new failed: {created}");
    let sc = &created["structuredContent"];
    for key in ["id", "slug", "path"] {
        assert!(sc.get(key).is_some(), "structuredContent missing {key}: {created}");
    }

    let missing = c
        .call_tool("note_show", json!({"id_or_slug": "no-such-note", "vault_path": vault}))
        .await;
    assert_eq!(missing["isError"], json!(true), "{missing}");
    let text = missing["content"][0]["text"].as_str().unwrap_or_default();
    assert!(text.to_lowercase().contains("not found"), "{missing}");
}

#[tokio::test]
async fn missing_argument_is_error_result() {
    let (mut c, _) = initialized_client().await;
    let res = c.call_tool("note_new", json!({})).await;
    assert_eq!(res["isError"], json!(true), "{res}");
    let text = res["content"][0]["text"].as_str().unwrap_or_default();
    assert!(text.contains("failed to deserialize parameters"), "{res}");
}

#[tokio::test]
async fn not_a_vault_is_error_result() {
    let dir = tempfile::tempdir().unwrap();
    let (mut c, _) = initialized_client().await;
    let res = c.call_tool("note_list", json!({"vault_path": dir.path()})).await;
    assert_eq!(res["isError"], json!(true), "{res}");
    let text = res["content"][0]["text"].as_str().unwrap_or_default();
    assert!(text.contains("Not a mem vault"), "{res}");
}

#[tokio::test]
async fn unknown_tool_stays_a_protocol_error() {
    let (mut c, _) = initialized_client().await;
    let resp = c
        .request("tools/call", json!({"name": "no_such_tool", "arguments": {}}))
        .await;
    assert!(resp.get("error").is_some(), "expected JSON-RPC error: {resp}");
}
