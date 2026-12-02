//! Reading the site's `/api/stats` contract.
//!
//! The JSON shape is what `site/api_stats.go` produces; the test pins it with a
//! payload copy-pasted from the live endpoint (trimmed), so a change on either
//! side breaks here instead of showing an empty Stats tab.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::Duration;
use wowrealmpulse_core::stats;

/// One-request stub: returns the given status and body for a single connection.
fn stub(code: u16, body: &'static str) -> (String, thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("client did not connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).unwrap_or(0);
        let head = String::from_utf8_lossy(&buf[..n]).to_string();
        let status = match code {
            200 => "200 OK",
            503 => "503 Service Unavailable",
            _ => "500 Oops",
        };
        let resp = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(resp.as_bytes()).unwrap();
        stream.flush().unwrap();
        head
    });
    (format!("http://{addr}"), handle)
}

const LIVE_SHAPE: &str = r#"{
  "generated_at": 1796234962,
  "total": 192572,
  "today": 18338,
  "new_today": 12708,
  "classes": [{"name": "HUNTER", "count": 27538}, {"name": "PALADIN", "count": 25534}],
  "class_faction": [{"class": "HUNTER", "alliance": 17587, "horde": 9739, "other": 0, "total": 27326}],
  "factions": [{"name": "Alliance", "count": 117094}, {"name": "Horde", "count": 72628}],
  "races": [{"name": "NightElf", "count": 30000}],
  "levels": [{"name": "59", "count": 1815}, {"name": "60", "count": 21404}],
  "online": [{"name": "18", "count": 900}, {"name": "19", "count": 1200}],
  "prime_heat": [[0,0,1,2],[3,4,5,6],[7,8,9,10],[11,12,13,14],[15,16,17,18],[19,20,21,22],[23,24,25,26]]
}"#;

#[test]
fn fetch_reads_the_live_contract() {
    let (url, handle) = stub(200, LIVE_SHAPE);
    let stats = stats::fetch(&url, "Europe/Moscow").expect("stats must parse");

    assert_eq!(stats.total, 192572);
    assert_eq!(stats.today, 18338);
    assert_eq!(stats.new_today, 12708);
    assert_eq!(stats.classes.len(), 2);
    assert_eq!(stats.classes[0].name, "HUNTER");
    assert_eq!(stats.classes[0].count, 27538);
    assert_eq!(stats.class_faction[0].alliance, 17587);
    assert_eq!(stats.factions[1].name, "Horde");
    assert_eq!(stats.levels[1].name, "60");
    assert_eq!(stats.online.len(), 2);
    assert_eq!(stats.prime_heat.len(), 7);
    assert_eq!(stats.prime_heat[6][3], 26);
    // Bars are scaled per group: the classes list by its own maximum, not by
    // the faction totals (117k alliance would flatten every class bar).
    assert_eq!(stats::max_of(&stats.classes), 27538);
    assert_eq!(stats::max_of(&stats.factions), 117094);
    assert_eq!(stats::max_of(&[]), 0);

    // The time zone must reach the server: prime time is bucketed by the
    // viewer's hours, and a silently dropped parameter would shift the grid.
    let head = handle.join().expect("stub failed");
    assert!(head.starts_with("GET /api/stats?"), "{head}");
    assert!(
        head.to_lowercase().contains("tz=europe%2fmoscow"),
        "time zone not encoded in the query: {head}"
    );
}

#[test]
fn server_error_is_reported_with_code() {
    let (url, _handle) = stub(503, r#"{"ok":false,"error":"no_db","detail":"database is not configured"}"#);
    let err = stats::fetch(&url, "UTC").expect_err("503 must be an error");
    let text = err.to_string();
    assert!(text.contains("503"), "no status code in the error: {text}");
    assert!(
        text.contains("no_db") || text.contains("not configured"),
        "server detail lost: {text}"
    );
}

#[test]
fn empty_buckets_do_not_break_the_shape() {
    // A fresh database returns zeros and empty lists: the tab must render
    // "no data" instead of failing on a missing field.
    let (url, _handle) = stub(
        200,
        r#"{"generated_at":0,"total":0,"today":0,"new_today":0,"classes":[],"factions":[],"races":[],"levels":[],"online":[],"prime_heat":[]}"#,
    );
    let stats = stats::fetch(&url, "UTC").expect("empty stats must parse");
    assert_eq!(stats.total, 0);
    assert!(stats.classes.is_empty());
    assert_eq!(stats::max_of(&stats.classes), 0);
}
