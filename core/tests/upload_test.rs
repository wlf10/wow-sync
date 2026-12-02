//! Отправка SV на локальный HTTP-стаб: проверяем реальный провод.
//!
//! Смотреть в код недостаточно: важно, что уходит именно multipart с полем
//! "sv", внутри — gzip, а статус опрашивается по паре id+sha256. Поэтому
//! тест поднимает TCP-сервер и читает то, что клиент реально отправил.

use flate2::read::GzDecoder;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;
use wowrealmpulse_core::upload::{sha256_hex, Error, Outcome, Uploader};

struct Req {
    head: String,
    body: Vec<u8>,
}

struct Stub {
    url: String,
    handle: thread::JoinHandle<Vec<Req>>,
}

impl Stub {
    fn join(self) -> Vec<Req> {
        self.handle.join().expect("стаб упал")
    }
}

/// Поднимает сервер, который отдаёт заранее заданные ответы по порядку
/// соединений и записывает все запросы.
fn stub(responses: Vec<(u16, &'static str)>) -> Stub {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        let mut reqs = Vec::new();
        for (code, body) in responses {
            let (mut stream, _) = listener.accept().expect("клиент не подключился");
            let req = read_request(&mut stream);
            let status = match code {
                200 => "200 OK",
                202 => "202 Accepted",
                401 => "401 Unauthorized",
                409 => "409 Conflict",
                413 => "413 Payload Too Large",
                429 => "429 Too Many Requests",
                other => panic!("стаб не умеет код {other}"),
            };
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
            stream.flush().unwrap();
            reqs.push(req);
        }
        reqs
    });
    Stub {
        url: format!("http://{addr}"),
        handle,
    }
}

fn find_sub(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn header_value(head: &str, name: &str) -> Option<String> {
    head.lines()
        .find(|l| {
            l.split_once(':')
                .map(|(k, _)| k.trim().eq_ignore_ascii_case(name))
                .unwrap_or(false)
        })
        .and_then(|l| l.split_once(':').map(|(_, v)| v.trim().to_string()))
}

fn read_request(stream: &mut TcpStream) -> Req {
    stream
        .set_read_timeout(Some(Duration::from_secs(15)))
        .unwrap();
    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 8192];

    let head_end = loop {
        if let Some(pos) = find_sub(&buf, b"\r\n\r\n") {
            break pos;
        }
        let n = stream.read(&mut tmp).unwrap();
        if n == 0 {
            panic!("соединение закрыто до конца заголовков");
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut body = buf[head_end + 4..].to_vec();

    if head.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        let mut out = Vec::new();
        loop {
            let line_end = loop {
                if let Some(p) = find_sub(&body, b"\r\n") {
                    break p;
                }
                let n = stream.read(&mut tmp).unwrap();
                assert!(n > 0, "обрыв внутри chunked-тела");
                body.extend_from_slice(&tmp[..n]);
            };
            let size_line = String::from_utf8_lossy(&body[..line_end]).to_string();
            let size = usize::from_str_radix(size_line.split(';').next().unwrap().trim(), 16)
                .expect("размер чанка не hex");
            body.drain(..line_end + 2);
            if size == 0 {
                break;
            }
            while body.len() < size + 2 {
                let n = stream.read(&mut tmp).unwrap();
                assert!(n > 0, "обрыв внутри чанка");
                body.extend_from_slice(&tmp[..n]);
            }
            out.extend_from_slice(&body[..size]);
            body.drain(..size + 2);
        }
        body = out;
    } else {
        // У GET тела нет вовсе: Content-Length отсутствует, и это нормально.
        let is_get = head.starts_with("GET ") || head.starts_with("HEAD ");
        let len = header_value(&head, "content-length")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        if is_get {
            body.clear();
        } else {
            while body.len() < len {
                let n = stream.read(&mut tmp).unwrap();
                assert!(n > 0, "обрыв внутри тела");
                body.extend_from_slice(&tmp[..n]);
            }
            body.truncate(len);
        }
    }

    Req { head, body }
}

/// Достаёт из multipart-тела первый файл: его заголовки и байты.
fn multipart_file(head: &str, body: &[u8]) -> (String, Vec<u8>) {
    let ct = header_value(head, "content-type").expect("нет content-type");
    assert!(
        ct.starts_with("multipart/form-data"),
        "ожидался multipart, пришло {ct}"
    );
    let boundary = ct
        .split("boundary=")
        .nth(1)
        .expect("нет boundary")
        .trim()
        .trim_matches('"')
        .to_string();
    let delim = format!("--{boundary}");
    let start = find_sub(body, delim.as_bytes()).expect("нет boundary в теле") + delim.len();
    let hdr_end = find_sub(&body[start..], b"\r\n\r\n").expect("нет конца заголовков части") + start;
    let part_headers = String::from_utf8_lossy(&body[start..hdr_end]).to_string();
    let data_start = hdr_end + 4;
    let next = find_sub(&body[data_start..], delim.as_bytes()).expect("нет закрывающего boundary")
        + data_start;
    let data = body[data_start..next - 2].to_vec(); // -2: \r\n перед boundary
    (part_headers, data)
}

fn gunzip(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    GzDecoder::new(data).read_to_end(&mut out).unwrap();
    out
}

const SV_TEXT: &str = "NearbySpyDB = { [\"players\"] = { } }";

#[test]
fn sha256_matches_known_vector() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn uploads_gzip_multipart_and_waits_for_status() {
    let sha = sha256_hex(SV_TEXT.as_bytes());
    let stub = stub(vec![
        (
            202,
            r#"{"ok":true,"upload_id":42,"sha256":"x","bytes":10,"gzip_input":true,"status":"queued"}"#,
        ),
        (
            200,
            r#"{"ok":true,"upload_id":42,"status":"done","total":100,"new":7,"updated":3,"skipped":90}"#,
        ),
    ]);
    let url = stub.url.clone();

    let uploader = Uploader::new(&url);
    let outcome = uploader
        .upload_bytes("NearbySpy.lua", SV_TEXT.as_bytes(), &sha, Duration::from_secs(10))
        .expect("загрузка должна пройти");

    match outcome {
        Outcome::Done(rec) => {
            assert_eq!(rec.status, "done");
            assert_eq!(rec.total, 100);
            assert_eq!(rec.new_players, 7);
            assert_eq!(rec.updated, 3);
            assert_eq!(rec.skipped, 90);
            assert_eq!(rec.sha256, sha);
            assert_eq!(rec.bytes, SV_TEXT.len() as u64);
        }
        other => panic!("ожидался Outcome::Done, пришло {other:?}"),
    }

    let reqs = stub.join();
    assert_eq!(reqs.len(), 2, "POST и один опрос статуса");

    let post = &reqs[0];
    assert!(post.head.starts_with("POST /api/sv "), "{}", post.head);
    let (part_headers, data) = multipart_file(&post.head, &post.body);
    assert!(
        part_headers.contains("name=\"sv\""),
        "поле должно называться sv: {part_headers}"
    );
    assert!(
        part_headers.contains(".gz"),
        "имя файла должно оканчиваться на .gz: {part_headers}"
    );
    assert_eq!(&data[..2], &[0x1f, 0x8b], "тело должно быть gzip");
    assert_eq!(gunzip(&data), SV_TEXT.as_bytes(), "gzip должен разжиматься в исходник");

    let poll = &reqs[1];
    assert!(poll.head.starts_with("GET /api/sv/status?"), "{}", poll.head);
    assert!(poll.head.contains("id=42"), "{}", poll.head);
    assert!(poll.head.contains(&sha), "в статусе должен быть sha256");
}

#[test]
fn duplicate_is_not_an_error_and_stops_polling() {
    let sha = sha256_hex(SV_TEXT.as_bytes());
    let stub = stub(vec![(
        409,
        r#"{"ok":false,"error":"duplicate","detail":"this exact file was already uploaded"}"#,
    )]);
    let url = stub.url.clone();

    let outcome = Uploader::new(&url)
        .upload_bytes("NearbySpy.lua", SV_TEXT.as_bytes(), &sha, Duration::from_secs(5))
        .expect("409 не ошибка");

    match outcome {
        Outcome::Duplicate(from_server) => assert_eq!(from_server, sha),
        other => panic!("ожидался Duplicate, пришло {other:?}"),
    }
    let reqs = stub.join();
    assert_eq!(reqs.len(), 1, "после 409 опрашивать нечего");
}

#[test]
fn rate_limit_surfaces_retry_hint() {
    let stub = stub(vec![(
        429,
        r#"{"ok":false,"error":"rate_limited","detail":"too many uploads from this IP: 6/min, 10/hour"}"#,
    )]);
    let url = stub.url.clone();

    let err = Uploader::new(&url)
        .upload_bytes(
            "NearbySpy.lua",
            SV_TEXT.as_bytes(),
            &sha256_hex(SV_TEXT.as_bytes()),
            Duration::from_secs(5),
        )
        .expect_err("429 должен быть ошибкой");
    match err {
        Error::RateLimited(msg) => assert!(msg.contains("6/min"), "{msg}"),
        other => panic!("ожидался RateLimited, пришло {other:?}"),
    }
    let _ = stub.join();
}

#[test]
fn empty_file_is_rejected_locally() {
    let uploader = Uploader::new("http://127.0.0.1:1");
    let err = uploader
        .upload_bytes("NearbySpy.lua", b"", &sha256_hex(b""), Duration::from_secs(1))
        .expect_err("пустой файл отправлять нечего");
    assert!(matches!(err, Error::Rejected { .. }));
}

#[test]
fn failed_job_is_reported_with_server_error() {
    let sha = sha256_hex(SV_TEXT.as_bytes());
    let stub = stub(vec![
        (
            202,
            r#"{"ok":true,"upload_id":7,"sha256":"x","bytes":10,"gzip_input":true,"status":"queued"}"#,
        ),
        (
            200,
            r#"{"ok":true,"upload_id":7,"status":"failed","total":0,"new":0,"updated":0,"skipped":0,"error":"no players table"}"#,
        ),
    ]);
    let url = stub.url.clone();

    let outcome = Uploader::new(&url)
        .upload_bytes("NearbySpy.lua", SV_TEXT.as_bytes(), &sha, Duration::from_secs(10))
        .unwrap();
    match outcome {
        Outcome::Done(rec) => {
            assert_eq!(rec.status, "failed");
            assert_eq!(rec.error.as_deref(), Some("no players table"));
        }
        other => panic!("ожидался Done с failed-статусом, пришло {other:?}"),
    }
    let _ = stub.join();
}

// ---------------------------------------------------------------------------
// Боевой канал: RealmPulse.lua → POST /api/combat/sv с ключом rp_…

const COMBAT_KEY: &str = "rp_0123456789abcdef0123456789abcdef0123456789abcdef";

/// Разбор позиционного массива `runs` на клиенте не нужен — сервер отдаёт
/// счётчики. Проверяем, что уходит именно то, что он ждёт: путь, Bearer с
/// ключом, поле «combat» и gzip внутри.
#[test]
fn combat_upload_sends_bearer_and_combat_field() {
    let stub = stub(vec![(
        200,
        r#"{"ok":true,"runs":2,"runs_new":1,"runs_skipped":1,"encounters":15,"entries":75,"spells":40,"empty_runs":0,"invalid_runs":0,"truncated":false}"#,
    )]);
    let url = stub.url.clone();

    let summary = Uploader::new(&url)
        .upload_combat_bytes("RealmPulse.lua", SV_TEXT.as_bytes(), COMBAT_KEY)
        .expect("боевая выгрузка должна пройти");

    assert_eq!(summary.runs, 2);
    assert_eq!(summary.runs_new, 1);
    assert_eq!(summary.runs_skipped, 1);
    assert_eq!(summary.encounters, 15);
    assert!(!summary.truncated);

    let reqs = stub.join();
    assert_eq!(reqs.len(), 1, "боевой канал отвечает сразу, опроса нет");
    let post = &reqs[0];
    assert!(post.head.starts_with("POST /api/combat/sv "), "{}", post.head);
    let want_auth = format!("Bearer {COMBAT_KEY}");
    assert_eq!(
        header_value(&post.head, "authorization").as_deref(),
        Some(want_auth.as_str()),
        "ключ должен уходить в Authorization: Bearer"
    );

    let (part_headers, data) = multipart_file(&post.head, &post.body);
    assert!(
        part_headers.contains("name=\"combat\""),
        "поле должно называться combat: {part_headers}"
    );
    assert_eq!(&data[..2], &[0x1f, 0x8b], "тело должно быть gzip");
    assert_eq!(gunzip(&data), SV_TEXT.as_bytes());
}

#[test]
fn combat_upload_requires_key_before_network() {
    // Порт 1 закрыт: если код полезет в сеть, тест упадёт по таймауту, а не
    // по понятной ошибке. Ключ проверяется ДО запроса.
    let uploader = Uploader::new("http://127.0.0.1:1");
    let err = uploader
        .upload_combat_bytes("RealmPulse.lua", SV_TEXT.as_bytes(), "  ")
        .expect_err("без ключа отправлять нечего");
    match err {
        Error::Rejected { code, detail } => {
            assert_eq!(code, "no_key");
            assert!(detail.contains("rp_"), "{detail}");
        }
        other => panic!("ожидался Rejected/no_key, пришло {other:?}"),
    }
}

#[test]
fn combat_upload_surfaces_unauthorized() {
    let stub = stub(vec![(
        401,
        r#"{"ok":false,"error":"unauthorized","detail":"нужен персональный ключ rp_… в Authorization: Bearer"}"#,
    )]);
    let url = stub.url.clone();

    let err = Uploader::new(&url)
        .upload_combat_bytes("RealmPulse.lua", SV_TEXT.as_bytes(), COMBAT_KEY)
        .expect_err("401 должен быть ошибкой");
    match err {
        Error::Rejected { code, detail } => {
            assert_eq!(code, "unauthorized");
            assert!(
                detail.contains("rp_"),
                "подсказка про ключ потерялась: {detail}"
            );
        }
        other => panic!("ожидался Rejected/unauthorized, пришло {other:?}"),
    }
    let _ = stub.join();
}
