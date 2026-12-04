//! OS 키체인 래퍼 — macOS 키체인 / Windows 자격 증명 관리자 / Linux Secret Service.
//!
//! 계정 키는 프로필 id 다. 에러 문구에 비밀번호 값을 넣지 않는다.

use crate::i18n::trf;

const SERVICE: &str = "td-export";

/// SSH 비밀번호·키 암호의 키체인 계정 (DB 비밀번호 계정은 프로필 id 그대로)
pub fn ssh_account(profile_id: &str) -> String {
    format!("{profile_id}:ssh")
}

/// 저장된 SSH 접속의 비밀번호·키 암호 계정
pub fn ssh_conn_account(conn_id: &str) -> String {
    format!("ssh-conn:{conn_id}")
}

fn entry(profile_id: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, profile_id)
        .map_err(|e| trf!("키체인 접근 실패: {e}", "Keychain access failed: {e}"))
}

pub fn set_password(profile_id: &str, password: &str) -> Result<(), String> {
    entry(profile_id)?.set_password(password).map_err(|e| {
        trf!(
            "키체인 저장 실패: {e}",
            "Saving to the keychain failed: {e}"
        )
    })
}

/// 항목이 없으면 `Ok(None)`
pub fn get_password(profile_id: &str) -> Result<Option<String>, String> {
    match entry(profile_id)?.get_password() {
        Ok(pw) => Ok(Some(pw)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(trf!(
            "키체인 읽기 실패: {e}",
            "Reading the keychain failed: {e}"
        )),
    }
}

/// 항목이 없어도 성공으로 본다
pub fn delete_password(profile_id: &str) -> Result<(), String> {
    match entry(profile_id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(trf!(
            "키체인 삭제 실패: {e}",
            "Deleting from the keychain failed: {e}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 실제 OS 키체인을 쓰므로 기본 실행에서 제외 — `cargo test -- --ignored keychain` 로 OS 별 확인
    #[test]
    #[ignore]
    fn keychain_roundtrip_on_this_os() {
        let id = "td-export-selftest";
        set_password(id, "p@ss w:rd").unwrap();
        assert_eq!(get_password(id).unwrap().as_deref(), Some("p@ss w:rd"));
        set_password(id, "").unwrap();
        assert_eq!(get_password(id).unwrap().as_deref(), Some(""));
        delete_password(id).unwrap();
        assert_eq!(get_password(id).unwrap(), None);
        delete_password(id).unwrap();
    }
}
