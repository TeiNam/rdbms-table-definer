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
    remove_profile(&store(&app)?, &id, secrets::delete_password)
}

/// 프로필 삭제 — 비밀번호(키체인) 삭제를 받아서 순서를 테스트로 고정한다
fn remove_profile(
    store: &ProfileStore,
    id: &str,
    delete_secret: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    let profiles = store.load()?;
    // 키체인부터 지운다 — 실패하면 목록에 남아 다시 시도할 수 있다 (없는 항목은 성공으로 본다)
    delete_secret(id)?;
    let next: Vec<Profile> = profiles.into_iter().filter(|p| p.id != id).collect();
    store.save(&next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delete_keeps_profile_when_keychain_delete_fails() {
        // 키체인 삭제가 실패하면 목록에 남겨 다시 지울 수 있게 해야 한다 (비밀번호가 고아로 남지 않게)
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path().join("profiles.json"));
        let json = r#"[{"id":"1","name":"a","dbType":"mysql","endpoint":"h","port":null,"user":"u",
            "database":null,"targetDb":"","exceptTables":"","sslMode":null,"sslCa":null,
            "skipDefiner":false}]"#;
        std::fs::write(dir.path().join("profiles.json"), json).unwrap();
        let err = remove_profile(&store, "1", |_| Err("키체인 잠김".into())).unwrap_err();
        assert!(err.contains("키체인 잠김"));
        assert_eq!(store.load().unwrap().len(), 1);
        remove_profile(&store, "1", |_| Ok(())).unwrap();
        assert!(store.load().unwrap().is_empty());
    }

    #[test]
    fn password_update_deserializes() {
        let keep: PasswordUpdate = serde_json::from_str(r#"{"kind":"keep"}"#).unwrap();
        assert_eq!(keep, PasswordUpdate::Keep);
        let set: PasswordUpdate = serde_json::from_str(r#"{"kind":"set","value":""}"#).unwrap();
        assert_eq!(set, PasswordUpdate::Set(String::new()));
    }
}
