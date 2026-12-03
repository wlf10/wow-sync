//! «Проверить обновления» — сверка установленной версии с опубликованными.
//!
//! Релизы GPUI-сборки помечаются тегом `gpui-v<semver>` в репозитории: теги без
//! этого префикса принадлежат Tauri-версии, и сравнивать с ними номер нельзя —
//! у двух сборок своя нумерация. Пока такого тега нет, честный ответ «ещё не
//! публиковалось», а не выдуманное «обновлений нет».

const REPO: &str = "wlf10/wow-sync";
const TAG_PREFIX: &str = "gpui-v";

/// Установленная версия — та же, что печатает «О программе».
pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// Опубликованных релизов GPUI-сборки ещё нет.
    NoReleases,
    UpToDate(String),
    Outdated { latest: String, url: String, published: String },
}

/// Разобранный semver: сравнение по числам, а не по строкам (`0.10` > `0.9`).
fn parse(tag: &str) -> Option<(u32, u32, u32)> {
    let tag = tag.strip_prefix(TAG_PREFIX).unwrap_or(tag);
    let mut parts = tag.trim_start_matches('v').split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts
        .next()
        .map(|raw| raw.trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok())
        .unwrap_or(Some(0))?;
    Some((major, minor, patch))
}

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: String,
}

/// Спрашивает GitHub о релизах. Ошибки — строкой для показа в интерфейсе.
pub fn check() -> Result<Status, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=30");
    let mut response = ureq::get(&url)
        .header("User-Agent", "RealmStats")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|err| format!("GitHub недоступен: {err}"))?;

    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|err| format!("не удалось прочитать ответ: {err}"))?;

    let releases: Vec<Release> =
        serde_json::from_str(&body).map_err(|err| format!("неожиданный ответ GitHub: {err}"))?;

    let latest = releases
        .into_iter()
        .filter(|release| release.tag_name.starts_with(TAG_PREFIX))
        .filter_map(|release| parse(&release.tag_name).map(|version| (version, release)))
        .max_by_key(|(version, _)| *version);

    let Some((latest_version, release)) = latest else {
        return Ok(Status::NoReleases);
    };

    let latest_tag = release
        .tag_name
        .trim_start_matches(TAG_PREFIX)
        .trim_start_matches('v')
        .to_string();

    let current = parse(current()).unwrap_or((0, 0, 0));
    if latest_version > current {
        Ok(Status::Outdated {
            latest: latest_tag,
            url: release.html_url,
            published: release.published_at,
        })
    } else {
        Ok(Status::UpToDate(latest_tag))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_numbers_not_strings() {
        assert!(parse("gpui-v0.10.0") > parse("gpui-v0.9.3"));
        assert_eq!(parse("gpui-v0.2"), Some((0, 2, 0)));
        assert_eq!(parse("v0.2.2"), Some((0, 2, 2)));
        assert_eq!(parse("gpui-v0.2.2-beta"), Some((0, 2, 2)));
        assert_eq!(parse("nonsense"), None);
    }

    #[test]
    fn current_version_parses() {
        assert!(parse(current()).is_some());
    }
}
