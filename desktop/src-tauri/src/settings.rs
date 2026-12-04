//! 앱 설정 — 언어, 시작할 때 업데이트 자동 확인, 마지막으로 고른 저장 경로. `settings.json` (앱 설정 폴더)

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::i18n::{Lang, set_lang, tr};
use crate::json_store::JsonStore;

fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// None 이면 아직 고르지 않음 — 화면이 OS 언어로 정해 저장한다
    pub language: Option<Lang>,
    #[serde(default = "yes")]
    pub check_updates_on_startup: bool,
    /// 마지막으로 고른 저장 경로 — 폴더가 없어져도 지우지 않는다 (외장 디스크가 다시 꽂힐 수 있음)
    #[serde(default)]
    pub output_dir: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: None,
            check_updates_on_startup: true,
            output_dir: None,
        }
    }
}

fn store(app: &AppHandle) -> Result<JsonStore<Settings>, String> {
    let dir = app.path().app_config_dir().map_err(|e| {
        format!(
            "{}: {e}",
            tr(
                "설정 폴더 위치를 찾을 수 없습니다",
                "Cannot locate the settings folder"
            )
        )
    })?;
    Ok(JsonStore::new(dir.join("settings.json")))
}

/// 읽기 실패(깨진 파일 등)는 기본값 — 설정 때문에 앱이 막히지 않게 (다음 저장이 덮어쓴다)
pub fn load_settings(app: &AppHandle) -> Settings {
    store(app).and_then(|s| s.load()).unwrap_or_default()
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> Settings {
    load_settings(&app)
}

/// 시작할 때 쓸 저장 경로 — 저장된 폴더가 지금 있을 때만
pub fn startup_output_dir(saved: Option<&Path>) -> Option<&Path> {
    saved.filter(|p| p.is_dir())
}

#[tauri::command]
pub fn get_startup_output_dir(app: AppHandle) -> Option<PathBuf> {
    let saved = load_settings(&app).output_dir;
    startup_output_dir(saved.as_deref()).map(Path::to_path_buf)
}

#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    store(&app)?.save(&settings)?;
    if let Some(lang) = settings.language {
        set_lang(lang);
        // 메뉴 문구도 새 언어로
        let menu = crate::menu::build_menu(&app).map_err(|e| e.to_string())?;
        app.set_menu(menu).map_err(|e| e.to_string())?;
    }
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json_store::JsonStore;

    #[test]
    fn settings_default_checks_updates() {
        let s = Settings::default();
        assert!(s.check_updates_on_startup);
        assert_eq!(s.language, None);
    }

    #[test]
    fn settings_json_without_flag_defaults_true() {
        let s: Settings = serde_json::from_str(r#"{"language":"en"}"#).unwrap();
        assert!(s.check_updates_on_startup);
        assert_eq!(s.language, Some(crate::i18n::Lang::En));
    }

    #[test]
    fn old_settings_json_has_no_output_dir() {
        let s: Settings =
            serde_json::from_str(r#"{"language":"ko","checkUpdatesOnStartup":true}"#).unwrap();
        assert_eq!(s.output_dir, None);
    }

    #[test]
    fn startup_output_dir_only_if_folder_exists() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(startup_output_dir(Some(dir.path())), Some(dir.path()));
        // 지워졌거나 빠진 디스크면 None — 화면이 다운로드 폴더로 돌아간다
        let gone = dir.path().join("gone");
        assert_eq!(startup_output_dir(Some(&gone)), None);
        assert_eq!(startup_output_dir(None), None);
    }

    #[test]
    fn json_store_roundtrip_and_corrupt_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let store: JsonStore<Settings> = JsonStore::new(path.clone());
        assert_eq!(store.load().unwrap(), Settings::default());
        let s = Settings {
            language: Some(crate::i18n::Lang::En),
            check_updates_on_startup: false,
            output_dir: Some(dir.path().to_path_buf()),
        };
        store.save(&s).unwrap();
        assert_eq!(store.load().unwrap(), s);
        std::fs::write(&path, "{broken").unwrap();
        assert!(store.load().is_err());
        assert!(dir.path().join("settings.json.bak").exists());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{broken");
    }
}
