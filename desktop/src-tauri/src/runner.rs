//! 사이드카(td-export CLI) 실행과 일괄 실행 커맨드.
//!
//! shell 플러그인 대신 tokio::process 를 쓴다 — stdin 을 확실히 닫아(`Stdio::null`) CLI 가
//! 대화형 프롬프트에서 멈추지 않게 하기 위해서다.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;

use crate::args::{OutputFormat, Via, build_args};
use crate::commands::store;
use crate::i18n::{tr, trf};
use crate::profile::{SshAuth, folder_name};
use crate::secrets;
use crate::ssh::source_label as ssh_source_label;
use crate::ssh_conn::{SshConnection, conn_store, reserved_ports, resolve_tunnel};
use crate::tunnel::{open_tunnel, ssh_binary};

/// Windows 에서 CLI 실행 시 콘솔 창이 뜨지 않게 하는 플래그
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Stream {
    Stdout,
    Stderr,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(
    tag = "event",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BatchEvent {
    Started {
        profile_id: String,
        name: String,
    },
    Line {
        profile_id: String,
        stream: Stream,
        text: String,
    },
    Finished {
        profile_id: String,
        exit_code: Option<i32>,
        error: Option<String>,
    },
    BatchDone {
        ok: usize,
        failed: usize,
    },
}

/// 일괄 실행은 한 번에 하나만
#[derive(Default)]
pub struct BatchLock(AtomicBool);

/// drop 되면 잠금을 푼다
pub struct BatchGuard<'a>(&'a AtomicBool);

impl Drop for BatchGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl BatchLock {
    pub fn try_acquire(&self) -> Result<BatchGuard<'_>, String> {
        self.0
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map(|_| BatchGuard(&self.0))
            .map_err(|_| tr("이미 실행 중입니다", "A run is already in progress"))
    }
}

/// 자식 출력 한 줄 — UTF-8 이 아닌 바이트가 있어도 스트림을 끊지 않는다
pub fn decode_line(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw)
        .trim_end_matches(['\n', '\r'])
        .to_string()
}

/// Tauri 가 externalBin 을 실행 파일과 같은 디렉터리에 triple 없이 복사해 둔다
pub fn sidecar_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| {
        trf!(
            "실행 파일 위치를 찾을 수 없습니다: {e}",
            "Cannot locate the app executable: {e}"
        )
    })?;
    let dir = exe.parent().ok_or_else(|| {
        tr(
            "실행 파일 디렉터리를 찾을 수 없습니다",
            "Cannot locate the app directory",
        )
    })?;
    let name = if cfg!(windows) {
        "td-export.exe"
    } else {
        "td-export"
    };
    Ok(dir.join(name))
}

async fn pump<R: AsyncRead + Unpin>(
    reader: R,
    stream: Stream,
    profile_id: &str,
    emit: &(dyn Fn(BatchEvent) + Sync),
) {
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        // 번역된 문구로 실패를 판별하지 않도록 상태를 따로 둔다
        let (text, failed) = match reader.read_until(b'\n', &mut buf).await {
            Ok(0) => return,
            Ok(_) => (decode_line(&buf), false),
            Err(e) => (
                trf!("출력 읽기 실패: {e}", "Reading output failed: {e}"),
                true,
            ),
        };
        emit(BatchEvent::Line {
            profile_id: profile_id.into(),
            stream,
            text,
        });
        if failed {
            return;
        }
    }
}

/// CLI 한 번 실행. 출력 줄을 `emit` 으로 흘리고 종료 코드를 돌려준다 (신호 종료는 -1).
pub async fn run_one(
    bin: &Path,
    args: &[OsString],
    password: &str,
    profile_id: &str,
    emit: &(dyn Fn(BatchEvent) + Sync),
) -> Result<i32, String> {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .env("TD_EXPORT_PASSWORD", password)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd.spawn().map_err(|e| {
        trf!(
            "CLI 실행 실패 ({}): {e}",
            "Cannot start the CLI ({}): {e}",
            bin.display()
        )
    })?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| tr("stdout 파이프 없음", "No stdout pipe"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| tr("stderr 파이프 없음", "No stderr pipe"))?;
    let (_, _, status) = tokio::join!(
        pump(stdout, Stream::Stdout, profile_id, emit),
        pump(stderr, Stream::Stderr, profile_id, emit),
        child.wait(),
    );
    let status =
        status.map_err(|e| trf!("CLI 종료 대기 실패: {e}", "Waiting for the CLI failed: {e}"))?;
    Ok(status.code().unwrap_or(-1))
}

#[tauri::command]
pub async fn run_batch(
    app: AppHandle,
    lock: State<'_, BatchLock>,
    profile_ids: Vec<String>,
    output_format: OutputFormat,
    output_dir: PathBuf,
    strict: bool,
    on_event: Channel<BatchEvent>,
) -> Result<(), String> {
    let _guard = lock.try_acquire()?;
    if !output_dir.is_dir() {
        return Err(trf!(
            "저장 폴더가 없습니다: {}",
            "The output folder does not exist: {}",
            output_dir.display()
        ));
    }
    let profiles = store(&app)?.load()?;
    let bin = sidecar_path()?;
    // 다른 프로필이 고정해 둔 로컬 포트는 자동 할당에서 뺀다
    let reserved = reserved_ports(&profiles);
    // 연결된 SSH 접속 목록 — 읽기 실패는 연결을 쓰는 프로필에서만 실패로 드러난다
    let conns = conn_store(&app).and_then(|s| s.load());
    // 화면이 닫혀 전송이 실패해도 실행은 계속한다
    let emit = |e: BatchEvent| {
        let _ = on_event.send(e);
    };

    let mut ok = 0;
    let mut failed = 0;
    for id in &profile_ids {
        let profile = profiles.iter().find(|p| &p.id == id);
        emit(BatchEvent::Started {
            profile_id: id.clone(),
            name: profile.map_or_else(|| id.clone(), |p| p.name.clone()),
        });
        let result = match profile {
            None => Err(tr("프로필을 찾을 수 없습니다", "Profile not found")),
            Some(p) => {
                let ctx = BatchCtx {
                    bin: &bin,
                    format: output_format,
                    strict,
                    output_dir: &output_dir,
                    emit: &emit,
                    reserved: &reserved,
                    conns: &conns,
                };
                run_profile(&ctx, p).await
            }
        };
        let (exit_code, error) = match result {
            Ok(code) => (Some(code), None),
            Err(e) => (None, Some(e)),
        };
        if exit_code == Some(0) {
            ok += 1;
        } else {
            failed += 1;
        }
        emit(BatchEvent::Finished {
            profile_id: id.clone(),
            exit_code,
            error,
        });
    }
    emit(BatchEvent::BatchDone { ok, failed });
    Ok(())
}

/// 한 번의 일괄 실행 동안 모든 프로필이 같이 쓰는 값
struct BatchCtx<'a> {
    bin: &'a Path,
    format: OutputFormat,
    strict: bool,
    output_dir: &'a Path,
    emit: &'a (dyn Fn(BatchEvent) + Sync),
    /// 자동 포트에서 뺄 고정 로컬 포트
    reserved: &'a [u16],
    /// 저장된 SSH 접속 — 읽기 실패는 연결을 쓰는 프로필에서만 드러난다
    conns: &'a Result<Vec<SshConnection>, String>,
}

async fn run_profile(ctx: &BatchCtx<'_>, p: &crate::profile::Profile) -> Result<i32, String> {
    let BatchCtx {
        bin,
        format,
        strict,
        output_dir,
        emit,
        reserved,
        conns,
    } = *ctx;
    let password = secrets::get_password(&p.id)?
        .ok_or_else(|| tr("비밀번호가 저장되어 있지 않습니다", "No password is stored"))?;
    let dir = output_dir.join(folder_name(&p.name));
    std::fs::create_dir_all(&dir).map_err(|e| {
        trf!(
            "결과 폴더 생성 실패: {e}",
            "Cannot create the result folder: {e}"
        )
    })?;
    // 직접 입력이면 그대로, 연결이면 저장된 SSH 접속에서 터널 설정과 비밀값 계정을 찾는다
    let resolved = match (&p.ssh_link, conns) {
        (Some(_), Err(e)) => return Err(e.clone()),
        (Some(_), Ok(list)) => resolve_tunnel(p, list)?,
        (None, _) => resolve_tunnel(p, &[])?,
    };
    let Some((tunnel_cfg, secret_account)) = resolved else {
        return run_one(
            bin,
            &build_args(p, format, strict, &dir, None),
            &password,
            &p.id,
            emit,
        )
        .await;
    };

    // SSH 터널: 열고 → CLI 를 127.0.0.1:로컬포트로 → 성공·실패와 관계없이 닫는다
    let t = &tunnel_cfg;
    let secret = match t.auth {
        SshAuth::Agent => None,
        SshAuth::KeyFile => secrets::get_password(&secret_account)?,
        SshAuth::Password => Some(secrets::get_password(&secret_account)?.ok_or_else(|| {
            tr(
                "SSH 비밀번호가 저장되어 있지 않습니다",
                "No SSH password is stored",
            )
        })?),
    };
    let exe = std::env::current_exe().map_err(|e| {
        trf!(
            "실행 파일 위치를 찾을 수 없습니다: {e}",
            "Cannot locate the app executable: {e}"
        )
    })?;
    let db_port = p.port.unwrap_or_else(|| p.db_type.default_port());
    let tunnel = open_tunnel(
        &ssh_binary(),
        t,
        &p.endpoint,
        db_port,
        secret.as_deref(),
        &exe,
        &p.id,
        emit,
        reserved,
    )
    .await?;
    let via = Via {
        local_port: tunnel.local_port,
        label: ssh_source_label(p),
    };
    let result = run_one(
        bin,
        &build_args(p, format, strict, &dir, Some(&via)),
        &password,
        &p.id,
        emit,
    )
    .await;
    tunnel.close(&p.id, emit).await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn decode_line_strips_crlf() {
        assert_eq!(decode_line(b"abc\r\n"), "abc");
        assert_eq!(decode_line(b"abc"), "abc");
    }

    #[test]
    fn decode_line_lossy_non_utf8() {
        assert_eq!(decode_line(b"a\xffb\n"), "a\u{FFFD}b");
    }

    #[test]
    fn batch_event_serializes_camel_case() {
        let ev = BatchEvent::Finished {
            profile_id: "1".into(),
            exit_code: Some(0),
            error: None,
        };
        let json = serde_json::to_string(&ev).unwrap();
        assert_eq!(
            json,
            r#"{"event":"finished","profileId":"1","exitCode":0,"error":null}"#
        );
    }

    #[test]
    fn batch_lock_rejects_second_holder() {
        let lock = BatchLock::default();
        let guard = lock.try_acquire().unwrap();
        assert!(lock.try_acquire().is_err());
        drop(guard);
        assert!(lock.try_acquire().is_ok());
    }

    #[tokio::test]
    async fn run_one_missing_binary_reports_error() {
        let events = Mutex::new(Vec::new());
        let emit = |e| events.lock().unwrap().push(e);
        let err = run_one(Path::new("/nonexistent/td-export"), &[], "pw", "1", &emit)
            .await
            .unwrap_err();
        assert!(err.contains("CLI 실행 실패"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn run_one_streams_both_and_returns_code() {
        let events = Mutex::new(Vec::new());
        let emit = |e| events.lock().unwrap().push(e);
        let script = "echo out; echo err >&2; printf %s \"$TD_EXPORT_PASSWORD\" | wc -c; exit 3";
        let args = ["-c".into(), script.into()];
        let code = run_one(Path::new("/bin/sh"), &args, "pw", "1", &emit)
            .await
            .unwrap();
        assert_eq!(code, 3);
        let lines: Vec<(Stream, String)> = events
            .into_inner()
            .unwrap()
            .into_iter()
            .filter_map(|e| match e {
                BatchEvent::Line { stream, text, .. } => Some((stream, text.trim().to_string())),
                _ => None,
            })
            .collect();
        assert!(lines.contains(&(Stream::Stdout, "out".into())));
        assert!(lines.contains(&(Stream::Stderr, "err".into())));
        assert!(
            lines.contains(&(Stream::Stdout, "2".into())),
            "비밀번호가 env 로 전달돼야 함"
        );
        assert!(lines.iter().all(|(_, t)| t != "pw"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn run_one_stdin_is_closed() {
        let events = Mutex::new(Vec::new());
        let emit = |e| events.lock().unwrap().push(e);
        let args = ["-c".into(), "read x; echo done".into()];
        let run = run_one(Path::new("/bin/sh"), &args, "", "1", &emit);
        let code = tokio::time::timeout(std::time::Duration::from_secs(5), run)
            .await
            .expect("stdin 이 열려 있어 멈춤")
            .unwrap();
        assert_eq!(code, 0);
        let has_done = events
            .into_inner()
            .unwrap()
            .iter()
            .any(|e| matches!(e, BatchEvent::Line { text, .. } if text == "done"));
        assert!(has_done);
    }
}
