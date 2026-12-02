//! Uploading SavedVariables to the site.
//!
//! The file is parsed by the SERVER (foragerstats.com, the sv_jobs queue in Go),
//! so the client needs no Lua parser: it sends the bytes and reads the job
//! status.
//!
//! Contract of /api/sv (checked against site/api_sv.go, 01.12.2026):
//!   POST multipart/form-data, field "sv", gzip detected by magic bytes;
//!   202 {ok, upload_id, sha256, bytes, gzip_input, status, status_url};
//!   409 duplicate by sha256; 413 too_big (limit 128 MB); 429 rate_limited
//!   (6/min and 10/hour per IP);
//!   GET /api/sv/status?id=&sha256= → queued | running | done | failed
//!   with counters total / new / updated / skipped.

use crate::state::{now_unix, UploadRecord};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, Instant};

pub const DEFAULT_SITE: &str = "https://foragerstats.com";
/// svMaxBytes on the server: 128 MB. Checked locally so we do not waste traffic.
pub const MAX_BYTES: u64 = 128 << 20;
/// How long we wait for the server-side parse. A large file takes tens of seconds.
pub const POLL_TIMEOUT: Duration = Duration::from_secs(120);
const POLL_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub enum Error {
    Io(String),
    Net(String),
    TooBig(u64),
    RateLimited(String),
    Rejected { code: String, detail: String },
    Protocol(String),
    Timeout,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "не удалось прочитать файл: {e}"),
            Error::Net(e) => write!(f, "сеть: {e}"),
            Error::TooBig(n) => write!(
                f,
                "файл {n} байт больше предела сервера ({} МБ)",
                MAX_BYTES >> 20
            ),
            Error::RateLimited(d) => write!(f, "лимит заливок исчерпан: {d}"),
            Error::Rejected { code, detail } => write!(f, "сервер отказал ({code}): {detail}"),
            Error::Protocol(e) => write!(f, "неожиданный ответ сервера: {e}"),
            Error::Timeout => write!(f, "сервер не закончил разбор за отведённое время"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone)]
pub enum Outcome {
    /// The job reached a terminal state (status in the record: "done" or "failed").
    Done(UploadRecord),
    /// This exact file was uploaded before — do not spend the limit.
    Duplicate(String),
}

/// Result of POST /api/sv. A 409 is not a transport error but "already accepted".
enum Post {
    Accepted(Accepted),
    Duplicate,
}

#[derive(Debug, Deserialize)]
pub struct Accepted {
    pub upload_id: i64,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub bytes: u64,
}

#[derive(Debug, Deserialize)]
pub struct JobStatus {
    pub upload_id: i64,
    pub status: String,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub new: i64,
    #[serde(default)]
    pub updated: i64,
    #[serde(default)]
    pub skipped: i64,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ApiError {
    #[serde(default)]
    error: String,
    #[serde(default)]
    detail: String,
}

impl JobStatus {
    pub fn finished(&self) -> bool {
        matches!(self.status.as_str(), "done" | "failed")
    }
}

pub struct Uploader {
    site: String,
    agent: ureq::Agent,
}

impl Uploader {
    pub fn new(site: &str) -> Uploader {
        // http_status_as_error(false): 409/413/429 are not "transport errors"
        // for us but meaningful answers with a JSON body.
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(300)))
            .build()
            .new_agent();
        Uploader {
            site: site.trim().trim_end_matches('/').to_string(),
            agent,
        }
    }

    pub fn site(&self) -> &str {
        &self.site
    }

    /// Full pass: upload plus waiting for the parse result.
    pub fn upload_file(&self, path: &Path) -> Result<Outcome, Error> {
        let raw = std::fs::read(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
        let sha = sha256_hex(&raw);
        self.upload_bytes(path.to_string_lossy().as_ref(), &raw, &sha, POLL_TIMEOUT)
    }

    /// Upload of already-read bytes (handier for tests and the shell).
    pub fn upload_bytes(
        &self,
        filename: &str,
        raw: &[u8],
        sha: &str,
        poll_timeout: Duration,
    ) -> Result<Outcome, Error> {
        if raw.len() as u64 > MAX_BYTES {
            return Err(Error::TooBig(raw.len() as u64));
        }
        if raw.is_empty() {
            return Err(Error::Rejected {
                code: "empty".into(),
                detail: "файл пустой".into(),
            });
        }
        let gz = gzip(raw).map_err(|e| Error::Io(format!("gzip: {e}")))?;
        let accepted = match self.post(filename, &gz, sha)? {
            // The file was accepted earlier: the parse ran (or is running) in
            // that job, there is nothing to repeat and the 10/hour limit must
            // not be spent.
            Post::Duplicate => return Ok(Outcome::Duplicate(sha.to_string())),
            Post::Accepted(a) => a,
        };
        let status = self.wait(accepted.upload_id, sha, poll_timeout)?;
        Ok(Outcome::Done(UploadRecord {
            sha256: sha.to_string(),
            file: filename.to_string(),
            bytes: raw.len() as u64,
            uploaded_at: now_unix(),
            status: status.status.clone(),
            total: status.total,
            new_players: status.new,
            updated: status.updated,
            skipped: status.skipped,
            // The server sends "error": "" for successful jobs — that is not an error.
            error: status.error.filter(|e| !e.trim().is_empty()),
        }))
    }

    fn post(&self, filename: &str, gz: &[u8], sha: &str) -> Result<Post, Error> {
        let fname = format!("{filename}.gz");
        let part = ureq::unversioned::multipart::Part::bytes(gz).file_name(&fname);
        let form = ureq::unversioned::multipart::Form::new().part("sv", part);
        let url = format!("{}/api/sv", self.site);
        let mut resp = self
            .agent
            .post(&url)
            .send(form)
            .map_err(|e| Error::Net(e.to_string()))?;
        let code = resp.status().as_u16();
        let body = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| Error::Protocol(e.to_string()))?;
        match code {
            200 | 202 => Ok(Post::Accepted(
                serde_json::from_str::<Accepted>(&body)
                    .map_err(|e| Error::Protocol(format!("202 без JSON: {e}: {body}")))?,
            )),
            409 => {
                let _ = sha;
                Ok(Post::Duplicate)
            }
            413 => Err(Error::TooBig(gz.len() as u64)),
            429 => Err(Error::RateLimited(api_error(&body))),
            _ => Err(Error::Rejected {
                code: code.to_string(),
                detail: api_error(&body),
            }),
        }
    }

    /// Poll the job until a terminal status. The server parses the file in a
    /// queue, so 202 means "accepted", not "done".
    pub fn wait(&self, id: i64, sha: &str, timeout: Duration) -> Result<JobStatus, Error> {
        let started = Instant::now();
        loop {
            let st = self.status(id, sha)?;
            if st.finished() {
                return Ok(st);
            }
            if started.elapsed() >= timeout {
                return Err(Error::Timeout);
            }
            std::thread::sleep(POLL_INTERVAL);
        }
    }

    pub fn status(&self, id: i64, sha: &str) -> Result<JobStatus, Error> {
        let url = format!("{}/api/sv/status?id={}&sha256={}", self.site, id, sha);
        let mut resp = self
            .agent
            .get(&url)
            .call()
            .map_err(|e| Error::Net(e.to_string()))?;
        let code = resp.status().as_u16();
        let body = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| Error::Protocol(e.to_string()))?;
        if code != 200 {
            return Err(Error::Rejected {
                code: code.to_string(),
                detail: api_error(&body),
            });
        }
        serde_json::from_str(&body).map_err(|e| Error::Protocol(format!("статус без JSON: {e}")))
    }
}

fn api_error(body: &str) -> String {
    match serde_json::from_str::<ApiError>(body) {
        Ok(e) if !e.detail.is_empty() => format!("{}: {}", e.error, e.detail),
        Ok(e) if !e.error.is_empty() => e.error,
        _ => body.trim().to_string(),
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn gzip(bytes: &[u8]) -> io::Result<Vec<u8>> {
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(bytes)?;
    enc.finish()
}

// ---------------------------------------------------------------------------
// RealmPulse combat statistics: POST /api/combat/sv (key rp_…)
//
// RealmPulse.lua is parsed by the server (site/api_combat_sv.go), so the client
// only has to hand over the bytes. Difference from NearbySpy: the channel
// requires a personal key — fights belong to an account and the key identifies
// the owner. The answer comes back immediately with counters: the file is small,
// no queue is needed here.

/// Result of accepting a combat file. The fields match the site response.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct CombatSummary {
    pub runs: i64,
    pub runs_new: i64,
    pub runs_skipped: i64,
    #[serde(default)]
    pub encounters: i64,
    #[serde(default)]
    pub entries: i64,
    #[serde(default)]
    pub spells: i64,
    /// Runs without a single fight: the server does not store them (nothing to show).
    #[serde(default)]
    pub empty_runs: i64,
    /// Runs without a start time: the run id *is* the start time, and without
    /// it deduplication on ingest does not work.
    #[serde(default)]
    pub invalid_runs: i64,
    /// The file held more runs than the server takes at once.
    #[serde(default)]
    pub truncated: bool,
}

impl Uploader {
    /// Upload of a combat file. The key is mandatory: without it the server
    /// answers 401, and it is better to say so before the network round-trip —
    /// clearer for the user.
    pub fn upload_combat_file(&self, path: &Path, key: &str) -> Result<CombatSummary, Error> {
        let raw = std::fs::read(path)
            .map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
        self.upload_combat_bytes(&path.to_string_lossy(), &raw, key)
    }

    pub fn upload_combat_bytes(
        &self,
        filename: &str,
        raw: &[u8],
        key: &str,
    ) -> Result<CombatSummary, Error> {
        let key = key.trim();
        if !key.starts_with("rp_") {
            return Err(Error::Rejected {
                code: "no_key".into(),
                detail: "нужен персональный ключ rp_… (сайт → профиль → API-ключи)".into(),
            });
        }
        if raw.len() as u64 > MAX_BYTES {
            return Err(Error::TooBig(raw.len() as u64));
        }
        if raw.is_empty() {
            return Err(Error::Rejected {
                code: "empty".into(),
                detail: "файл пустой".into(),
            });
        }

        let gz = gzip(raw).map_err(|e| Error::Io(format!("gzip: {e}")))?;
        let fname = format!("{filename}.gz");
        let part = ureq::unversioned::multipart::Part::bytes(&gz).file_name(&fname);
        let form = ureq::unversioned::multipart::Form::new().part("combat", part);
        let url = format!("{}/api/combat/sv", self.site);

        let mut resp = self
            .agent
            .post(&url)
            .header("Authorization", &format!("Bearer {key}"))
            .send(form)
            .map_err(|e| Error::Net(e.to_string()))?;
        let code = resp.status().as_u16();
        let body = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| Error::Protocol(e.to_string()))?;

        match code {
            200 | 202 => serde_json::from_str::<CombatSummary>(&body)
                .map_err(|e| Error::Protocol(format!("ответ без счётчиков: {e}: {body}"))),
            401 => Err(Error::Rejected {
                code: "unauthorized".into(),
                detail: api_error(&body),
            }),
            413 => Err(Error::TooBig(gz.len() as u64)),
            429 => Err(Error::RateLimited(api_error(&body))),
            _ => Err(Error::Rejected {
                code: code.to_string(),
                detail: api_error(&body),
            }),
        }
    }
}
