//! Upload history on SQLite: schema, dedupe, trimming, legacy import.
//!
//! The migration test is the important one: real installs already have a
//! `state.json`, and losing that history on upgrade would mean re-uploading
//! files the site has seen — burning the 10-per-hour budget on 409s.

use std::fs;
use tempfile::TempDir;
use wowrealmpulse_core::state::{Store, UploadRecord, KEEP_RECORDS};

fn rec(sha: &str, status: &str, at: u64) -> UploadRecord {
    UploadRecord {
        sha256: sha.to_string(),
        file: "NearbySpy.lua".into(),
        bytes: 10,
        uploaded_at: at,
        status: status.to_string(),
        total: 5,
        new_players: 1,
        updated: 2,
        skipped: 2,
        error: None,
    }
}

fn db_path(dir: &TempDir) -> std::path::PathBuf {
    dir.path().join("history.db")
}

#[test]
fn open_creates_database_and_roundtrips_a_record() {
    let dir = TempDir::new().unwrap();
    let path = db_path(&dir);

    let mut store = Store::open(&path);
    store.push(rec("aaa", "done", 100)).unwrap();

    assert!(path.exists(), "database file must be created");
    let reopened = Store::open(&path);
    assert_eq!(reopened.len(), 1);
    let rows = reopened.recent(10);
    assert_eq!(rows[0].sha256, "aaa");
    assert_eq!(rows[0].new_players, 1);
    assert_eq!(rows[0].status, "done");
}

#[test]
fn known_is_only_for_successful_uploads() {
    let dir = TempDir::new().unwrap();
    let mut store = Store::open(&db_path(&dir));
    store.push(rec("aaa", "done", 100)).unwrap();
    store.push(rec("bbb", "failed", 101)).unwrap();

    assert!(store.known("aaa").is_some());
    assert!(store.known("bbb").is_none(), "a failed attempt is retried");
    assert!(store.known("ccc").is_none());
}

#[test]
fn same_sha_replaces_the_record() {
    let dir = TempDir::new().unwrap();
    let mut store = Store::open(&db_path(&dir));
    store.push(rec("aaa", "failed", 100)).unwrap();
    store.push(rec("bbb", "done", 101)).unwrap();
    store.push(rec("aaa", "done", 102)).unwrap();

    assert_eq!(store.len(), 2, "a duplicate sha must collapse into one row");
    let rows = store.recent(10);
    assert_eq!(rows[0].sha256, "aaa", "newest first");
    assert_eq!(rows[0].status, "done");
    assert_eq!(rows[1].sha256, "bbb");
}

#[test]
fn history_is_trimmed_to_the_limit() {
    let dir = TempDir::new().unwrap();
    let mut store = Store::open(&db_path(&dir));
    for i in 0..(KEEP_RECORDS + 25) {
        store
            .push(rec(&format!("sha{i}"), "done", 1000 + i as u64))
            .unwrap();
    }
    assert_eq!(store.len(), KEEP_RECORDS);
    let rows = store.recent(1);
    assert_eq!(
        rows[0].sha256,
        format!("sha{}", KEEP_RECORDS + 24),
        "the newest record survives the trim"
    );
}

#[test]
fn legacy_state_json_is_imported_and_backed_up() {
    let dir = TempDir::new().unwrap();
    let legacy = dir.path().join("state.json");
    fs::write(
        &legacy,
        r#"{"uploads":[
            {"sha256":"old1","file":"NearbySpy.lua","bytes":42,"uploaded_at":500,"status":"done",
             "total":7,"new_players":3,"updated":4,"skipped":0,"error":null},
            {"sha256":"old2","file":"NearbySpy.lua","bytes":43,"uploaded_at":501,"status":"failed",
             "total":0,"new_players":0,"updated":0,"skipped":0,"error":"boom"}
        ]}"#,
    )
    .unwrap();

    let store = Store::open(&db_path(&dir));

    assert_eq!(store.len(), 2, "both legacy records must be imported");
    assert!(store.known("old1").is_some(), "a done record keeps its dedupe role");
    assert!(store.known("old2").is_none(), "a failed record stays retryable");
    assert!(!legacy.exists(), "state.json must be moved aside after the import");
    assert!(
        dir.path().join("state.json.bak").exists(),
        "the old file is renamed, not deleted"
    );

    // A second open must not import again (the file is gone) nor duplicate rows.
    let again = Store::open(&db_path(&dir));
    assert_eq!(again.len(), 2);
}

#[test]
fn broken_legacy_json_does_not_block_new_writes() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("state.json"), "{ not json").unwrap();

    let mut store = Store::open(&db_path(&dir));
    assert_eq!(store.len(), 0);
    store.push(rec("fresh", "done", 1)).unwrap();
    assert_eq!(store.len(), 1);
}

#[test]
fn unreadable_database_falls_back_to_memory_instead_of_panicking() {
    let dir = TempDir::new().unwrap();
    let path = db_path(&dir);
    // Garbage where a database should be: SQLite refuses to open it.
    fs::write(&path, b"this is definitely not a database").unwrap();

    let mut store = Store::open(&path);
    // The app must still start: the record goes to memory, nothing panics.
    assert!(store.push(rec("aaa", "done", 1)).is_ok());
    assert_eq!(store.len(), 1);
}
