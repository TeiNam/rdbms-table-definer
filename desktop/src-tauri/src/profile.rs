//! 접속 프로필 — 타입, 검증, 결과 폴더 이름, `profiles.json` 저장소.
//!
//! 비밀번호는 이 타입에 두지 않는다 (키체인 전용, `secrets` 모듈). 그래서 JSON 에는 절대 남지 않는다.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::i18n::{tr, trf};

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

/// SSH 인증 방식
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SshAuth {
    /// ssh-agent·~/.ssh/config 를 그대로 따른다
    Agent,
    KeyFile,
    Password,
}

/// SSH 터널(bastion) 설정 — 켜면 Endpoint·Port 는 bastion 에서 보이는 DB 주소다
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SshTunnel {
    /// bastion 호스트 또는 ~/.ssh/config 별칭
    pub host: String,
    pub port: Option<u16>,
    pub user: Option<String>,
    pub auth: SshAuth,
    pub key_file: Option<PathBuf>,
    /// None 이면 실행할 때마다 빈 포트를 자동 할당
    pub local_port: Option<u16>,
}

/// 저장된 SSH 접속(ssh_connections.json)을 가리키는 연결 — 로컬 포트는 프로필마다 따로
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SshLink {
    pub connection_id: String,
    pub local_port: Option<u16>,
}

/// 터널에서 verify-full 을 막는 이유 — CLI 가 127.0.0.1 로 접속해 인증서 호스트 이름이 맞지 않는다
pub fn ssh_verify_full_msg() -> String {
    tr(
        "SSH 터널에서는 호스트 이름 검증(verify-full)을 쓸 수 없습니다. verify-ca를 쓰세요.",
        "Host name verification (verify-full) cannot be used through an SSH tunnel. Use verify-ca.",
    )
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
    /// SSH 터널 (1·2차 버전 파일에는 없음)
    #[serde(default)]
    pub ssh: Option<SshTunnel>,
    /// 저장된 SSH 접속 연결 (4차 이전 파일에는 없음). `ssh` 와 함께 쓸 수 없다
    #[serde(default)]
    pub ssh_link: Option<SshLink>,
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
        let ssh = self.ssh.clone().map(|t| SshTunnel {
            host: t.host.trim().to_string(),
            user: t
                .user
                .map(|u| u.trim().to_string())
                .filter(|u| !u.is_empty()),
            ..t
        });
        Profile { tags, ssh, ..self }
    }

    /// 저장 전 검증. `others` 는 저장소의 전체 목록 (자기 자신 포함 가능).
    pub fn validate(&self, others: &[Profile]) -> Result<(), String> {
        if is_blank(&self.name) {
            return Err(tr("이름(Name)을 입력하세요", "Enter a name"));
        }
        if is_blank(&self.endpoint) {
            return Err(tr("Endpoint 를 입력하세요", "Enter an Endpoint"));
        }
        if is_blank(&self.user) {
            return Err(tr("User 를 입력하세요", "Enter a User"));
        }
        if self.port == Some(0) {
            return Err(tr(
                "Port 는 1~65535 사이여야 합니다",
                "Port must be between 1 and 65535",
            ));
        }
        if self.db_type == DbKind::Postgres && self.database.as_deref().is_none_or(is_blank) {
            return Err(tr(
                "PostgreSQL 은 Database 를 입력해야 합니다",
                "PostgreSQL needs a Database",
            ));
        }
        if self.ssh.is_some() && self.ssh_link.is_some() {
            return Err(tr(
                "직접 입력한 SSH 와 저장된 SSH 접속을 함께 쓸 수 없습니다",
                "Use either a manual SSH tunnel or a saved SSH connection, not both",
            ));
        }
        if let Some(link) = &self.ssh_link {
            if link.local_port == Some(0) {
                return Err(tr(
                    "로컬 포트는 1~65535 사이여야 합니다",
                    "The local port must be between 1 and 65535",
                ));
            }
            if self.ssl_mode == Some(SslMode::VerifyFull) {
                return Err(ssh_verify_full_msg());
            }
        }
        if let Some(t) = &self.ssh {
            validate_ssh(t, self.ssl_mode)?;
        }
        if self.tags.iter().any(|t| t.chars().count() > MAX_TAG_LEN) {
            return Err(trf!(
                "태그는 {MAX_TAG_LEN}자 이하여야 합니다",
                "Tags must be {MAX_TAG_LEN} characters or fewer"
            ));
        }
        if self.ssl_ca.is_some()
            && !matches!(self.ssl_mode, Some(SslMode::VerifyCa | SslMode::VerifyFull))
        {
            return Err(tr(
                "CA 파일은 SSL 모드 verify-ca 또는 verify-full 과 함께 쓰세요",
                "A CA file needs SSL mode verify-ca or verify-full",
            ));
        }
        // 실제 결과 폴더 이름으로, 대소문자 무시(macOS·Windows 파일 시스템)로 비교 — 겹치면 결과를 덮어쓴다
        let folder = folder_name(&self.name).to_lowercase();
        if others
            .iter()
            .any(|o| o.id != self.id && folder_name(&o.name).to_lowercase() == folder)
        {
            let folder = folder_name(&self.name);
            return Err(trf!(
                "결과 폴더 이름(\"{folder}\")이 겹치는 프로필이 있습니다 — 이름을 바꾸세요",
                "Another profile uses the same result folder (\"{folder}\") — choose a different name"
            ));
        }
        Ok(())
    }
}

/// SSH 설정 검증 — host·user 가 `-` 로 시작하면 ssh 옵션으로 해석되므로 거절한다
pub(crate) fn validate_ssh(t: &SshTunnel, ssl_mode: Option<SslMode>) -> Result<(), String> {
    let host = t.host.trim();
    if host.is_empty() {
        return Err(tr("SSH 호스트를 입력하세요", "Enter an SSH host"));
    }
    if host.starts_with('-') {
        return Err(tr(
            "SSH 호스트는 '-' 로 시작할 수 없습니다",
            "The SSH host cannot start with '-'",
        ));
    }
    if t.user.as_deref().is_some_and(|u| u.trim().starts_with('-')) {
        return Err(tr(
            "SSH 사용자는 '-' 로 시작할 수 없습니다",
            "The SSH user cannot start with '-'",
        ));
    }
    if t.port == Some(0) || t.local_port == Some(0) {
        return Err(tr(
            "SSH 포트와 로컬 포트는 1~65535 사이여야 합니다",
            "SSH and local ports must be between 1 and 65535",
        ));
    }
    if t.auth == SshAuth::KeyFile && t.key_file.is_none() {
        return Err(tr("SSH 키 파일을 선택하세요", "Choose an SSH key file"));
    }
    if ssl_mode == Some(SslMode::VerifyFull) {
        return Err(ssh_verify_full_msg());
    }
    Ok(())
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
pub type ProfileStore = crate::json_store::JsonStore<Vec<Profile>>;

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
            ssh: None,
            ssh_link: None,
        }
    }

    fn tunnel() -> SshTunnel {
        SshTunnel {
            host: "bastion".into(),
            port: None,
            user: Some("ec2-user".into()),
            auth: SshAuth::Agent,
            key_file: None,
            local_port: None,
        }
    }

    #[test]
    fn loads_profile_without_ssh() {
        let json = r#"{"id":"1","name":"a","dbType":"mysql","endpoint":"h","port":null,
            "user":"u","database":null,"targetDb":"","exceptTables":"","sslMode":null,
            "sslCa":null,"skipDefiner":false,"environment":"prd","tags":[]}"#;
        let p: Profile = serde_json::from_str(json).unwrap();
        assert_eq!(p.ssh, None);
    }

    #[test]
    fn ssh_serializes_camel_case() {
        let t = SshTunnel {
            auth: SshAuth::KeyFile,
            key_file: Some("/k".into()),
            ..tunnel()
        };
        let json = serde_json::to_string(&Profile {
            ssh: Some(t),
            ..mysql("1", "a")
        })
        .unwrap();
        assert!(json.contains(r#""auth":"keyFile""#));
        assert!(json.contains(r#""localPort":null"#));
        assert!(json.contains(r#""keyFile":"/k""#));
    }

    #[test]
    fn validate_ssh_rejects_dash_host_and_user() {
        let p = Profile {
            ssh: Some(SshTunnel {
                host: "-oProxyCommand=x".into(),
                ..tunnel()
            }),
            ..mysql("1", "a")
        };
        assert!(p.validate(&[]).unwrap_err().contains("SSH 호스트"));
        let p = Profile {
            ssh: Some(SshTunnel {
                user: Some("-x".into()),
                ..tunnel()
            }),
            ..mysql("1", "a")
        };
        assert!(p.validate(&[]).unwrap_err().contains("SSH 사용자"));
        let p = Profile {
            ssh: Some(SshTunnel {
                host: " ".into(),
                ..tunnel()
            }),
            ..mysql("1", "a")
        };
        assert!(p.validate(&[]).is_err());
        let p = Profile {
            ssh: Some(SshTunnel {
                local_port: Some(0),
                ..tunnel()
            }),
            ..mysql("1", "a")
        };
        assert!(p.validate(&[]).is_err());
        assert!(
            Profile {
                ssh: Some(tunnel()),
                ..mysql("1", "a")
            }
            .validate(&[])
            .is_ok()
        );
    }

    #[test]
    fn validate_ssh_keyfile_requires_path() {
        let p = Profile {
            ssh: Some(SshTunnel {
                auth: SshAuth::KeyFile,
                ..tunnel()
            }),
            ..mysql("1", "a")
        };
        assert!(p.validate(&[]).unwrap_err().contains("키 파일"));
    }

    #[test]
    fn validate_ssh_rejects_verify_full() {
        let p = Profile {
            ssh: Some(tunnel()),
            ssl_mode: Some(SslMode::VerifyFull),
            ..mysql("1", "a")
        };
        assert!(p.validate(&[]).unwrap_err().contains("verify-full"));
        let p = Profile {
            ssl_mode: Some(SslMode::VerifyCa),
            ..p
        };
        assert!(p.validate(&[]).is_ok());
    }

    #[test]
    fn tidy_ssh_blank_user_becomes_none() {
        let t = SshTunnel {
            host: " bastion ".into(),
            user: Some("  ".into()),
            ..tunnel()
        };
        let p = Profile {
            ssh: Some(t),
            ..mysql("1", "a")
        }
        .tidy();
        let t = p.ssh.unwrap();
        assert_eq!(t.host, "bastion");
        assert_eq!(t.user, None);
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
    fn profile_validate_message_in_english() {
        crate::i18n::set_lang(crate::i18n::Lang::En);
        let p = Profile {
            endpoint: " ".into(),
            ..mysql("1", "a")
        };
        let err = p.validate(&[]).unwrap_err();
        crate::i18n::set_lang(crate::i18n::Lang::Ko);
        assert!(err.contains("Endpoint") && err.is_ascii(), "{err}");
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
