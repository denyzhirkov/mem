use std::path::{Path, PathBuf};

use mem_core::types::{ListParams, RelatedParams, SearchParams, ShowParams, UpdateParams};
use mem_core::{note, search, sync, tags, vault, CoreError};

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_handler, tool_router, ServerHandler};

use crate::params::*;

#[derive(Clone)]
pub struct MemServer {
    tool_router: ToolRouter<Self>,
}

impl MemServer {
    pub fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
        }
    }

    fn resolve(explicit: Option<&Path>) -> Result<PathBuf, String> {
        vault::resolve_vault(explicit).map_err(tool_error)
    }

    /// Snapshot of all registered tool definitions. Useful for tests and
    /// debugging tool schemas without spinning up a transport.
    pub fn tool_router_snapshot(&self) -> Vec<rmcp::model::Tool> {
        self.tool_router.list_all()
    }
}

impl Default for MemServer {
    fn default() -> Self {
        Self::new()
    }
}

#[tool_router]
impl MemServer {
    #[tool(
        name = "vault_init",
        title = "Initialize vault",
        description = "Initialize a new mem vault at the given path.",
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn vault_init(
        &self,
        Parameters(VaultInitArgs { path, name }): Parameters<VaultInitArgs>,
    ) -> Result<Json<mem_core::VaultInfo>, String> {
        vault::init(&path, name).map(Json).map_err(tool_error)
    }

    #[tool(
        name = "note_new",
        title = "Create note",
        description = "Create a new note with the given title and optional body.",
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn note_new(
        &self,
        Parameters(args): Parameters<NoteNewArgs>,
    ) -> Result<Json<mem_core::NoteRef>, String> {
        let v = Self::resolve(args.vault_path.as_deref())?;
        note::new(&v, &args.title, args.body.as_deref())
            .map(Json)
            .map_err(tool_error)
    }

    #[tool(
        name = "note_list",
        title = "List notes",
        description = "List notes in the vault, newest first. Optional tag filter.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn note_list(
        &self,
        Parameters(args): Parameters<NoteListArgs>,
    ) -> Result<Json<ListResponse<mem_core::NoteRef>>, String> {
        let v = Self::resolve(args.vault_path.as_deref())?;
        note::list(
            &v,
            ListParams {
                include_archived: args.include_archived,
                only_archived: args.only_archived,
                tag: args.tag,
                limit: args.limit,
            },
        )
        .map(|items| Json(ListResponse::new(items)))
        .map_err(tool_error)
    }

    #[tool(
        name = "note_related",
        title = "Related notes",
        description = "Find notes related to the given one by shared tags, ranked by overlap.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn note_related(
        &self,
        Parameters(args): Parameters<NoteRelatedArgs>,
    ) -> Result<Json<ListResponse<mem_core::NoteRef>>, String> {
        let v = Self::resolve(args.vault_path.as_deref())?;
        note::related(
            &v,
            RelatedParams {
                id_or_slug: args.id_or_slug,
                limit: args.limit,
            },
        )
        .map(|items| Json(ListResponse::new(items)))
        .map_err(tool_error)
    }

    #[tool(
        name = "tags_list",
        title = "List tags",
        description = "List all tags in the vault with note counts, most-used first.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn tags_list(
        &self,
        Parameters(args): Parameters<VaultRef>,
    ) -> Result<Json<ListResponse<mem_core::TagInfo>>, String> {
        let v = Self::resolve(args.vault_path.as_deref())?;
        tags::list(&v)
            .map(|items| Json(ListResponse::new(items)))
            .map_err(tool_error)
    }

    #[tool(
        name = "note_show",
        title = "Show note",
        description = "Show a note by id or slug. Returns parsed body by default; set raw=true for the full file with frontmatter.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn note_show(
        &self,
        Parameters(args): Parameters<NoteShowArgs>,
    ) -> Result<Json<mem_core::NoteView>, String> {
        let v = Self::resolve(args.vault_path.as_deref())?;
        note::show(
            &v,
            ShowParams {
                id_or_slug: args.id_or_slug,
                raw: args.raw,
            },
        )
        .map(Json)
        .map_err(tool_error)
    }

    #[tool(
        name = "note_update",
        title = "Update note",
        description = "Update a note. Provide at least one of: title, body, append, archive, unarchive.",
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn note_update(
        &self,
        Parameters(args): Parameters<NoteUpdateArgs>,
    ) -> Result<Json<mem_core::NoteRef>, String> {
        let v = Self::resolve(args.vault_path.as_deref())?;
        note::update(
            &v,
            UpdateParams {
                id_or_slug: args.id_or_slug,
                title: args.title,
                body: args.body,
                append: args.append,
                archive: args.archive,
                unarchive: args.unarchive,
            },
        )
        .map(Json)
        .map_err(tool_error)
    }

    #[tool(
        name = "note_delete",
        title = "Delete note",
        description = "Delete a note by id or slug.",
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn note_delete(
        &self,
        Parameters(args): Parameters<NoteDeleteArgs>,
    ) -> Result<Json<OkResponse>, String> {
        let v = Self::resolve(args.vault_path.as_deref())?;
        note::delete(&v, &args.id_or_slug).map_err(tool_error)?;
        Ok(Json(OkResponse { ok: true }))
    }

    #[tool(
        name = "search",
        title = "Search notes",
        description = "Search notes. Prefix the query with `#` for exact tag search.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn search(
        &self,
        Parameters(args): Parameters<SearchArgs>,
    ) -> Result<Json<ListResponse<mem_core::SearchHit>>, String> {
        let v = Self::resolve(args.vault_path.as_deref())?;
        search::run(
            &v,
            SearchParams {
                query: args.query,
                limit: args.limit,
            },
        )
        .map(|items| Json(ListResponse::new(items)))
        .map_err(tool_error)
    }

    #[tool(
        name = "sync_status",
        title = "Sync status",
        description = "Show git status of the vault.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn sync_status(
        &self,
        Parameters(args): Parameters<VaultRef>,
    ) -> Result<Json<mem_core::SyncStatusInfo>, String> {
        let v = Self::resolve(args.vault_path.as_deref())?;
        sync::status(&v).map(Json).map_err(tool_error)
    }

    #[tool(
        name = "sync_commit",
        title = "Commit changes",
        description = "Commit all changes in the vault.",
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn sync_commit(
        &self,
        Parameters(args): Parameters<SyncCommitArgs>,
    ) -> Result<Json<OkResponse>, String> {
        let v = Self::resolve(args.vault_path.as_deref())?;
        sync::commit(&v, &args.message).map_err(tool_error)?;
        Ok(Json(OkResponse { ok: true }))
    }

    #[tool(
        name = "sync_pull",
        title = "Pull from remote",
        description = "Pull changes from the remote.",
        annotations(read_only_hint = false, destructive_hint = true, idempotent_hint = true, open_world_hint = true)
    )]
    async fn sync_pull(
        &self,
        Parameters(args): Parameters<VaultRef>,
    ) -> Result<Json<OutputResponse>, String> {
        let v = Self::resolve(args.vault_path.as_deref())?;
        let out = sync::pull(&v).map_err(tool_error)?;
        Ok(Json(OutputResponse { output: out }))
    }

    #[tool(
        name = "sync_push",
        title = "Push to remote",
        description = "Push changes to the remote.",
        annotations(read_only_hint = false, destructive_hint = false, idempotent_hint = true, open_world_hint = true)
    )]
    async fn sync_push(
        &self,
        Parameters(args): Parameters<VaultRef>,
    ) -> Result<Json<OutputResponse>, String> {
        let v = Self::resolve(args.vault_path.as_deref())?;
        let out = sync::push(&v).map_err(tool_error)?;
        Ok(Json(OutputResponse { output: out }))
    }

    #[tool(
        name = "index_rebuild",
        title = "Rebuild index",
        description = "Rebuild the SQLite index from the Markdown files. Files without a frontmatter id get one written into them.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn index_rebuild(
        &self,
        Parameters(args): Parameters<VaultRef>,
    ) -> Result<Json<mem_core::RebuildStats>, String> {
        let v = Self::resolve(args.vault_path.as_deref())?;
        mem_core::index::rebuild(&v).map(Json).map_err(tool_error)
    }
}

#[tool_handler(
    router = self.tool_router,
    name = "mem",
    instructions = "mem — local-first Markdown knowledge base. Tools manage notes, search, and git sync. \
                    Tools accept an optional `vault_path`; when omitted, the server uses `MEM_VAULT` env \
                    or the default global vault at `~/.mem-vault`."
)]
impl ServerHandler for MemServer {}

/// A tool's `Err` branch becomes a `tools/call` result with `isError: true` and
/// this message as text content, so the model can read it and retry — unlike a
/// JSON-RPC error, which clients surface as a transport failure.
fn tool_error(err: CoreError) -> String {
    err.to_string()
}
