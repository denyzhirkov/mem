use mem_mcp::MemServer;
use rmcp::ServerHandler;

#[test]
fn server_info_identifies_mem() {
    let info = MemServer::new().get_info();
    assert_eq!(info.server_info.name, "mem");
    assert_eq!(info.server_info.version, env!("CARGO_PKG_VERSION"));
    assert!(info.capabilities.tools.is_some());
}

#[test]
fn tools_carry_annotations() {
    let tools = MemServer::new().tool_router_snapshot();
    let ann = |name: &str| {
        tools
            .iter()
            .find(|t| t.name == name)
            .and_then(|t| t.annotations.clone())
            .unwrap_or_else(|| panic!("tool {name} has no annotations"))
    };

    for name in ["note_list", "note_show", "note_related", "tags_list", "search", "sync_status"] {
        assert_eq!(ann(name).read_only_hint, Some(true), "{name} should be read-only");
    }
    for name in ["note_delete", "note_update", "sync_pull"] {
        let a = ann(name);
        assert_eq!(a.read_only_hint, Some(false), "{name} writes");
        assert_eq!(a.destructive_hint, Some(true), "{name} is destructive");
    }
    for name in ["vault_init", "note_new", "sync_commit", "sync_push", "index_rebuild"] {
        let a = ann(name);
        assert_eq!(a.read_only_hint, Some(false), "{name} writes");
        assert_eq!(a.destructive_hint, Some(false), "{name} is not destructive");
    }
    assert_eq!(ann("index_rebuild").idempotent_hint, Some(true));

    for name in ["note_show", "note_delete", "search"] {
        assert_eq!(ann(name).open_world_hint, Some(false), "{name} is local");
    }
    for name in ["sync_pull", "sync_push"] {
        assert_eq!(ann(name).open_world_hint, Some(true), "{name} talks to a remote");
    }
}

#[test]
fn server_exposes_expected_tools() {
    let server = MemServer::new();
    let tools = server.tool_router_snapshot();

    let names: std::collections::HashSet<&str> = tools.iter().map(|t| t.name.as_ref()).collect();

    for expected in [
        "vault_init",
        "note_new",
        "note_list",
        "note_show",
        "note_update",
        "note_delete",
        "note_related",
        "tags_list",
        "search",
        "sync_status",
        "sync_commit",
        "sync_pull",
        "sync_push",
        "index_rebuild",
    ] {
        assert!(names.contains(expected), "missing tool: {expected}");
    }
}

#[test]
fn all_tools_have_object_output_schema() {
    let server = MemServer::new();
    for t in server.tool_router_snapshot() {
        let schema = t
            .output_schema
            .as_ref()
            .unwrap_or_else(|| panic!("tool {} has no output_schema", t.name));
        let ty = schema.get("type").and_then(|v| v.as_str());
        assert_eq!(
            ty,
            Some("object"),
            "tool {} outputSchema missing type:object; got {}",
            t.name,
            serde_json::to_string(schema).unwrap()
        );
    }
}
