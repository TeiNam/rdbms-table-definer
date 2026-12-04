//! 프로필 CRUD 커맨드 — 비밀번호는 키체인에만 쓰고 프런트엔드로 돌려주지 않는다.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use tauri::{AppHandle, Manager};

use crate::profile::{Profile, ProfileStore};
use crate::secrets;

/// 저장 시 비밀번호 처리 — 편집 폼에서 칸을 비워 두면 `Keep`
#[derive(Deserialize, Debug, PartialEq)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum PasswordUpdate {
    Keep,
    Set(String),
}

pub fn store(app: &AppHandle) -> Result<ProfileStore, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("설정 폴더 위치를 찾을 수 없습니다: {e}"))?;
    Ok(ProfileStore::new(dir.join("profiles.json")))
}

fn new_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("{nanos:x}")
}

#[tauri::command]
pub fn list_profiles(app: AppHandle) -> Result<Vec<Profile>, String> {
    store(&app)?.load()
}

#[tauri::command]
pub fn save_profile(
    app: AppHandle,
    profile: Profile,
    password: PasswordUpdate,
) -> Result<Profile, String> {
    let store = store(&app)?;
    let profiles = store.load()?;
    let is_new = profile.id.trim().is_empty();
    let profile = if is_new {
        Profile {
            id: new_id(),
            ..profile
        }
    } else {
        profile
    }
    .tidy();
    profile.validate(&profiles)?;

    // 새 프로필은 항상 키체인 항목을 만든다 (빈 비밀번호 DB 도 실행할 수 있게)
    match (&password, is_new) {
        (PasswordUpdate::Set(pw), _) => secrets::set_password(&profile.id, pw)?,
        (PasswordUpdate::Keep, true) => secrets::set_password(&profile.id, "")?,
        (PasswordUpdate::Keep, false) => {}
    }

    let replaced = profiles.iter().any(|p| p.id == profile.id);
    let next: Vec<Profile> = if replaced {
        profiles
            .into_iter()
            .map(|p| {
                if p.id == profile.id {
                    profile.clone()
                } else {
                    p
                }
            })
            .collect()
    } else {
        profiles.into_iter().chain([profile.clone()]).collect()
    };
    store.save(&next)?;
    Ok(profile)
}

#[tauri::command]
pub fn delete_profile(app: AppHandle, id: String) -> Result<(), String> {
    let store = store(&app)?;
    let next: Vec<Profile> = store.load()?.into_iter().filter(|p| p.id != id).collect();
    store.save(&next)?;
    secrets::delete_password(&id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_update_deserializes() {
        let keep: PasswordUpdate = serde_json::from_str(r#"{"kind":"keep"}"#).unwrap();
        assert_eq!(keep, PasswordUpdate::Keep);
        let set: PasswordUpdate = serde_json::from_str(r#"{"kind":"set","value":""}"#).unwrap();
        assert_eq!(set, PasswordUpdate::Set(String::new()));
    }
}
