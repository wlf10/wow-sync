//! Server statistics for the window's Stats tab.
//!
//! The site already builds these aggregates for its front page and caches them
//! for 60 seconds, so the app only reads a JSON contract:
//! `GET /api/stats?tz=<IANA zone>` (see `site/api_stats.go`). Parsing the HTML
//! page instead would break silently on every layout change.

use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::upload::Error;

/// One bucket of an aggregate: a class, a faction, an hour, a level.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Kv {
    pub name: String,
    pub count: i64,
}

/// A class split by faction — the site draws these as stacked bars.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClassFaction {
    pub class: String,
    pub alliance: i64,
    pub horde: i64,
    #[serde(default)]
    pub other: i64,
    pub total: i64,
}

/// Flat form of the site's `models.Overview`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Stats {
    pub generated_at: i64,
    pub total: i64,
    pub today: i64,
    pub new_today: i64,
    #[serde(default)]
    pub classes: Vec<Kv>,
    #[serde(default)]
    pub class_faction: Vec<ClassFaction>,
    #[serde(default)]
    pub factions: Vec<Kv>,
    #[serde(default)]
    pub races: Vec<Kv>,
    #[serde(default)]
    pub levels: Vec<Kv>,
    /// Unique players per hour over the last 24 hours.
    #[serde(default)]
    pub online: Vec<Kv>,
    /// `[weekday][hour]` for 28 days; weekday 0 = Monday.
    #[serde(default)]
    pub prime_heat: Vec<Vec<i64>>,
}

/// Largest value in one bucket list — the window scales each group (classes,
/// factions, levels) by its own maximum: a global maximum would flatten every
/// other chart, because factions are an order of magnitude bigger than a
/// single class.
pub fn max_of(list: &[Kv]) -> i64 {
    list.iter().map(|kv| kv.count).max().unwrap_or(0)
}

/// Reads the aggregates from the site. `tz` is an IANA name such as
/// `Europe/Moscow`: the prime-time matrix is bucketed by the viewer's hours.
pub fn fetch(site: &str, tz: &str) -> Result<Stats, Error> {
    let agent = ureq::Agent::config_builder()
        // 4xx/5xx carry a JSON body worth reading, not a transport failure.
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .new_agent();

    let url = format!("{}/api/stats", site.trim().trim_end_matches('/'));
    let mut resp = agent
        .get(&url)
        .query("tz", tz)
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
            detail: body.trim().to_string(),
        });
    }
    serde_json::from_str(&body).map_err(|e| Error::Protocol(format!("stats without JSON: {e}")))
}
