//! 업데이트 확인 — GitHub 최신 릴리즈와 앱 버전을 비교하고, 릴리즈 페이지를 브라우저로 연다.
//!
//! 바깥 요청은 GitHub API 하나이고, 개인 정보는 보내지 않는다 (User-Agent 는 일반 이름).

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use crate::i18n::{tr, trf};
use crate::menu::REPO_URL;

pub const RELEASES_API: &str =
    "https://api.github.com/repos/TeiNam/table-define-exporter/releases/latest";
const USER_AGENT: &str = "table-definer";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub url: String,
    pub has_update: bool,
}

/// "v0.1.60" / "0.1.60" → (0, 1, 60). 사전 릴리즈(-rc 등)·형식이 다른 태그는 None
pub fn parse_version(tag: &str) -> Option<(u64, u64, u64)> {
    let mut parts = tag.trim().trim_start_matches('v').split('.');
    let mut next = || parts.next()?.parse::<u64>().ok();
    let v = (next()?, next()?, next()?);
    parts.next().is_none().then_some(v)
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    matches!((parse_version(latest), parse_version(current)), (Some(l), Some(c)) if l > c)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
}

/// 릴리즈 JSON → (tag_name, html_url). rate limit 등 다른 응답은 Err
pub fn parse_release(json: &str) -> Result<(String, String), String> {
    let r: Release = serde_json::from_str(json).map_err(|e| {
        trf!(
            "릴리즈 정보를 읽을 수 없습니다: {e}",
            "Cannot read the release info: {e}"
        )
    })?;
    Ok((r.tag_name, r.html_url))
}

/// 브라우저로 열어도 되는 주소 — 이 저장소의 하위 경로만
pub fn is_allowed_url(url: &str) -> bool {
    url.starts_with(&format!("{REPO_URL}/"))
}

pub(crate) fn fetch_latest() -> Result<(String, String), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .build()
        .into();
    let body = agent
        .get(RELEASES_API)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .call()
        .and_then(|mut r| r.body_mut().read_to_string())
        .map_err(|e| trf!("업데이트 확인 실패: {e}", "Update check failed: {e}"))?;
    parse_release(&body)
}

#[tauri::command]
pub fn get_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
pub async fn check_update() -> Result<UpdateInfo, String> {
    let (latest, url) = tauri::async_runtime::spawn_blocking(fetch_latest)
        .await
        .map_err(|e| e.to_string())??;
    let current = env!("CARGO_PKG_VERSION").to_string();
    let has_update = is_newer(&latest, &current) && is_allowed_url(&url);
    Ok(UpdateInfo {
        current,
        latest,
        url,
        has_update,
    })
}

#[tauri::command]
pub fn open_release_page(app: AppHandle, url: String) -> Result<(), String> {
    if !is_allowed_url(&url) {
        return Err(tr(
            "허용되지 않은 주소입니다",
            "This address is not allowed",
        ));
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_version_accepts_v_prefix() {
        assert_eq!(parse_version("v0.1.60"), Some((0, 1, 60)));
        assert_eq!(parse_version("0.1.60"), Some((0, 1, 60)));
        assert_eq!(parse_version("latest"), None);
        assert_eq!(parse_version("v1.2"), None);
        assert_eq!(parse_version("v1.2.3-rc1"), None);
    }

    #[test]
    fn is_newer_compares_numerically() {
        assert!(is_newer("v0.1.100", "0.1.52"));
        assert!(is_newer("v1.0.0", "0.9.99"));
        assert!(!is_newer("v0.1.52", "0.1.52"));
        assert!(!is_newer("v0.1.9", "0.1.52"));
        assert!(!is_newer("garbage", "0.1.52"));
    }

    #[test]
    fn parse_release_reads_tag_and_url() {
        let json = r#"{"tag_name":"v0.1.60","html_url":"https://github.com/TeiNam/table-define-exporter/releases/tag/v0.1.60","name":"x"}"#;
        assert_eq!(
            parse_release(json).unwrap(),
            (
                "v0.1.60".to_string(),
                "https://github.com/TeiNam/table-define-exporter/releases/tag/v0.1.60".to_string()
            )
        );
    }

    #[test]
    fn parse_release_rejects_missing_fields() {
        assert!(parse_release(r#"{"message":"API rate limit exceeded"}"#).is_err());
        assert!(parse_release("not json").is_err());
    }

    #[test]
    fn is_allowed_url_only_repo() {
        assert!(is_allowed_url(
            "https://github.com/TeiNam/table-define-exporter/releases/tag/v0.1.60"
        ));
        assert!(is_allowed_url(
            "https://github.com/TeiNam/table-define-exporter/releases"
        ));
        assert!(!is_allowed_url(
            "https://github.com/TeiNam/table-define-exporter"
        ));
        assert!(!is_allowed_url("https://github.com/evil/x"));
        assert!(!is_allowed_url(
            "https://github.com/TeiNam/table-define-exporter.evil.com/"
        ));
        assert!(!is_allowed_url("javascript:alert(1)"));
    }

    /// 실제 GitHub API 호출 — 기본 실행에서 제외 (`cargo test -- --ignored live_release`)
    #[test]
    #[ignore]
    fn live_release_fetch() {
        let (tag, url) = fetch_latest().unwrap();
        assert!(parse_version(&tag).is_some(), "{tag}");
        assert!(is_allowed_url(&url), "{url}");
    }
}
