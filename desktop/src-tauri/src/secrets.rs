//! OS 키체인 래퍼 — macOS 키체인 / Windows 자격 증명 관리자 / Linux Secret Service.
//!
//! 계정 키는 프로필 id 다. 에러 문구에 비밀번호 값을 넣지 않는다.

const SERVICE: &str = "td-export";

fn entry(profile_id: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, profile_id).map_err(|e| format!("키체인 접근 실패: {e}"))
}

pub fn set_password(profile_id: &str, password: &str) -> Result<(), String> {
    entry(profile_id)?
        .set_password(password)
        .map_err(|e| format!("키체인 저장 실패: {e}"))
}

/// 항목이 없으면 `Ok(None)`
pub fn get_password(profile_id: &str) -> Result<Option<String>, String> {
    match entry(profile_id)?.get_password() {
        Ok(pw) => Ok(Some(pw)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("키체인 읽기 실패: {e}")),
    }
}

/// 항목이 없어도 성공으로 본다
pub fn delete_password(profile_id: &str) -> Result<(), String> {
    match entry(profile_id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("키체인 삭제 실패: {e}")),
    }
}
