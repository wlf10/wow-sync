//! Client discovery on a synthetic directory tree.
//!
//! No live game is started in tests: what matters is that the structure
//! <root>/<flavour>/WTF/Account/<acc>/SavedVariables is recognised and junk is
//! not. Flavour and account names are deliberately non-standard: the code must
//! not rely on `_retail_` or on an account name.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;
use tempfile::TempDir;
use wowrealmpulse_core::discovery::{discover_in, newest_overall, scan_root};

fn make_account(root: &Path, flavor: &str, account: &str, files: &[(&str, &str)]) -> PathBuf {
    let sv = root
        .join(flavor)
        .join("WTF")
        .join("Account")
        .join(account)
        .join("SavedVariables");
    fs::create_dir_all(&sv).unwrap();
    for (name, content) in files {
        fs::write(sv.join(name), content).unwrap();
    }
    sv
}

#[test]
fn finds_client_and_both_sv_files() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("World of Warcraft");
    make_account(
        &root,
        "_forever_",
        "WOLF73RUS",
        &[
            ("NearbySpy.lua", "NearbySpyDB = {}"),
            ("RealmPulse.lua", "RealmPulseDB = {}"),
        ],
    );

    let clients = discover_in(&[root]);
    assert_eq!(clients.len(), 1);
    let c = &clients[0];
    assert_eq!(c.flavor, "_forever_");
    assert_eq!(c.account, "WOLF73RUS");
    assert_eq!(c.nearbyspy.as_ref().unwrap().kind, "nearbyspy");
    assert_eq!(c.realmpulse.as_ref().unwrap().kind, "realmpulse");
    assert!(c.nearbyspy.as_ref().unwrap().path.ends_with("NearbySpy.lua"));
}

#[test]
fn accepts_flavour_directory_as_root() {
    let tmp = TempDir::new().unwrap();
    let flavor = tmp.path().join("_retail_");
    make_account(
        tmp.path(),
        "_retail_",
        "ACC1",
        &[("NearbySpy.lua", "NearbySpyDB = {}")],
    );

    let direct = scan_root(&flavor);
    assert_eq!(direct.len(), 1, "a flavour used as a root must be recognised");
    assert_eq!(direct[0].flavor, "_retail_");

    let via_parent = scan_root(tmp.path());
    assert_eq!(via_parent.len(), 1);
}

#[test]
fn ignores_directories_without_wtf() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("WoW");
    fs::create_dir_all(root.join("_retail_/Logs")).unwrap();
    fs::create_dir_all(root.join("Launcher")).unwrap();
    // The file is in place, but there is no WTF/Account structure — not a client.
    fs::create_dir_all(root.join("_retail_/SavedVariables")).unwrap();
    fs::write(root.join("_retail_/SavedVariables/NearbySpy.lua"), "x").unwrap();

    let clients = discover_in(&[root.clone()]);
    assert!(clients.is_empty(), "a directory without WTF is not a client");
}

#[test]
fn dwim_ignores_account_without_saved_variables() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("wow");
    let account = root.join("_forever_/WTF/Account/EMPTY");
    fs::create_dir_all(&account).unwrap();

    assert!(discover_in(&[root]).is_empty());
}

#[test]
fn multiple_accounts_and_flavours_are_all_listed() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("wow");
    make_account(&root, "_forever_", "A1", &[("NearbySpy.lua", "a")]);
    make_account(&root, "_forever_", "A2", &[("NearbySpy.lua", "b")]);
    make_account(&root, "_classic_era_", "A1", &[("NearbySpy.lua", "c")]);

    let clients = discover_in(&[root]);
    assert_eq!(clients.len(), 3);
}

#[test]
fn duplicate_roots_do_not_duplicate_clients() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("wow");
    make_account(&root, "_forever_", "A1", &[("NearbySpy.lua", "a")]);

    let clients = discover_in(&[root.clone(), root.clone(), root]);
    assert_eq!(clients.len(), 1, "the same sv_dir must not be duplicated");
}

#[test]
fn newest_overall_picks_fresh_file() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("wow");
    let old_sv = make_account(&root, "_forever_", "A1", &[("NearbySpy.lua", "old")]);
    sleep(Duration::from_millis(1100));
    fs::write(old_sv.join("NearbySpy.lua"), "old-but-rewritten").unwrap();
    sleep(Duration::from_millis(1100));
    let new_sv = make_account(&root, "_retail_", "A2", &[("NearbySpy.lua", "new")]);
    fs::write(new_sv.join("RealmPulse.lua"), "rp").unwrap();

    let clients = discover_in(&[root]);
    let newest = newest_overall(&clients).expect("the freshest file must be found");
    assert_eq!(newest.path, new_sv.join("RealmPulse.lua"));
}
