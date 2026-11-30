use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use mem_domain::{Note, NoteId};
use mem_index::db::{IndexDb, IndexError};
use mem_parser::{extract_links, extract_tags};
use mem_storage::storage::{
    Frontmatter, format_frontmatter, parse_frontmatter, set_frontmatter_keys, strip_frontmatter,
};
use rusqlite::ErrorCode;

use crate::error::{CoreError, Result};
use crate::types::RebuildStats;
use crate::vault::{config, open_db};

/// Rebuild the index from the Markdown files under the vault's notes dir.
///
/// Afterwards the index holds exactly the notes on disk. Files without a usable
/// frontmatter id, or repeating an id another file keeps, are adopted: they get a
/// fresh id written into their frontmatter. Unreadable files are reported in
/// `skipped`. The index is replaced in a single transaction, so a failure leaves
/// the previous index untouched; an index that is not a readable database is
/// recreated from scratch.
pub fn rebuild(vault: &Path) -> Result<RebuildStats> {
    let cfg = config(vault)?;
    let (mut db, old) = open_with_rows(vault)?;

    let mut stats = RebuildStats::default();
    let mut paths = Vec::new();
    collect_md(&vault.join(&cfg.notes_dir), &mut paths, &mut stats.skipped)?;
    paths.sort();

    let mut files = Vec::new();
    for path in paths {
        match scan(&path) {
            Ok(file) => files.push(file),
            Err(e) => stats.skipped.push(format!("{}: {}", path.display(), e)),
        }
    }

    let owners = id_owners(&files, &old);
    let mut entries = Vec::new();
    for (i, file) in files.iter().enumerate() {
        let id = file.id().filter(|id| owners.get(id) == Some(&i));
        match build_note(file, id, &old) {
            Ok((note, content, adopted)) => {
                stats.adopted += usize::from(adopted);
                entries.push((note, content));
            }
            Err(e) => stats.skipped.push(format!("{}: {}", file.path.display(), e)),
        }
    }

    let live: HashSet<&str> = entries.iter().map(|(n, _)| n.id.0.as_str()).collect();
    stats.removed = old
        .iter()
        .filter(|(id, row)| !live.contains(id.as_str()) && !Path::new(&row.path).exists())
        .count();
    stats.indexed = entries.len();
    if let Err(e) = db.replace_all(&entries) {
        let e = CoreError::from(e);
        if !is_corrupt(&e) {
            return Err(e);
        }
        // Corruption that only shows up on write: same recovery as at open time.
        drop(db);
        recreate_db(vault)?.replace_all(&entries)?;
    }
    Ok(stats)
}

struct OldRow {
    archived: bool,
    updated_at: Option<DateTime<Utc>>,
    path: String,
}

struct Scanned {
    path: PathBuf,
    /// File content without a leading BOM.
    raw: String,
    fm: Option<Frontmatter>,
    mtime: DateTime<Utc>,
    symlink: bool,
}

impl Scanned {
    fn id(&self) -> Option<&str> {
        self.fm.as_ref().and_then(|fm| fm.id.as_deref())
    }
}

/// Open the index and read its rows. An index that is not a database (or is
/// corrupt) is deleted and recreated, losing only the archived carry-over.
fn open_with_rows(vault: &Path) -> Result<(IndexDb, HashMap<String, OldRow>)> {
    let attempt = open_db(vault).and_then(|db| {
        let rows = indexed_rows(&db)?;
        Ok((db, rows))
    });
    match attempt {
        Err(e) if is_corrupt(&e) => Ok((recreate_db(vault)?, HashMap::new())),
        other => other,
    }
}

/// Delete the index files and open a fresh, empty index. Callers must have
/// dropped their own connection first.
fn recreate_db(vault: &Path) -> Result<IndexDb> {
    for suffix in ["", "-wal", "-shm"] {
        let _ = fs::remove_file(vault.join(".mem").join(format!("index.sqlite{}", suffix)));
    }
    open_db(vault)
}

fn is_corrupt(e: &CoreError) -> bool {
    let sqlite = match e {
        CoreError::Sqlite(e) | CoreError::Index(IndexError::Sqlite(e)) => e,
        _ => return false,
    };
    matches!(
        sqlite.sqlite_error_code(),
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
    )
}

fn indexed_rows(db: &IndexDb) -> Result<HashMap<String, OldRow>> {
    let mut stmt = db.conn().prepare("SELECT id, archived, updated_at, path FROM notes")?;
    let rows = stmt.query_map([], |row| {
        let updated_at: String = row.get(2)?;
        Ok((
            row.get(0)?,
            OldRow {
                archived: row.get(1)?,
                updated_at: DateTime::parse_from_rfc3339(&updated_at)
                    .ok()
                    .map(|d| d.with_timezone(&Utc)),
                path: row.get(3)?,
            },
        ))
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

/// Recursively collect `.md` files, skipping hidden entries. Only an unreadable
/// root is fatal; unreadable subdirectories are reported in `skipped`.
fn collect_md(dir: &Path, out: &mut Vec<PathBuf>, skipped: &mut Vec<String>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            if let Err(e) = collect_md(&path, out, skipped) {
                skipped.push(format!("{}: {}", path.display(), e));
            }
        } else if path.extension().is_some_and(|ext| ext == "md") {
            out.push(path);
        }
    }
    Ok(())
}

fn scan(path: &Path) -> Result<Scanned> {
    let raw = fs::read_to_string(path)?;
    let raw = match raw.strip_prefix('\u{FEFF}') {
        Some(rest) => rest.to_string(),
        None => raw,
    };
    Ok(Scanned {
        path: path.to_path_buf(),
        fm: parse_frontmatter(&raw),
        raw,
        mtime: fs::metadata(path)?.modified()?.into(),
        symlink: fs::symlink_metadata(path)?.file_type().is_symlink(),
    })
}

/// Which file keeps each id: the one at the old index row's path, otherwise the
/// first in path order. Other files carrying the same id (copies) are adopted.
fn id_owners<'a>(files: &'a [Scanned], old: &HashMap<String, OldRow>) -> HashMap<&'a str, usize> {
    let mut owners = HashMap::new();
    for (i, file) in files.iter().enumerate() {
        let Some(id) = file.id() else { continue };
        let at_old_path = old
            .get(id)
            .is_some_and(|row| Path::new(&row.path) == file.path);
        match owners.entry(id) {
            Entry::Vacant(e) => {
                e.insert(i);
            }
            Entry::Occupied(mut e) if at_old_path => {
                e.insert(i);
            }
            Entry::Occupied(_) => {}
        }
    }
    owners
}

/// Build the index entry for one file (adopting it when `id` is `None`);
/// returns (note, content without frontmatter, adopted).
fn build_note(
    file: &Scanned,
    id: Option<&str>,
    old: &HashMap<String, OldRow>,
) -> Result<(Note, String, bool)> {
    let fm = file.fm.clone().unwrap_or_default();
    let content = strip_frontmatter(&file.raw);
    let stem = file
        .path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let updated_at = fm.updated_at.unwrap_or(file.mtime);

    // `write_note` never writes `archived: false`, so a missing flag only means
    // "unchanged" when the file is not newer than the index row (e.g. not an
    // unarchive synced from another device).
    let archived = fm
        .archived
        .or_else(|| {
            let row = old.get(id?)?;
            row.updated_at
                .is_none_or(|t| updated_at <= t)
                .then_some(row.archived)
        })
        .unwrap_or(false);

    let note = Note {
        id: id.map(|s| NoteId(s.to_string())).unwrap_or_default(),
        title: fm
            .title
            .clone()
            .or_else(|| first_heading(&content))
            .unwrap_or_else(|| stem.clone()),
        slug: slug_from_stem(&stem),
        path: file.path.to_string_lossy().to_string(),
        created_at: fm.created_at.unwrap_or(file.mtime),
        updated_at,
        tags: extract_tags(&content),
        outgoing_links: extract_links(&content),
        content_hash: "empty".to_string(),
        archived,
    };

    let adopted = id.is_none();
    if adopted {
        adopt(file, &note)?;
    }
    Ok((note, content, adopted))
}

/// Write the note's id (and any missing metadata) into the file. An existing
/// frontmatter block keeps all its lines; otherwise ours is prepended to the
/// untouched content.
fn adopt(file: &Scanned, note: &Note) -> Result<()> {
    if file.symlink {
        return Err(CoreError::InvalidInput(
            "symlink without a usable id is not adopted".into(),
        ));
    }
    let updated = file.fm.as_ref().and_then(|fm| {
        let mut keys = vec![("id", note.id.0.clone())];
        if fm.title.is_none() {
            keys.push(("title", note.title.replace(['\r', '\n'], " ")));
        }
        if fm.created_at.is_none() {
            keys.push(("created_at", note.created_at.to_rfc3339()));
        }
        if fm.updated_at.is_none() {
            keys.push(("updated_at", note.updated_at.to_rfc3339()));
        }
        set_frontmatter_keys(&file.raw, &keys)
    });
    let contents = updated.unwrap_or_else(|| format!("{}{}", format_frontmatter(note), file.raw));
    replace_file(&file.path, &contents, &note.id.0)
}

/// Replace `path` atomically via a fresh hidden temp file (named with the
/// unique `tag`) that takes over the original's permissions.
fn replace_file(path: &Path, contents: &str, tag: &str) -> Result<()> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(".{}.{}.tmp", name, tag));
    let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let written = (|| -> std::io::Result<()> {
        f.write_all(contents.as_bytes())?;
        f.sync_all()?;
        fs::set_permissions(&tmp, fs::metadata(path)?.permissions())?;
        fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(written?)
}

fn first_heading(content: &str) -> Option<String> {
    content
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

/// File names are `YYYY-MM-DD-<slug>.md`; the slug may carry a collision suffix,
/// so it is taken from the name rather than re-derived from the title.
fn slug_from_stem(stem: &str) -> String {
    let b = stem.as_bytes();
    let dated = b.len() > 11
        && b[..11].iter().enumerate().all(|(i, c)| match i {
            4 | 7 | 10 => *c == b'-',
            _ => c.is_ascii_digit(),
        });
    if dated { stem[11..].to_string() } else { stem.to_string() }
}
