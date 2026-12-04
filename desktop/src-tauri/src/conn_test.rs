//! 접속 테스트 — 저장하지 않은 폼 값으로 CLI 를 `--check-connection` 모드로 한 번 실행한다.
//!
//! SSH 터널이 있으면 실제 실행과 같은 방식으로 열고, 끝나면 닫는다. 비밀번호는 환경변수로만 넘긴다.

use std::ffi::OsString;
use std::path::Path;
use std::sync::Mutex;

use serde::Serialize;
use tauri::AppHandle;

use crate::args::{OutputFormat, Via, build_args};
use crate::commands::{PasswordUpdate, store};
use crate::i18n::{tr, trf};
use crate::profile::{Profile, SshAuth};
use crate::runner::{BatchEvent, run_one, sidecar_path};
use crate::secrets;
use crate::ssh::source_label;
use crate::ssh_conn::{conn_store, reserved_ports, resolve_tunnel};
use crate::tunnel::{open_tunnel, ssh_binary};

/// 접속 테스트의 대기 시간 제한(초) — 닫힌 주소라도 이 안에 실패가 보이게
const TEST_CONNECT_TIMEOUT_SECS: &str = "10";
/// CLI 가 stdin EOF 로 넘기는 프롬프트 문구 (줄바꿈 없이 다음 줄 앞에 붙어 나온다)
const CLI_PROMPTS: [&str; 2] = [
    "DB(Seperator , or Space(All)) : ",
    "Exception Tables(Seperator , or Space(none) / Use wildcard) : ",
];
const TEST_ID: &str = "connection-test";

#[derive(Serialize, Debug, PartialEq)]
pub struct ConnTestResult {
    /// 조회한 스키마 수 (성공 줄을 못 읽으면 None)
    pub schemas: Option<usize>,
}

/// 테스트에 쓸 비밀번호 — 입력한 값 우선, 비어 있으면 저장된 프로필의 키체인 값, 새 프로필이면 빈 값
pub fn test_password_choice(
    update: &PasswordUpdate,
    saved_id: Option<&str>,
    get: impl Fn(&str) -> Result<Option<String>, String>,
    account: impl Fn(&str) -> String,
) -> Result<String, String> {
    match (update, saved_id) {
        (PasswordUpdate::Set(v), _) => Ok(v.clone()),
        (PasswordUpdate::Keep, Some(id)) => Ok(get(&account(id))?.unwrap_or_default()),
        (PasswordUpdate::Keep, None) => Ok(String::new()),
    }
}

/// CLI 의 성공 줄 `Connection OK: N schemas` 에서 N
pub fn parse_check_output(lines: &[String]) -> Option<usize> {
    lines.iter().rev().find_map(|l| {
        let rest = l.split("Connection OK: ").nth(1)?;
        rest.split_whitespace().next()?.parse().ok()
    })
}

/// 실패 이유 — 마지막 ERROR 줄, 없으면 마지막 줄 (CLI 프롬프트 문구는 떼어 낸다)
pub fn failure_message(lines: &[String]) -> String {
    let strip = |l: &str| {
        CLI_PROMPTS
            .iter()
            .fold(l.to_string(), |acc, p| acc.replace(p, ""))
    };
    lines
        .iter()
        .rev()
        .find(|l| l.contains("ERROR"))
        .or_else(|| lines.last())
        .map(|l| strip(l).trim().to_string())
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| {
            tr(
                "알 수 없는 이유로 접속하지 못했습니다",
                "Could not connect for an unknown reason",
            )
        })
}

/// 검사 모드 인자 — 기존 인자에 `--check-connection --connect-timeout 10` 을 `--output-dir` 앞에 넣는다
pub fn check_args(p: &Profile, out_dir: &Path, via: Option<&Via>) -> Vec<OsString> {
    let mut args = build_args(p, OutputFormat::Markdown, false, out_dir, via);
    let at = args.len() - 2; // 마지막 두 개는 --output-dir <dir>
    args.splice(
        at..at,
        [
            "--check-connection",
            "--connect-timeout",
            TEST_CONNECT_TIMEOUT_SECS,
        ]
        .map(OsString::from),
    );
    args
}

#[tauri::command]
pub async fn test_connection(
    app: AppHandle,
    profile: Profile,
    password: PasswordUpdate,
    ssh_password: PasswordUpdate,
) -> Result<ConnTestResult, String> {
    let profile = profile.tidy();
    profile.validate(&[])?;
    let saved = store(&app)?.load()?;
    let saved_id = saved
        .iter()
        .any(|p| p.id == profile.id)
        .then_some(profile.id.as_str());
    let db_password = test_password_choice(&password, saved_id, secrets::get_password, |id| {
        id.to_string()
    })?;
    let bin = sidecar_path()?;
    let out = std::env::temp_dir();

    let lines = Mutex::new(Vec::<String>::new());
    let emit = |e: BatchEvent| {
        if let (BatchEvent::Line { text, .. }, Ok(mut l)) = (e, lines.lock()) {
            l.push(text);
        }
    };

    let resolved = if profile.ssh_link.is_some() {
        resolve_tunnel(&profile, &conn_store(&app)?.load()?)?
    } else {
        resolve_tunnel(&profile, &[])?
    };
    let code = match resolved {
        None => {
            run_one(
                &bin,
                &check_args(&profile, &out, None),
                &db_password,
                TEST_ID,
                &emit,
            )
            .await?
        }
        Some((t, account)) => {
            // 직접 입력이면 지금 입력한 SSH 비밀값 우선, 저장된 접속이면 그 접속의 키체인 값
            let secret = match (t.auth, profile.ssh.is_some()) {
                (SshAuth::Agent, _) => None,
                (_, true) => Some(test_password_choice(
                    &ssh_password,
                    saved_id,
                    secrets::get_password,
                    secrets::ssh_account,
                )?),
                (_, false) => Some(secrets::get_password(&account)?.unwrap_or_default()),
            };
            if t.auth == SshAuth::Password && secret.as_deref().is_none_or(str::is_empty) {
                return Err(tr(
                    "SSH 비밀번호가 저장되어 있지 않습니다",
                    "No SSH password is stored",
                ));
            }
            let exe = std::env::current_exe().map_err(|e| {
                trf!(
                    "실행 파일 위치를 찾을 수 없습니다: {e}",
                    "Cannot locate the app executable: {e}"
                )
            })?;
            let db_port = profile
                .port
                .unwrap_or_else(|| profile.db_type.default_port());
            let reserved = reserved_ports(&saved);
            let tunnel = open_tunnel(
                &ssh_binary(),
                &t,
                &profile.endpoint,
                db_port,
                secret.as_deref(),
                &exe,
                TEST_ID,
                &emit,
                &reserved,
            )
            .await?;
            let via = Via {
                local_port: tunnel.local_port,
                label: source_label(&profile),
            };
            let result = run_one(
                &bin,
                &check_args(&profile, &out, Some(&via)),
                &db_password,
                TEST_ID,
                &emit,
            )
            .await;
            tunnel.close(TEST_ID, &emit).await;
            result?
        }
    };
    let lines = lines.into_inner().unwrap_or_default();
    if code == 0 {
        Ok(ConnTestResult {
            schemas: parse_check_output(&lines),
        })
    } else {
        Err(failure_message(&lines))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::DbKind;
    use std::path::Path;

    fn profile() -> Profile {
        Profile {
            id: "p1".into(),
            name: "a".into(),
            db_type: DbKind::Mysql,
            endpoint: "db".into(),
            port: None,
            user: "u".into(),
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

    fn get(account: &str) -> Result<Option<String>, String> {
        Ok((account == "p1").then(|| "saved".to_string()))
    }

    #[test]
    fn test_password_choice_prefers_typed_value() {
        let v = test_password_choice(
            &PasswordUpdate::Set("typed".into()),
            Some("p1"),
            get,
            |id| id.to_string(),
        );
        assert_eq!(v.unwrap(), "typed");
    }

    #[test]
    fn test_password_choice_uses_saved_when_blank() {
        assert_eq!(
            test_password_choice(&PasswordUpdate::Keep, Some("p1"), get, |id| id.to_string())
                .unwrap(),
            "saved"
        );
        assert_eq!(
            test_password_choice(&PasswordUpdate::Keep, None, get, |id| id.to_string()).unwrap(),
            ""
        );
        assert_eq!(
            test_password_choice(&PasswordUpdate::Keep, Some("other"), get, |id| id
                .to_string())
            .unwrap(),
            ""
        );
    }

    #[test]
    fn parse_check_output_reads_count() {
        let lines =
            ["2026-12-04T00:00:00Z  INFO td_export::run: Connection OK: 7 schemas".to_string()];
        assert_eq!(parse_check_output(&lines), Some(7));
    }

    #[test]
    fn parse_check_output_missing_line() {
        assert_eq!(
            parse_check_output(&["INFO DB Connect Success".to_string()]),
            None
        );
    }

    #[test]
    fn check_args_adds_flags_before_output_dir() {
        let args: Vec<String> = check_args(&profile(), Path::new("/tmp/x"), None)
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let i = args.iter().position(|a| a == "--check-connection").unwrap();
        assert_eq!(
            &args[i..i + 3],
            ["--check-connection", "--connect-timeout", "10"]
        );
        assert_eq!(&args[args.len() - 2..], ["--output-dir", "/tmp/x"]);
    }

    #[test]
    fn failure_message_prefers_last_error_line() {
        let lines = [
            "INFO td-export 0.1.52".to_string(),
            "2026 ERROR td_export: DB 연결 실패: Access denied".to_string(),
            "trailing".to_string(),
        ];
        assert_eq!(
            failure_message(&lines),
            "2026 ERROR td_export: DB 연결 실패: Access denied"
        );
        assert_eq!(failure_message(&["only".to_string()]), "only");
        // CLI 프롬프트 문구가 앞에 붙은 줄은 떼어 낸다
        let glued = ["DB(Seperator , or Space(All)) : Exception Tables(Seperator , or Space(none) / Use wildcard) : X ERROR boom".to_string()];
        assert_eq!(failure_message(&glued), "X ERROR boom");
    }
}
