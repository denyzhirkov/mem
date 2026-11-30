# MCP integration

`mem-mcp` is a [Model Context Protocol](https://modelcontextprotocol.io) server
that exposes your mem vault to MCP-aware AI clients (Claude Desktop, Claude
Code, Cursor, etc.). It speaks JSON-RPC over stdio and delegates every tool
call to `mem-core` — the same library the CLI and desktop app use.

## Install

`mem-mcp` ships alongside `mem` in releases. The installer picks up both:

```sh
curl -fsSL https://raw.githubusercontent.com/denyzhirkov/mem/master/scripts/install.sh | sh
```

Build from source:

```sh
cargo build --release -p mem-mcp
# binary at target/release/mem-mcp
```

## Vault resolution

Each tool accepts an optional `vault_path`. When omitted, the server resolves
the vault in this order:

1. `MEM_VAULT` environment variable
2. Default global vault — `~/.mem-vault` (on macOS: `/Users/<you>/.mem-vault`)

If you use the default location, you don't need to set anything. `MEM_VAULT`
is only required when your vault lives somewhere else.

The server is non-interactive — if no vault can be found, the tool call
returns an error result (see [Errors](#errors)).

## Client configuration

### Claude Desktop / Claude Code

Add to `~/.claude.json` (or your project-scoped equivalent):

```json
{
  "mcpServers": {
    "mem": {
      "type": "stdio",
      "command": "mem-mcp"
    }
  }
}
```

Add `"env": { "MEM_VAULT": "/absolute/path/to/vault" }` only if your vault
isn't at the default `~/.mem-vault`.

### Cursor

`~/.cursor/mcp.json`:

```json
{
  "mcpServers": {
    "mem": {
      "type": "stdio",
      "command": "mem-mcp"
    }
  }
}
```

## Tools

| Tool | Purpose |
|------|---------|
| `vault_init` | Initialize a new vault (needs `path`). |
| `note_new` | Create a note from a title and optional body. |
| `note_list` | List notes; filter by `tag`; `include_archived`, `only_archived`, `limit`. |
| `note_show` | Show note by id or slug; `raw=true` for file with frontmatter. |
| `note_update` | Update title / replace body / append / archive / unarchive. Renames the file on slug change. |
| `note_delete` | Delete a note and its index entry. |
| `note_related` | Notes sharing tags with the given one, ranked by overlap. |
| `tags_list` | All tags in the vault with note counts, most-used first. |
| `search` | Full-text search. Prefix with `#` for exact tag search. |
| `sync_status` | Git status of the vault. |
| `sync_commit` | Stage and commit all changes with a message. |
| `sync_pull` | `git pull --rebase`. |
| `sync_push` | `git push`. |
| `index_rebuild` | Rebuild the SQLite index from the Markdown files; returns `{ indexed, adopted, removed, skipped }`. Files without a frontmatter id get one written into them. |

All tools return structured JSON (`structuredContent`, described by each
tool's `outputSchema`) that mirrors `mem-core` types; list results are wrapped
as `{ "items": [...] }`. Each tool carries a `title` and annotations:
`note_list`, `note_show`, `note_related`, `tags_list`, `search` and
`sync_status` are `readOnlyHint`; `note_delete`, `note_update` (replacing the
body or renaming overwrites existing content) and `sync_pull` (`git pull
--rebase` applies remote deletions) are `destructiveHint`; `vault_init`,
`note_new`, `sync_commit`, `sync_push` and `index_rebuild` only add. `index_rebuild`,
`sync_pull` and `sync_push` are also `idempotentHint`. `sync_pull` and
`sync_push` reach a git remote (`openWorldHint: true`); every other tool
declares `openWorldHint: false`, since it touches only the local vault.

## Errors

Failures while running a tool — note not found, invalid input, no vault or
not a vault, not a git repository, git sync errors — come back as a normal
`tools/call` result with `isError: true` and the message as text content, so
the model can read it and correct itself:

```json
{"content": [{"type": "text", "text": "Note not found: nope"}], "isError": true}
```

Arguments that don't match the tool's input schema (e.g. a missing required
field) are reported the same way, per MCP 2025-11-25. Only protocol-level
problems, such as an unknown tool name, are JSON-RPC errors.

## Protocol

The server identifies itself as `mem` with the release version and uses the
official Rust MCP SDK (`rmcp`). It accepts any protocol version the SDK knows
that still has an `initialize` handshake, echoing the client's requested
version; newer or unknown requests fall back to `2025-11-25`.

## Logging

The server writes logs to stderr (JSON-RPC uses stdout). Tune verbosity with
`MEM_MCP_LOG` (accepts `tracing_subscriber::EnvFilter` syntax):

```sh
MEM_MCP_LOG=debug mem-mcp
```
