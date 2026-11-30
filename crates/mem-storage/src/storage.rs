use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;
use mem_domain::{Note, VaultConfig};
use chrono::{DateTime, Utc};

#[derive(Error, Debug)]
pub enum StorageError {
    #[error("IO Error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid Path: {0}")]
    InvalidPath(String),
}

/// Helper to get the canonical path for a note
pub fn get_note_path(vault_path: &Path, config: &VaultConfig, note: &Note) -> PathBuf {
    // Basic format: vault/notes/<year>/YYYY-MM-DD-slug.md
    let year = note.created_at.format("%Y").to_string();
    let date_prefix = note.created_at.format("%Y-%m-%d").to_string();
    let filename = format!("{}-{}.md", date_prefix, note.slug);
    
    // In MVP, we can just put everything in the notes directory, or under year.
    // The prompt suggested: notes/2026/2026-03-11-my-note.md
    vault_path
        .join(&config.notes_dir)
        .join(year)
        .join(filename)
}

/// Writes the markdown content to the appropriate file
pub fn write_note(vault_path: &Path, config: &VaultConfig, note: &mut Note, content: &str) -> Result<PathBuf, StorageError> {
    write_note_from(vault_path, config, note, content, None)
}

/// Like [`write_note`], but when the note moves to a new path, `keep_frontmatter_from`
/// names its previous file so foreign frontmatter lines travel with it.
pub fn write_note_from(
    vault_path: &Path,
    config: &VaultConfig,
    note: &mut Note,
    content: &str,
    keep_frontmatter_from: Option<&Path>,
) -> Result<PathBuf, StorageError> {
    note.updated_at = Utc::now();
    let mut file_path = PathBuf::from(&note.path);
    
    // If path is empty, it's a new note, generate path
    if file_path.as_os_str().is_empty() {
        // Never claim an existing file: suffix the slug (and keep it in sync) until free.
        let base_slug = note.slug.clone();
        file_path = get_note_path(vault_path, config, note);
        let mut n = 2;
        while file_path.exists() {
            note.slug = format!("{}-{}", base_slug, n);
            file_path = get_note_path(vault_path, config, note);
            n += 1;
        }
        note.path = file_path.to_string_lossy().to_string();
    }

    if let Some(parent) = file_path.parent()
        && !parent.exists() {
            fs::create_dir_all(parent)?;
        }

    // Lines an external editor put into the frontmatter are not ours to drop.
    let foreign = fs::read_to_string(keep_frontmatter_from.unwrap_or(&file_path))
        .map(|raw| foreign_frontmatter_lines(&raw))
        .unwrap_or_default();
    let own = format_frontmatter(note);
    let head = own.strip_suffix("---\n\n").unwrap_or(&own);
    let full_content = format!("{}{}---\n\n{}", head, foreign, content);
    fs::write(&file_path, full_content)?;

    Ok(file_path)
}

/// Reads the raw file content (including frontmatter)
pub fn read_note_raw(path: &Path) -> Result<String, StorageError> {
    if !path.exists() {
        return Err(StorageError::InvalidPath(path.to_string_lossy().to_string()));
    }
    let content = fs::read_to_string(path)?;
    Ok(content)
}

/// Reads note content stripping YAML frontmatter
pub fn read_note_content(path: &Path) -> Result<String, StorageError> {
    let raw = read_note_raw(path)?;
    Ok(strip_frontmatter(&raw))
}

/// Frontmatter block as `write_note` writes it, including the blank line after it.
/// `archived` is emitted only when set, so files without it stay valid.
pub fn format_frontmatter(note: &Note) -> String {
    format!(
        "---\nid: {}\ntitle: {}\ncreated_at: {}\nupdated_at: {}\ntags: [{}]\n{}---\n\n",
        note.id.0,
        // A line break would end the frontmatter line and make the block unparsable.
        note.title.replace(['\r', '\n'], " "),
        note.created_at.to_rfc3339(),
        note.updated_at.to_rfc3339(),
        note.tags.join(", "),
        if note.archived { "archived: true\n" } else { "" }
    )
}

/// Fields recognised in a note's frontmatter; absent or unparsable ones are `None`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Frontmatter {
    pub id: Option<String>,
    pub title: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub archived: Option<bool>,
}

/// Parse the frontmatter block, or `None` if the content has none.
/// Line-based, not YAML: titles are written unquoted and may contain `:`.
pub fn parse_frontmatter(content: &str) -> Option<Frontmatter> {
    let content = without_bom(content);
    let (start, end, _) = frontmatter_bounds(content)?;
    let ts = |v: &str| {
        DateTime::parse_from_rfc3339(v)
            .ok()
            .map(|d| d.with_timezone(&Utc))
    };
    let mut fm = Frontmatter::default();
    for line in content[start..end].lines() {
        let Some((key, raw_value)) = line.split_once(':') else {
            continue;
        };
        let raw_value = raw_value.trim_end_matches('\r');
        let value = raw_value.trim();
        match key {
            "id" if !value.is_empty() => fm.id = Some(value.to_string()),
            "title" => {
                // Keep the title verbatim apart from the one separator space.
                let title = raw_value.strip_prefix(' ').unwrap_or(raw_value);
                fm.title = (!title.trim().is_empty()).then(|| title.to_string());
            }
            "created_at" => fm.created_at = ts(value),
            "updated_at" => fm.updated_at = ts(value),
            // An unrecognised value is no flag at all, not an explicit `false`.
            "archived" => {
                fm.archived = match value.to_ascii_lowercase().as_str() {
                    "true" | "yes" | "1" => Some(true),
                    "false" | "no" | "0" => Some(false),
                    _ => None,
                }
            }
            _ => {}
        }
    }
    Some(fm)
}

/// Set `key: value` lines in the frontmatter block: lines with the same key are
/// replaced, missing keys are inserted at the top of the block, every other byte
/// is kept. A leading BOM is dropped. `None` if the content has no frontmatter.
pub fn set_frontmatter_keys(content: &str, keys: &[(&str, String)]) -> Option<String> {
    let content = without_bom(content);
    let (start, end, _) = frontmatter_bounds(content)?;
    let block = &content[start..end];
    let eol = if content[..start].ends_with("\r\n") { "\r\n" } else { "\n" };
    let mut found = vec![false; keys.len()];
    let mut body = String::with_capacity(block.len());
    for line in block.split_inclusive('\n') {
        let key = line.split_once(':').map(|(k, _)| k);
        match keys.iter().position(|(k, _)| Some(*k) == key) {
            Some(i) => {
                found[i] = true;
                body.push_str(&format!("{}: {}{}", keys[i].0, keys[i].1, eol));
            }
            None => body.push_str(line),
        }
    }
    let mut out = String::with_capacity(content.len() + 128);
    out.push_str(&content[..start]);
    for ((k, v), _) in keys.iter().zip(&found).filter(|(_, f)| !**f) {
        out.push_str(&format!("{}: {}{}", k, v, eol));
    }
    out.push_str(&body);
    out.push_str(&content[end..]);
    Some(out)
}

const OWN_KEYS: [&str; 6] = ["id", "title", "created_at", "updated_at", "tags", "archived"];

/// Frontmatter lines of `raw` that `format_frontmatter` does not produce, each
/// newline-terminated.
fn foreign_frontmatter_lines(raw: &str) -> String {
    let content = without_bom(raw);
    let Some((start, end, _)) = frontmatter_bounds(content) else {
        return String::new();
    };
    let mut out = String::new();
    let mut in_own_list = false;
    for line in content[start..end].lines() {
        let continuation = line.starts_with([' ', '\t']) || line.starts_with("- ");
        let own = !continuation
            && line.split_once(':').is_some_and(|(k, _)| OWN_KEYS.contains(&k));
        if !continuation {
            // Only a value-less `tags:` owns the list under it; we rewrite tags anyway.
            in_own_list = own && line.trim_end() == "tags:";
        }
        if !own && !(continuation && in_own_list) && !line.trim().is_empty() {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn without_bom(content: &str) -> &str {
    content.strip_prefix('\u{FEFF}').unwrap_or(content)
}

/// Locate a frontmatter block: the content must start with a `---` line and the
/// block ends at the first line that is exactly `---`. A block whose first line
/// starts with `id: ` is ours (whatever an external editor did inside it);
/// otherwise every non-empty line must be a `key:` line, an indented continuation
/// or a `- item` line, so text between two Markdown rules is not mistaken for it.
/// Returns (block start, closing fence start, text start after the fence line).
fn frontmatter_bounds(content: &str) -> Option<(usize, usize, usize)> {
    let start = content
        .strip_prefix("---\n")
        .or_else(|| content.strip_prefix("---\r\n"))
        .map(|rest| content.len() - rest.len())?;
    let mut pos = start;
    while pos < content.len() {
        let next = content[pos..].find('\n').map_or(content.len(), |i| pos + i + 1);
        if content[pos..next].trim_end_matches(['\n', '\r']) == "---" {
            let block = &content[start..pos];
            let ours = block.starts_with("id: ");
            let lines = block.lines().map(|l| l.trim_end_matches('\r'));
            return (ours || lines.filter(|l| !l.trim().is_empty()).all(is_property_line))
                .then_some((start, pos, next));
        }
        pos = next;
    }
    None
}

fn is_property_line(line: &str) -> bool {
    if line.starts_with([' ', '\t']) || line.starts_with("- ") {
        return true;
    }
    line.split_once(':').is_some_and(|(key, value)| {
        !key.trim().is_empty()
            && !key.starts_with('#')
            && (value.is_empty() || value.starts_with([' ', '\t']))
    })
}

/// Strip YAML frontmatter (--- ... ---) from content
pub fn strip_frontmatter(content: &str) -> String {
    let content = without_bom(content);
    match frontmatter_bounds(content) {
        // Strip leading newlines after frontmatter
        Some((_, _, rest)) => content[rest..].trim_start_matches('\n').to_string(),
        None => content.to_string(),
    }
}

/// Deletes a note file
pub fn delete_note(path: &Path) -> Result<(), StorageError> {
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_frontmatter_line_based() {
        let raw = "---\nid: 01ABC\ntitle:  Re: plan: v2 \ncreated_at: 2026-01-02T03:04:05+00:00\nupdated_at: bad\ntags: [a]\narchived: True\n---\n\n# Re: plan: v2\n";
        let fm = parse_frontmatter(raw).unwrap();
        assert_eq!(fm.id.as_deref(), Some("01ABC"));
        assert_eq!(fm.title.as_deref(), Some(" Re: plan: v2 "));
        assert!(fm.created_at.is_some());
        assert_eq!(fm.updated_at, None);
        assert_eq!(fm.archived, Some(true));
        assert_eq!(strip_frontmatter(raw), "# Re: plan: v2\n");
        assert_eq!(parse_frontmatter("# no frontmatter\n"), None);

        let flag = |v: &str| parse_frontmatter(&format!("---\narchived: {}\n---\n", v)).unwrap().archived;
        assert_eq!(flag("yes"), Some(true));
        assert_eq!(flag("1"), Some(true));
        assert_eq!(flag("No"), Some(false));
        assert_eq!(flag("0"), Some(false));
        assert_eq!(flag("maybe"), None);
    }

    #[test]
    fn markdown_rules_are_not_frontmatter() {
        let a = "---\nParagraph between rules that matters\n---\nTail text\n";
        let b = "---\nsome text\n---x not a fence\nkeep me\n";
        for raw in [a, b] {
            assert_eq!(parse_frontmatter(raw), None);
            assert_eq!(strip_frontmatter(raw), raw);
            assert_eq!(set_frontmatter_keys(raw, &[("id", "X".into())]), None);
        }
        assert_eq!(parse_frontmatter("---\nid: X\n---x\n"), None);
        assert_eq!(parse_frontmatter("---\n# Heading: x\n---\n"), None);
    }

    #[test]
    fn externally_edited_shapes_are_frontmatter() {
        let shapes = [
            "---\nid: A\ntitle: T\ntags:\n  - t1\n- t2\n---\n\nbody\n",
            "---\nid: A\ntitle: T\nDue date: 2026-12-01\n---\n\nbody\n",
            "---\nid: A\ntitle: Multi\nline two\n---\n\nbody\n",
            "---\ntitle: T\ntags:\n  - t1\nDue date: x\nid: A\n---\n\nbody\n",
        ];
        for raw in shapes {
            let fm = parse_frontmatter(raw).unwrap_or_else(|| panic!("{raw}"));
            assert_eq!(fm.id.as_deref(), Some("A"));
            assert_eq!(strip_frontmatter(raw), "body\n");
        }
        assert_eq!(parse_frontmatter(shapes[2]).unwrap().title.as_deref(), Some("Multi"));
        // Prose with `: ` between rules counts as frontmatter; the file itself is untouched.
        assert!(parse_frontmatter("---\nNote: remember\n---\ntail").is_some());
    }

    #[test]
    fn set_keys_keeps_crlf_line_endings() {
        let raw = "---\r\nid: old\r\ncustom: keep\r\n---\r\nbody";
        let out = set_frontmatter_keys(raw, &[("id", "NEW".into()), ("title", "T".into())]).unwrap();
        assert_eq!(out, "---\r\ntitle: T\r\nid: NEW\r\ncustom: keep\r\n---\r\nbody");
    }

    #[test]
    fn written_note_body_starting_with_rule_is_kept() {
        let raw = "---\nid: 01ABC\ntitle: T\ntags: []\n---\n\n---\nx: y\n---\nrest\n";
        assert_eq!(strip_frontmatter(raw), "---\nx: y\n---\nrest\n");
        assert_eq!(parse_frontmatter(raw).unwrap().id.as_deref(), Some("01ABC"));
        let bom = format!("\u{FEFF}{}", raw);
        assert_eq!(strip_frontmatter(&bom), "---\nx: y\n---\nrest\n");
        assert_eq!(parse_frontmatter(&bom).unwrap().id.as_deref(), Some("01ABC"));
    }

    #[test]
    fn set_keys_keeps_foreign_lines() {
        let raw = "\u{FEFF}---\naliases: [x]\nid: old\ncustom: keep\n---\nbody";
        let out = set_frontmatter_keys(raw, &[("id", "NEW".into()), ("title", "T".into())]).unwrap();
        assert_eq!(out, "---\ntitle: T\naliases: [x]\nid: NEW\ncustom: keep\n---\nbody");
    }

    #[test]
    fn title_line_breaks_are_flattened() {
        let note = Note {
            id: mem_domain::NoteId("A".into()),
            title: "two\nlines".into(),
            slug: "s".into(),
            path: String::new(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            tags: vec![],
            outgoing_links: vec![],
            content_hash: String::new(),
            archived: false,
        };
        let fm = parse_frontmatter(&format_frontmatter(&note)).unwrap();
        assert_eq!(fm.title.as_deref(), Some("two lines"));
    }
}
