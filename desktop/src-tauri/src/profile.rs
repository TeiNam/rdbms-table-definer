//! 접속 프로필 — 타입, 검증, 결과 폴더 이름, `profiles.json` 저장소.
//!
//! 비밀번호는 이 타입에 두지 않는다 (키체인 전용, `secrets` 모듈). 그래서 JSON 에는 절대 남지 않는다.

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// DB 종류 — 직렬화 값이 CLI `--db-type` 값과 같다
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DbKind {
    Mysql,
    Postgres,
}

impl DbKind {
    pub fn cli_value(self) -> &'static str {
        match self {
            DbKind::Mysql => "mysql",
            DbKind::Postgres => "postgres",
        }
    }

    pub fn default_port(self) -> u16 {
        match self {
            DbKind::Mysql => 3306,
            DbKind::Postgres => 5432,
        }
    }
}

/// TLS 모드 — 직렬화 값이 CLI `--ssl-mode` 값과 같다
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SslMode {
    Disable,
    Prefer,
    Require,
    VerifyCa,
    VerifyFull,
}

impl SslMode {
    pub fn cli_value(self) -> &'static str {
        match self {
            SslMode::Disable => "disable",
            SslMode::Prefer => "prefer",
            SslMode::Require => "require",
            SslMode::VerifyCa => "verify-ca",
            SslMode::VerifyFull => "verify-full",
        }
    }
}

/// 운영 환경 — 목록 그룹과 실행 순서(prd → stg → dev → 미지정)에 쓴다
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Environment {
    Prd,
    Stg,
    Dev,
}

/// 태그 하나의 최대 길이(문자 수)
pub const MAX_TAG_LEN: usize = 32;

/// 저장된 DB 접속 정보 하나
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub db_type: DbKind,
    pub endpoint: String,
    pub port: Option<u16>,
    pub user: String,
    pub database: Option<String>,
    /// 쉼표 구분 스키마 목록 (빈 값 = 전체)
    pub target_db: String,
    /// 쉼표 구분 제외 테이블 패턴 (빈 값 = 없음)
    pub except_tables: String,
    pub ssl_mode: Option<SslMode>,
    pub ssl_ca: Option<PathBuf>,
    pub skip_definer: bool,
    /// 1차 버전 파일에는 없으므로 기본값(None = 미지정)
    #[serde(default)]
    pub environment: Option<Environment>,
    /// 자유 분류 태그 (1차 버전 파일에는 없음)
    #[serde(default)]
    pub tags: Vec<String>,
}

fn is_blank(s: &str) -> bool {
    s.trim().is_empty()
}

impl Profile {
    /// 저장 전 정리 — 태그 trim, 빈 값 제거, 대소문자 무시 중복 제거(처음 것 유지)
    pub fn tidy(self) -> Profile {
        let mut seen = std::collections::HashSet::new();
        let tags = self
            .tags
            .iter()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty() && seen.insert(t.to_lowercase()))
            .map(String::from)
            .collect();
        Profile { tags, ..self }
    }

    /// 저장 전 검증. `others` 는 저장소의 전체 목록 (자기 자신 포함 가능).
    pub fn validate(&self, others: &[Profile]) -> Result<(), String> {
        if is_blank(&self.name) {
            return Err("이름(Name)을 입력하세요".into());
        }
        if is_blank(&self.endpoint) {
            return Err("Endpoint 를 입력하세요".into());
        }
        if is_blank(&self.user) {
            return Err("User 를 입력하세요".into());
        }
        if self.port == Some(0) {
            return Err("Port 는 1~65535 사이여야 합니다".into());
        }
        if self.db_type == DbKind::Postgres && self.database.as_deref().is_none_or(is_blank) {
            return Err("PostgreSQL 은 Database 를 입력해야 합니다".into());
        }
        if self.tags.iter().any(|t| t.chars().count() > MAX_TAG_LEN) {
            return Err(format!("태그는 {MAX_TAG_LEN}자 이하여야 합니다"));
        }
        if self.ssl_ca.is_some()
            && !matches!(self.ssl_mode, Some(SslMode::VerifyCa | SslMode::VerifyFull))
        {
            return Err("CA 파일은 SSL 모드 verify-ca 또는 verify-full 과 함께 쓰세요".into());
        }
        // 실제 결과 폴더 이름으로, 대소문자 무시(macOS·Windows 파일 시스템)로 비교 — 겹치면 결과를 덮어쓴다
        let folder = folder_name(&self.name).to_lowercase();
        if others
            .iter()
            .any(|o| o.id != self.id && folder_name(&o.name).to_lowercase() == folder)
        {
            return Err(format!(
                "결과 폴더 이름(\"{}\")이 겹치는 프로필이 있습니다 — 이름을 바꾸세요",
                folder_name(&self.name)
            ));
        }
        Ok(())
    }
}

const WINDOWS_RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// 프로필 이름을 결과 하위 폴더 이름으로 바꾼다 — 저장 폴더 밖으로 나가거나 장치 이름이 되지 않게.
pub fn folder_name(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = replaced.trim_matches(|c: char| c.is_whitespace() || c == '.');
    if trimmed.is_empty() {
        return "_".into();
    }
    let stem = trimmed.split('.').next().unwrap_or(trimmed);
    if WINDOWS_RESERVED
        .iter()
        .any(|r| r.eq_ignore_ascii_case(stem))
    {
        return format!("_{trimmed}");
    }
    trimmed.into()
}

/// `profiles.json` 파일 저장소
pub struct ProfileStore {
    path: PathBuf,
}

impl ProfileStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    fn sibling(&self, suffix: &str) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(suffix);
        self.path.with_file_name(name)
    }

    /// 파일이 없으면 빈 목록. 깨진 파일은 덮어쓰지 않고 `.bak` 으로 복사해 둔 뒤 에러를 돌려준다.
    pub fn load(&self) -> Result<Vec<Profile>, String> {
        let text = match fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(format!("프로필 파일을 읽을 수 없습니다: {e}")),
        };
        serde_json::from_str(&text).map_err(|e| {
            let backup = self.sibling(".bak");
            match fs::copy(&self.path, &backup) {
                Ok(_) => format!(
                    "프로필 파일({})을 읽을 수 없어 {} 으로 백업했습니다. \
                     원본 파일을 옮기거나 지우면 빈 목록으로 새로 시작합니다: {e}",
                    self.path.display(),
                    backup.display()
                ),
                Err(copy_err) => format!(
                    "프로필 파일({})을 읽을 수 없고 백업도 실패했습니다. \
                     직접 복사해 둔 뒤 원본 파일을 옮기거나 지우면 새로 시작합니다: {e} / {copy_err}",
                    self.path.display()
                ),
            }
        })
    }

    /// 임시 파일에 쓰고 rename — 저장 도중 죽어도 기존 목록이 깨지지 않는다.
    pub fn save(&self, profiles: &[Profile]) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("설정 폴더 생성 실패: {e}"))?;
        }
        let json = serde_json::to_string_pretty(profiles)
            .map_err(|e| format!("프로필 직렬화 실패: {e}"))?;
        let tmp = self.sibling(".tmp");
        let write = || -> std::io::Result<()> {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(json.as_bytes())?;
            file.sync_all()?;
            fs::rename(&tmp, &self.path)
        };
        write().map_err(|e| format!("프로필 저장 실패: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mysql(id: &str, name: &str) -> Profile {
        Profile {
            id: id.into(),
            name: name.into(),
            db_type: DbKind::Mysql,
            endpoint: "db.local".into(),
            port: None,
            user: "admin".into(),
            database: None,
            target_db: String::new(),
            except_tables: String::new(),
            ssl_mode: None,
            ssl_ca: None,
            skip_definer: false,
            environment: None,
            tags: Vec::new(),
        }
    }

    #[test]
    fn loads_profile_without_environment_and_tags() {
        // 1차 버전이 저장한 형식 — 두 키가 없다
        let json = r#"{"id":"1","name":"a","dbType":"mysql","endpoint":"h","port":null,
            "user":"u","database":null,"targetDb":"","exceptTables":"","sslMode":null,
            "sslCa":null,"skipDefiner":false}"#;
        let p: Profile = serde_json::from_str(json).unwrap();
        assert_eq!(p.environment, None);
        assert!(p.tags.is_empty());
    }

    #[test]
    fn environment_serializes_lowercase() {
        let p = Profile {
            environment: Some(Environment::Prd),
            ..mysql("1", "a")
        };
        assert!(
            serde_json::to_string(&p)
                .unwrap()
                .contains(r#""environment":"prd""#)
        );
    }

    #[test]
    fn tidy_tags_trims_dedupes_and_drops_empty() {
        let tags = [" shop ", "", "Shop", "정산", "  "]
            .map(String::from)
            .to_vec();
        let p = Profile {
            tags,
            ..mysql("1", "a")
        }
        .tidy();
        assert_eq!(p.tags, ["shop", "정산"]);
    }

    #[test]
    fn validate_rejects_long_tag() {
        let p = Profile {
            tags: vec!["가".repeat(MAX_TAG_LEN + 1)],
            ..mysql("1", "a")
        };
        assert!(p.validate(&[]).unwrap_err().contains("태그"));
        let p = Profile {
            tags: vec!["가".repeat(MAX_TAG_LEN)],
            ..mysql("1", "a")
        };
        assert!(p.validate(&[]).is_ok());
    }

    #[test]
    fn folder_name_strips_path_chars() {
        assert_eq!(folder_name("../a/b"), "_a_b");
        assert_eq!(folder_name(r#"a:b*c?"d<e>f|g\h"#), "a_b_c__d_e_f_g_h");
    }

    #[test]
    fn folder_name_windows_reserved() {
        assert_eq!(folder_name("con"), "_con");
        assert_eq!(folder_name("Nul.txt"), "_Nul.txt");
        assert_eq!(folder_name("COM1"), "_COM1");
        assert_eq!(folder_name("console"), "console");
    }

    #[test]
    fn folder_name_empty_after_trim() {
        assert_eq!(folder_name(" .. "), "_");
        assert_eq!(folder_name(""), "_");
    }

    #[test]
    fn folder_name_replaces_control_chars() {
        assert_eq!(folder_name("a\nb\tc"), "a_b_c");
    }

    #[test]
    fn validate_rejects_case_insensitive_duplicate() {
        let others = vec![mysql("1", "Prod")];
        assert!(mysql("2", "prod").validate(&others).is_err());
        assert!(mysql("1", "prod").validate(&others).is_ok());
    }

    #[test]
    fn validate_rejects_names_mapping_to_same_folder() {
        // 이름은 달라도 folder_name 이 같으면 결과 폴더가 겹쳐 덮어쓰므로 거절
        let others = vec![mysql("1", "운영")];
        assert!(mysql("2", "운영.").validate(&others).is_err());
        let others = vec![mysql("1", "a/b")];
        assert!(mysql("2", "A:B").validate(&others).is_err());
        let others = vec![mysql("1", "con")];
        assert!(mysql("2", "_con").validate(&others).is_err());
        assert!(mysql("2", "운영-2").validate(&[mysql("1", "운영")]).is_ok());
    }

    #[test]
    fn validate_requires_name_endpoint_user() {
        assert!(mysql("1", "  ").validate(&[]).is_err());
        let p = Profile {
            endpoint: " ".into(),
            ..mysql("1", "a")
        };
        assert!(p.validate(&[]).unwrap_err().contains("Endpoint"));
        let p = Profile {
            user: "".into(),
            ..mysql("1", "a")
        };
        assert!(p.validate(&[]).unwrap_err().contains("User"));
    }

    #[test]
    fn validate_rejects_port_zero() {
        let p = Profile {
            port: Some(0),
            ..mysql("1", "a")
        };
        assert!(p.validate(&[]).is_err());
    }

    #[test]
    fn validate_postgres_requires_database() {
        let p = Profile {
            db_type: DbKind::Postgres,
            database: Some(" ".into()),
            ..mysql("1", "a")
        };
        assert!(p.validate(&[]).unwrap_err().contains("Database"));
        let p = Profile {
            database: Some("app".into()),
            ..p
        };
        assert!(p.validate(&[]).is_ok());
    }

    #[test]
    fn validate_ssl_ca_requires_verify_mode() {
        let p = Profile {
            ssl_mode: Some(SslMode::Require),
            ssl_ca: Some("/ca.pem".into()),
            ..mysql("1", "a")
        };
        assert!(p.validate(&[]).is_err());
        let p = Profile {
            ssl_mode: Some(SslMode::VerifyFull),
            ..p
        };
        assert!(p.validate(&[]).is_ok());
    }

    #[test]
    fn save_then_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path().join("sub").join("profiles.json"));
        let profiles = vec![mysql("1", "a"), mysql("2", "b")];
        store.save(&profiles).unwrap();
        assert_eq!(store.load().unwrap(), profiles);
        assert!(!dir.path().join("sub").join("profiles.json.tmp").exists());
    }

    #[test]
    fn load_missing_file_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path().join("profiles.json"));
        assert!(store.load().unwrap().is_empty());
    }

    #[test]
    fn load_corrupt_file_keeps_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        std::fs::write(&path, "{not json").unwrap();
        let store = ProfileStore::new(path.clone());
        let err = store.load().unwrap_err();
        assert!(err.contains("profiles.json.bak"));
        // 사용자가 스스로 빠져나올 수 있게 원본 경로와 복구 방법을 알려준다
        assert!(err.contains(&path.display().to_string()));
        assert!(err.contains("옮기거나 지우면"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{not json");
        let backup = dir.path().join("profiles.json.bak");
        assert_eq!(std::fs::read_to_string(backup).unwrap(), "{not json");
    }

    #[test]
    fn profile_json_has_no_password_field() {
        let json = serde_json::to_string(&mysql("1", "a")).unwrap();
        assert!(!json.to_lowercase().contains("password"));
        assert!(json.contains("\"dbType\":\"mysql\""));
    }
}
