use mem_core::types::{ListParams, RelatedParams, SearchParams, ShowParams, UpdateParams};
use mem_core::{note, search, tags, vault};
use tempfile::tempdir;

fn setup() -> tempfile::TempDir {
    let dir = tempdir().unwrap();
    vault::init(dir.path(), Some("test".into())).unwrap();
    dir
}

#[test]
fn new_and_list_and_show() {
    let dir = setup();
    let v = dir.path();

    let r = note::new(v, "Hello World", None).unwrap();
    assert_eq!(r.title, "Hello World");
    assert_eq!(r.slug, "hello-world");
    assert!(!r.id.is_empty());

    let list = note::list(v, ListParams::default()).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].slug, "hello-world");

    let view = note::show(
        v,
        ShowParams {
            id_or_slug: "hello-world".into(),
            raw: false,
        },
    )
    .unwrap();
    assert_eq!(view.title, "Hello World");
    assert!(view.body.is_some());
    assert!(view.raw.is_none());
    assert!(view.body.as_deref().unwrap().starts_with("# Hello World"));

    let raw_view = note::show(
        v,
        ShowParams {
            id_or_slug: "hello-world".into(),
            raw: true,
        },
    )
    .unwrap();
    assert!(raw_view.body.is_none());
    assert!(raw_view.raw.as_deref().unwrap().starts_with("---"));
}

#[test]
fn update_title_body_append_archive() {
    let dir = setup();
    let v = dir.path();
    note::new(v, "Original", None).unwrap();

    let r = note::update(
        v,
        UpdateParams {
            id_or_slug: "original".into(),
            title: Some("Renamed".into()),
            body: Some("Fresh body #rust with [[Link]]".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(r.title, "Renamed");
    assert_eq!(r.slug, "renamed");
    assert!(r.tags.contains(&"rust".to_string()));

    note::update(
        v,
        UpdateParams {
            id_or_slug: "renamed".into(),
            append: Some("extra line".into()),
            ..Default::default()
        },
    )
    .unwrap();

    let view = note::show(
        v,
        ShowParams {
            id_or_slug: "renamed".into(),
            raw: false,
        },
    )
    .unwrap();
    let body = view.body.unwrap();
    assert!(body.contains("Fresh body"));
    assert!(body.contains("extra line"));
    assert!(body.starts_with("# Renamed"));

    note::update(
        v,
        UpdateParams {
            id_or_slug: "renamed".into(),
            archive: true,
            ..Default::default()
        },
    )
    .unwrap();
    let default_list = note::list(v, ListParams::default()).unwrap();
    assert_eq!(default_list.len(), 0);
    let arch = note::list(
        v,
        ListParams {
            only_archived: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(arch.len(), 1);
}

#[test]
fn update_requires_something() {
    let dir = setup();
    let v = dir.path();
    note::new(v, "X", None).unwrap();
    let err = note::update(
        v,
        UpdateParams {
            id_or_slug: "x".into(),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(matches!(err, mem_core::CoreError::InvalidInput(_)));
}

#[test]
fn archive_and_unarchive_mutually_exclusive() {
    let dir = setup();
    let v = dir.path();
    note::new(v, "X", None).unwrap();
    let err = note::update(
        v,
        UpdateParams {
            id_or_slug: "x".into(),
            archive: true,
            unarchive: true,
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(matches!(err, mem_core::CoreError::InvalidInput(_)));
}

#[test]
fn show_missing() {
    let dir = setup();
    let v = dir.path();
    let err = note::show(
        v,
        ShowParams {
            id_or_slug: "nope".into(),
            raw: false,
        },
    )
    .unwrap_err();
    assert!(matches!(err, mem_core::CoreError::NoteNotFound(_)));
}

#[test]
fn search_finds_by_title_and_tag() {
    let dir = setup();
    let v = dir.path();
    note::new(v, "Rust Notes", None).unwrap();
    note::update(
        v,
        UpdateParams {
            id_or_slug: "rust-notes".into(),
            body: Some("Learning #rust today".into()),
            ..Default::default()
        },
    )
    .unwrap();

    let hits = search::run(
        v,
        SearchParams {
            query: "Rust".into(),
            limit: None,
        },
    )
    .unwrap();
    assert!(!hits.is_empty());

    let tag_hits = search::run(
        v,
        SearchParams {
            query: "#rust".into(),
            limit: None,
        },
    )
    .unwrap();
    assert!(!tag_hits.is_empty());
}

#[test]
fn delete_removes_note() {
    let dir = setup();
    let v = dir.path();
    note::new(v, "To Delete", None).unwrap();
    note::delete(v, "to-delete").unwrap();
    let list = note::list(v, ListParams::default()).unwrap();
    assert_eq!(list.len(), 0);
}

#[test]
fn new_with_body_inlines_content() {
    let dir = setup();
    let v = dir.path();
    let r = note::new(v, "With Body", Some("Initial text #rust")).unwrap();
    assert!(r.tags.contains(&"rust".to_string()));
    let view = note::show(
        v,
        ShowParams {
            id_or_slug: r.slug,
            raw: false,
        },
    )
    .unwrap();
    let body = view.body.unwrap();
    assert!(body.starts_with("# With Body"));
    assert!(body.contains("Initial text #rust"));
}

#[test]
fn list_filter_by_tag() {
    let dir = setup();
    let v = dir.path();
    note::new(v, "Alpha", Some("hello #rust")).unwrap();
    note::new(v, "Beta", Some("hello #go")).unwrap();
    note::new(v, "Gamma", Some("no tags")).unwrap();

    let rust_only = note::list(
        v,
        ListParams {
            tag: Some("rust".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(rust_only.len(), 1);
    assert_eq!(rust_only[0].slug, "alpha");

    // accepts #-prefix too
    let with_hash = note::list(
        v,
        ListParams {
            tag: Some("#go".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(with_hash.len(), 1);
    assert_eq!(with_hash[0].slug, "beta");
}

#[test]
fn tags_list_returns_counts() {
    let dir = setup();
    let v = dir.path();
    note::new(v, "A", Some("#rust #shared")).unwrap();
    note::new(v, "B", Some("#shared")).unwrap();

    let all = tags::list(v).unwrap();
    let shared = all.iter().find(|t| t.name == "shared").unwrap();
    assert_eq!(shared.note_count, 2);
    let rust = all.iter().find(|t| t.name == "rust").unwrap();
    assert_eq!(rust.note_count, 1);
}

#[test]
fn related_ranks_by_shared_tags() {
    let dir = setup();
    let v = dir.path();
    note::new(v, "Source", Some("#alpha #beta")).unwrap();
    note::new(v, "Both", Some("#alpha #beta")).unwrap();
    note::new(v, "One", Some("#alpha")).unwrap();
    note::new(v, "None", Some("#zebra")).unwrap();

    let related = note::related(
        v,
        RelatedParams {
            id_or_slug: "source".into(),
            limit: None,
        },
    )
    .unwrap();
    let slugs: Vec<&str> = related.iter().map(|n| n.slug.as_str()).collect();
    assert_eq!(slugs, vec!["both", "one"]);
}

#[test]
fn update_renames_file_on_slug_change() {
    let dir = setup();
    let v = dir.path();
    let created = note::new(v, "Old Title", None).unwrap();
    let old_path = std::path::PathBuf::from(&created.path);
    assert!(old_path.exists());

    let renamed = note::update(
        v,
        UpdateParams {
            id_or_slug: "old-title".into(),
            title: Some("Brand New".into()),
            ..Default::default()
        },
    )
    .unwrap();

    assert_eq!(renamed.slug, "brand-new");
    assert_ne!(renamed.path, created.path);
    assert!(std::path::PathBuf::from(&renamed.path).exists());
    assert!(!old_path.exists(), "old file should be removed after rename");
}

#[test]
fn resolve_vault_from_cwd_and_env() {
    let dir = setup();
    let explicit = vault::resolve_vault(Some(dir.path())).unwrap();
    assert_eq!(explicit, dir.path());

    let missing = tempdir().unwrap();
    let err = vault::resolve_vault(Some(missing.path())).unwrap_err();
    assert!(matches!(err, mem_core::CoreError::NotAVault(_)));
}

fn show_body(v: &std::path::Path, key: &str) -> String {
    note::show(v, ShowParams { id_or_slug: key.into(), raw: false })
        .unwrap()
        .body
        .unwrap()
}

#[test]
fn same_title_notes_do_not_overwrite_each_other() {
    let dir = setup();
    let v = dir.path();

    let a = note::new(v, "Dup", Some("body a")).unwrap();
    let b = note::new(v, "Dup", Some("body b")).unwrap();

    assert_ne!(a.slug, b.slug);
    assert_ne!(a.path, b.path);
    assert!(std::path::Path::new(&a.path).exists());
    assert!(std::path::Path::new(&b.path).exists());
    assert!(show_body(v, &a.slug).contains("body a"));
    assert!(show_body(v, &b.slug).contains("body b"));
}

#[test]
fn rename_to_existing_title_keeps_other_note_intact() {
    let dir = setup();
    let v = dir.path();

    let a = note::new(v, "Alpha", Some("body a")).unwrap();
    let b = note::new(v, "Beta", Some("body b")).unwrap();
    let a_before = std::fs::read_to_string(&a.path).unwrap();

    let renamed = note::update(
        v,
        UpdateParams {
            id_or_slug: b.slug.clone(),
            title: Some("Alpha".into()),
            ..Default::default()
        },
    )
    .unwrap();

    assert_ne!(renamed.slug, a.slug);
    assert_ne!(renamed.path, a.path);
    assert_eq!(std::fs::read_to_string(&a.path).unwrap(), a_before);
    assert!(!std::path::Path::new(&b.path).exists());
    assert!(show_body(v, &renamed.slug).contains("body b"));
}

#[test]
fn resaving_suffixed_note_keeps_slug_and_path() {
    let dir = setup();
    let v = dir.path();

    let a = note::new(v, "Foo", Some("body a")).unwrap();
    let b = note::new(v, "Foo", Some("body b")).unwrap();
    assert_eq!(b.slug, "foo-2");
    let a_before = std::fs::read_to_string(&a.path).unwrap();

    let save = |body: &str| {
        note::update(
            v,
            UpdateParams {
                id_or_slug: b.slug.clone(),
                title: Some("Foo".into()),
                body: Some(body.into()),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let first = save("v1");
    let second = save("v2");

    assert_eq!(first.slug, b.slug);
    assert_eq!(second.slug, b.slug);
    assert_eq!(first.path, b.path);
    assert_eq!(second.path, b.path);
    assert!(show_body(v, &b.slug).contains("v2"));
    assert_eq!(std::fs::read_to_string(&a.path).unwrap(), a_before);
}

// ---------- index rebuild ----------

fn all_notes(v: &std::path::Path) -> Vec<mem_core::NoteRef> {
    let mut list = note::list(v, ListParams { include_archived: true, ..Default::default() }).unwrap();
    list.sort_by(|a, b| a.id.cmp(&b.id));
    list
}

fn hit_ids(v: &std::path::Path, query: &str) -> Vec<String> {
    let mut ids: Vec<String> = search::run(v, SearchParams { query: query.into(), limit: None })
        .unwrap()
        .into_iter()
        .map(|h| h.id)
        .collect();
    ids.sort();
    ids
}

// Whole NoteRef / NoteView values, so path, created_at and updated_at are compared too.
type Snapshot = (
    Vec<serde_json::Value>,
    Vec<String>,
    Vec<(String, i64)>,
    Vec<String>,
    Vec<String>,
    Vec<serde_json::Value>,
);

fn snapshot(v: &std::path::Path) -> Snapshot {
    let notes = all_notes(v);
    let mut archived: Vec<String> = note::list(v, ListParams { only_archived: true, ..Default::default() })
        .unwrap()
        .into_iter()
        .map(|n| n.id)
        .collect();
    archived.sort();
    let mut tag_rows: Vec<(String, i64)> =
        tags::list(v).unwrap().into_iter().map(|t| (t.name, t.note_count)).collect();
    tag_rows.sort();
    let shows = notes
        .iter()
        .map(|n| {
            let s = note::show(v, ShowParams { id_or_slug: n.id.clone(), raw: false }).unwrap();
            serde_json::to_value(s).unwrap()
        })
        .collect();
    let list = notes
        .into_iter()
        .map(|mut n| {
            n.tags.sort();
            serde_json::to_value(n).unwrap()
        })
        .collect();
    (list, archived, tag_rows, hit_ids(v, "квазар"), hit_ids(v, "#идеи"), shows)
}

fn drop_index(v: &std::path::Path) {
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(v.join(".mem").join(format!("index.sqlite{}", suffix)));
    }
}

#[test]
fn rebuild_from_files_restores_index() {
    let dir = setup();
    let v = dir.path();

    note::new(v, "Заметка: план", Some("Про квазар #Идеи и #план_2026, см. [[Second]]")).unwrap();
    note::new(v, "Second", Some("квазар тоже #идеи [[Заметка: план]]")).unwrap();
    let d1 = note::new(v, "Dup", Some("first #shared")).unwrap();
    let d2 = note::new(v, "Dup", Some("second #shared")).unwrap();
    assert_eq!(d2.slug, format!("{}-2", d1.slug));
    let arch = note::new(v, "Old stuff", Some("archived body #идеи")).unwrap();
    note::update(v, UpdateParams { id_or_slug: arch.id.clone(), archive: true, ..Default::default() }).unwrap();

    let before = snapshot(v);
    assert_eq!(before.0.len(), 5);
    assert_eq!(before.1, vec![arch.id.clone()]);
    assert_eq!(before.3.len(), 2);
    assert_eq!(before.4.len(), 3);

    drop_index(v);
    let stats = mem_core::index::rebuild(v).unwrap();
    assert_eq!((stats.indexed, stats.adopted, stats.removed), (5, 0, 0));
    assert!(stats.skipped.is_empty());

    assert_eq!(snapshot(v), before);
}

#[test]
fn rebuild_carries_over_archived_from_old_index() {
    let dir = setup();
    let v = dir.path();
    let n = note::new(v, "Keep archived", Some("body")).unwrap();
    note::update(v, UpdateParams { id_or_slug: n.id.clone(), archive: true, ..Default::default() }).unwrap();

    let raw = std::fs::read_to_string(&n.path).unwrap();
    assert!(raw.contains("archived: true\n"));
    std::fs::write(&n.path, raw.replace("archived: true\n", "")).unwrap();

    mem_core::index::rebuild(v).unwrap();
    let all = all_notes(v);
    assert_eq!(all.len(), 1);
    assert!(all[0].archived);
}

#[test]
fn rebuild_respects_unarchive_written_after_index() {
    let dir = setup();
    let v = dir.path();
    let n = note::new(v, "Synced", Some("body")).unwrap();
    note::update(v, UpdateParams { id_or_slug: n.id.clone(), archive: true, ..Default::default() }).unwrap();

    // Another device unarchived and saved later: no flag, newer updated_at.
    let raw = std::fs::read_to_string(&n.path).unwrap();
    let fm = mem_storage::storage::parse_frontmatter(&raw).unwrap();
    let later = (fm.updated_at.unwrap() + chrono::Duration::seconds(5)).to_rfc3339();
    let synced = mem_storage::storage::set_frontmatter_keys(&raw.replace("archived: true\n", ""), &[("updated_at", later)]).unwrap();
    std::fs::write(&n.path, synced).unwrap();

    mem_core::index::rebuild(v).unwrap();
    assert!(!all_notes(v)[0].archived);
}

#[test]
fn rebuild_adopts_hand_written_file_once() {
    let dir = setup();
    let v = dir.path();
    let body = "Intro line\n\n# Hand Idea\n\nзанзибар text #handtag\n";
    let path = v.join("notes").join("inbox").join("my idea.md");
    std::fs::write(&path, body).unwrap();

    let first = mem_core::index::rebuild(v).unwrap();
    assert_eq!((first.indexed, first.adopted), (1, 1));

    let hits = hit_ids(v, "занзибар");
    assert_eq!(hits.len(), 1);
    let raw = std::fs::read_to_string(&path).unwrap();
    assert!(raw.starts_with(&format!("---\nid: {}\n", hits[0])));
    assert!(raw.ends_with(body));
    let view = note::show(v, ShowParams { id_or_slug: hits[0].clone(), raw: false }).unwrap();
    assert_eq!(view.title, "Hand Idea");
    assert_eq!(view.slug, "my idea");
    assert_eq!(view.tags, vec!["handtag".to_string()]);
    assert_eq!(view.body.unwrap(), body);

    let second = mem_core::index::rebuild(v).unwrap();
    assert_eq!((second.indexed, second.adopted), (1, 0));
    assert_eq!(hit_ids(v, "занзибар"), hits);
}

#[test]
fn rebuild_removes_notes_whose_file_is_gone() {
    let dir = setup();
    let v = dir.path();
    note::new(v, "Stays", None).unwrap();
    let gone = note::new(v, "Goes", None).unwrap();
    std::fs::remove_file(&gone.path).unwrap();

    let stats = mem_core::index::rebuild(v).unwrap();
    assert_eq!((stats.indexed, stats.removed), (1, 1));
    let all = all_notes(v);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].slug, "stays");
}

#[test]
fn rebuild_gives_copied_file_a_fresh_id() {
    let dir = setup();
    let v = dir.path();
    let n = note::new(v, "Original", Some("text")).unwrap();
    let copy = std::path::Path::new(&n.path).with_file_name("zz-copy.md");
    std::fs::copy(&n.path, &copy).unwrap();

    let stats = mem_core::index::rebuild(v).unwrap();
    assert_eq!((stats.indexed, stats.adopted), (2, 1));
    let all = all_notes(v);
    assert_ne!(all[0].id, all[1].id);
    assert!(all.iter().any(|x| x.id == n.id && x.slug == "original"));
    assert!(all.iter().any(|x| x.id != n.id && x.slug == "zz-copy"));
}

#[test]
fn rebuild_keeps_id_with_original_when_copy_sorts_first() {
    let dir = setup();
    let v = dir.path();
    let n = note::new(v, "Foo", Some("text")).unwrap();
    let orig = std::path::Path::new(&n.path);
    let copy = orig.with_file_name(format!("{} copy.md", orig.file_stem().unwrap().to_string_lossy()));
    std::fs::copy(orig, &copy).unwrap();
    assert!(copy < orig.to_path_buf());

    let stats = mem_core::index::rebuild(v).unwrap();
    assert_eq!((stats.indexed, stats.adopted, stats.removed), (2, 1, 0));
    let all = all_notes(v);
    assert!(all.iter().any(|x| x.id == n.id && x.path == n.path));
    assert!(all.iter().any(|x| x.id != n.id && x.path == copy.to_string_lossy()));
}

fn adopt_one(v: &std::path::Path, name: &str, original: &str) -> String {
    let path = v.join("notes").join(name);
    std::fs::write(&path, original).unwrap();
    let stats = mem_core::index::rebuild(v).unwrap();
    assert_eq!(stats.adopted, 1, "{:?}", stats);
    let raw = std::fs::read_to_string(&path).unwrap();
    let again = mem_core::index::rebuild(v).unwrap();
    assert_eq!(again.adopted, 0);
    raw
}

#[test]
fn rebuild_adoption_keeps_text_between_rules() {
    for original in [
        "---\nParagraph between rules that matters\n---\nTail text\n",
        "---\nsome text\n---x not a fence\nkeep me\n",
    ] {
        let dir = setup();
        let v = dir.path();
        let raw = adopt_one(v, "hr.md", original);
        assert!(raw.starts_with("---\nid: "));
        assert!(raw.ends_with(&format!("---\n\n{}", original)), "{raw}");
        let id = mem_storage::storage::parse_frontmatter(&raw).unwrap().id.unwrap();
        let view = note::show(v, ShowParams { id_or_slug: id, raw: false }).unwrap();
        assert_eq!(view.body.unwrap(), original);
    }
}

#[test]
fn rebuild_adoption_keeps_foreign_frontmatter_lines() {
    let dir = setup();
    let v = dir.path();
    let raw = adopt_one(v, "obs.md", "---\naliases: [x]\ncustom: keep\n---\nbody");
    assert!(raw.starts_with("---\nid: "));
    assert!(raw.contains("\ntitle: obs\n"));
    assert!(raw.ends_with("aliases: [x]\ncustom: keep\n---\nbody"), "{raw}");
    let fm = mem_storage::storage::parse_frontmatter(&raw).unwrap();
    assert!(fm.created_at.is_some() && fm.updated_at.is_some());
    assert_eq!(all_notes(v)[0].id, fm.id.unwrap());
}

#[test]
fn rebuild_reads_frontmatter_behind_bom() {
    let dir = setup();
    let v = dir.path();
    let n = note::new(v, "Bom", Some("bom body")).unwrap();
    note::update(v, UpdateParams { id_or_slug: n.id.clone(), archive: true, ..Default::default() }).unwrap();
    let before = note::show(v, ShowParams { id_or_slug: n.id.clone(), raw: false }).unwrap();
    let file = format!("\u{FEFF}{}", std::fs::read_to_string(&n.path).unwrap());
    std::fs::write(&n.path, &file).unwrap();
    drop_index(v);

    let stats = mem_core::index::rebuild(v).unwrap();
    assert_eq!((stats.indexed, stats.adopted), (1, 0));
    let after = note::show(v, ShowParams { id_or_slug: n.id.clone(), raw: false }).unwrap();
    assert!(after.archived);
    assert_eq!(after.created_at, before.created_at);
    assert_eq!(after.body, before.body);
    assert_eq!(std::fs::read_to_string(&n.path).unwrap(), file);
}

#[test]
fn rebuild_adoption_leaves_existing_tmp_file_alone() {
    let dir = setup();
    let v = dir.path();
    let notes = v.join("notes");
    std::fs::write(notes.join(".idea.tmp"), "user data").unwrap();
    std::fs::write(notes.join(".idea.md.tmp"), "user data").unwrap();
    adopt_one(v, "idea.md", "idea body\n");
    assert_eq!(std::fs::read_to_string(notes.join(".idea.tmp")).unwrap(), "user data");
    assert_eq!(std::fs::read_to_string(notes.join(".idea.md.tmp")).unwrap(), "user data");
    let leftovers = std::fs::read_dir(&notes)
        .unwrap()
        .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".tmp"))
        .count();
    assert_eq!(leftovers, 2);
}

#[cfg(unix)]
#[test]
fn rebuild_does_not_adopt_through_symlinks() {
    let dir = setup();
    let v = dir.path();
    let outside = tempdir().unwrap();
    let plain = outside.path().join("plain.md");
    let with_id = outside.path().join("with_id.md");
    std::fs::write(&plain, "no frontmatter\n").unwrap();
    std::fs::write(&with_id, "---\nid: SYMID\ntitle: Sym\n---\n\nsym body\n").unwrap();
    let notes = v.join("notes");
    std::os::unix::fs::symlink(&plain, notes.join("plain.md")).unwrap();
    std::os::unix::fs::symlink(&with_id, notes.join("with_id.md")).unwrap();

    let stats = mem_core::index::rebuild(v).unwrap();
    assert_eq!((stats.indexed, stats.adopted), (1, 0));
    assert_eq!(stats.skipped.len(), 1);
    assert!(stats.skipped[0].contains("plain.md"));
    assert_eq!(all_notes(v)[0].id, "SYMID");
    assert_eq!(std::fs::read_to_string(&plain).unwrap(), "no frontmatter\n");
    assert!(std::fs::symlink_metadata(notes.join("plain.md")).unwrap().file_type().is_symlink());
}

#[cfg(unix)]
#[test]
fn rebuild_adoption_keeps_file_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = setup();
    let v = dir.path();
    let path = v.join("notes").join("ro.md");
    std::fs::write(&path, "read only\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();

    let stats = mem_core::index::rebuild(v).unwrap();
    assert_eq!(stats.adopted, 1);
    assert!(std::fs::read_to_string(&path).unwrap().starts_with("---\nid: "));
    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o444);
}

#[test]
fn rebuild_recreates_unreadable_index() {
    let dir = setup();
    let v = dir.path();
    note::new(v, "Survivor", Some("text")).unwrap();
    drop_index(v);
    std::fs::write(v.join(".mem").join("index.sqlite"), vec![0x5au8; 8192]).unwrap();

    let stats = mem_core::index::rebuild(v).unwrap();
    assert_eq!(stats.indexed, 1);
    assert_eq!(all_notes(v)[0].slug, "survivor");
}

#[test]
fn rebuild_does_not_count_existing_files_as_removed() {
    let dir = setup();
    let v = dir.path();
    let n = note::new(v, "Unreadable later", Some("text")).unwrap();
    std::fs::write(&n.path, [0xffu8, 0xfe, 0x00]).unwrap();

    let stats = mem_core::index::rebuild(v).unwrap();
    assert_eq!((stats.indexed, stats.removed, stats.skipped.len()), (0, 0, 1));
}

/// An app-written, archived note whose frontmatter an external editor reshaped
/// must keep its identity through both rebuild (index gone) and update.
fn check_external_shape(edit: impl Fn(&str, &str) -> String) {
    let dir = setup();
    let v = dir.path();
    let n = note::new(v, "Shape", Some("shape body #t1")).unwrap();
    note::update(v, UpdateParams { id_or_slug: n.id.clone(), archive: true, ..Default::default() }).unwrap();
    let show = |id: &str| note::show(v, ShowParams { id_or_slug: id.into(), raw: false }).unwrap();
    let before = show(&n.id);

    let raw = std::fs::read_to_string(&n.path).unwrap();
    let edited = edit(&raw, &n.id);
    assert_ne!(edited, raw);
    std::fs::write(&n.path, &edited).unwrap();
    assert_eq!(show(&n.id).body, before.body);

    drop_index(v);
    let stats = mem_core::index::rebuild(v).unwrap();
    assert_eq!((stats.indexed, stats.adopted), (1, 0), "{edited}");
    let rebuilt = show(&n.id);
    assert!(rebuilt.archived);
    assert_eq!(rebuilt.created_at, before.created_at);
    assert_eq!(rebuilt.body, before.body);
    assert_eq!(std::fs::read_to_string(&n.path).unwrap(), edited);

    let updated = note::update(v, UpdateParams { id_or_slug: n.id.clone(), append: Some("more".into()), ..Default::default() }).unwrap();
    assert_eq!(updated.id, n.id);
    let after = std::fs::read_to_string(&n.path).unwrap();
    assert_eq!(after.matches("\nid: ").count(), 1, "{after}");
    assert_eq!(mem_storage::storage::parse_frontmatter(&after).unwrap().id.as_deref(), Some(n.id.as_str()));
    let mut expected = before.body.unwrap();
    if !expected.ends_with('\n') {
        expected.push('\n');
    }
    expected.push_str("more\n");
    assert_eq!(show(&n.id).body.unwrap(), expected);
}

#[test]
fn external_yaml_list_tags_keep_identity() {
    check_external_shape(|raw, _| raw.replace("tags: [t1]\n", "tags:\n  - t1\n"));
}

#[test]
fn external_key_with_space_keeps_identity() {
    check_external_shape(|raw, _| raw.replace("archived: true\n", "archived: true\nDue date: 2026-12-01\n"));
}

#[test]
fn legacy_multiline_title_keeps_identity() {
    check_external_shape(|raw, _| raw.replace("title: Shape\n", "title: Shape\nline two\n"));
}

#[test]
fn reordered_keys_keep_identity() {
    check_external_shape(|raw, id| {
        raw.replace(&format!("id: {}\n", id), "")
            .replace("archived: true\n", &format!("archived: true\nid: {}\n", id))
    });
}

#[test]
fn rebuild_recreates_index_corrupt_only_on_write() {
    let dir = setup();
    let v = dir.path();
    let n = note::new(v, "Writer", Some("text")).unwrap();
    let db_path = v.join(".mem").join("index.sqlite");
    let (root, page_size): (i64, i64) = {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).unwrap();
        let root = conn
            .query_row("SELECT rootpage FROM sqlite_master WHERE name = 'fts_notes_content'", [], |r| r.get(0))
            .unwrap();
        let size = conn.query_row("PRAGMA page_size", [], |r| r.get(0)).unwrap();
        (root, size)
    };
    // Smash only the FTS content page: opening and reading notes still work, the rewrite does not.
    let mut bytes = std::fs::read(&db_path).unwrap();
    let off = ((root - 1) * page_size) as usize;
    bytes[off..off + page_size as usize].fill(0xff);
    std::fs::write(&db_path, bytes).unwrap();
    assert_eq!(all_notes(v).len(), 1);

    let stats = mem_core::index::rebuild(v).unwrap();
    assert_eq!(stats.indexed, 1);
    assert_eq!(all_notes(v)[0].id, n.id);
    assert_eq!(hit_ids(v, "text"), vec![n.id.clone()]);
}

/// Hand-written blocks that count as frontmatter must survive adoption AND
/// later app edits, including a rename that moves the file.
#[test]
fn app_edits_keep_foreign_frontmatter_lines() {
    let dir = setup();
    let v = dir.path();
    let notes = v.join("notes");
    std::fs::write(notes.join("list.md"), "---\n- buy milk #shop\n- call mom\n---\nafter list\n").unwrap();
    std::fs::write(notes.join("obs.md"), "---\naliases: [x]\nDue date: 2026-12-01\nitems:\n  - one\n---\nbody\n").unwrap();
    mem_core::index::rebuild(v).unwrap();

    for (slug, kept) in [
        ("list", vec!["- buy milk #shop\n", "- call mom\n"]),
        ("obs", vec!["aliases: [x]\n", "Due date: 2026-12-01\n", "items:\n  - one\n"]),
    ] {
        let appended = note::update(v, UpdateParams { id_or_slug: slug.into(), append: Some("app edit".into()), ..Default::default() }).unwrap();
        let renamed = note::update(v, UpdateParams { id_or_slug: appended.id.clone(), title: Some(format!("Renamed {slug}")), ..Default::default() }).unwrap();
        assert_ne!(renamed.path, appended.path);
        let raw = std::fs::read_to_string(&renamed.path).unwrap();
        for line in kept {
            assert_eq!(raw.matches(line).count(), 1, "{line:?} in {raw}");
        }
        assert_eq!(raw.matches("\nid: ").count(), 1, "{raw}");
        let body = note::show(v, ShowParams { id_or_slug: renamed.id.clone(), raw: false }).unwrap().body.unwrap();
        assert!(body.contains("app edit") && !body.contains("buy milk") && !body.contains("aliases"), "{body}");
    }
}
