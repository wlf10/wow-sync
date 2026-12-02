//! Локальная история отправок: дедуп по sha256, обрезка хвоста, битый файл.

use std::fs;
use tempfile::TempDir;
use wowrealmpulse_core::state::{Store, UploadRecord, KEEP_RECORDS};

fn rec(sha: &str, status: &str) -> UploadRecord {
    UploadRecord {
        sha256: sha.to_string(),
        file: "NearbySpy.lua".into(),
        bytes: 10,
        uploaded_at: 1,
        status: status.to_string(),
        total: 5,
        new_players: 1,
        updated: 2,
        skipped: 2,
        error: None,
    }
}

#[test]
fn save_load_roundtrip() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("nested/state.json");

    let mut store = Store::default();
    store.push(rec("aaa", "done"));
    store.save(&path).unwrap();

    let loaded = Store::load(&path);
    assert_eq!(loaded.uploads.len(), 1);
    assert_eq!(loaded.uploads[0].sha256, "aaa");
    assert_eq!(loaded.uploads[0].new_players, 1);
}

#[test]
fn known_only_for_successful_uploads() {
    let mut store = Store::default();
    store.push(rec("aaa", "done"));
    store.push(rec("bbb", "failed"));

    assert!(store.known("aaa").is_some());
    assert!(store.known("bbb").is_none(), "неудачную попытку повторяем");
    assert!(store.known("ccc").is_none());
}

#[test]
fn push_replaces_same_sha_and_keeps_newest_first() {
    let mut store = Store::default();
    store.push(rec("aaa", "failed"));
    store.push(rec("bbb", "done"));
    store.push(rec("aaa", "done"));

    assert_eq!(store.uploads.len(), 2, "дубликат по sha заменяет запись");
    assert_eq!(store.uploads[0].sha256, "aaa");
    assert_eq!(store.uploads[0].status, "done");
    assert_eq!(store.uploads[1].sha256, "bbb");
}

#[test]
fn history_is_trimmed() {
    let mut store = Store::default();
    for i in 0..(KEEP_RECORDS + 25) {
        store.push(rec(&format!("sha{i}"), "done"));
    }
    assert_eq!(store.uploads.len(), KEEP_RECORDS);
    assert_eq!(store.uploads[0].sha256, format!("sha{}", KEEP_RECORDS + 24));
}

#[test]
fn corrupted_state_does_not_block_startup() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("state.json");
    fs::write(&path, "{ this is not json").unwrap();

    let store = Store::load(&path);
    assert!(store.uploads.is_empty());
}

#[test]
fn missing_state_file_is_empty_store() {
    let tmp = TempDir::new().unwrap();
    let store = Store::load(&tmp.path().join("nope.json"));
    assert!(store.uploads.is_empty());
}
