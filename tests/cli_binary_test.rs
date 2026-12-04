//! 실제 `td-export` 바이너리를 stdin 없이(GUI 사이드카와 같은 조건) 실행하는 통합 테스트.
//!
//! DB 없이도 돌도록 닫힌 포트(127.0.0.1:1)로 접속시켜, 입력 단계를 모두 통과해 연결 단계에서
//! 실패하는지만 본다.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// 입력 대기로 멈췄다고 판단하는 시간 — sqlx 풀이 연결 실패를 기본 30초 동안 재시도하므로 그보다 길게
const HANG_DEADLINE: Duration = Duration::from_secs(60);

/// CLI를 실행해 (종료 코드, stdout+stderr)를 돌려준다. 데드라인을 넘기면 멈춘 것으로 보고 실패시킨다.
fn run_cli(args: &[&str], envs: &[(&str, &str)]) -> (Option<i32>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_td-export"))
        .args(args)
        .env("NO_COLOR", "1")
        .env_remove("TD_EXPORT_PASSWORD")
        .envs(envs.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("td-export 실행 실패");

    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().expect("try_wait 실패") {
            break status;
        }
        if started.elapsed() > HANG_DEADLINE {
            let _ = child.kill();
            panic!("CLI가 입력 대기로 멈춤");
        }
        std::thread::sleep(Duration::from_millis(50));
    };

    let mut out = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    (status.code(), out)
}

const CLOSED_PORT_ARGS: [&str; 10] = [
    "--output",
    "markdown",
    "--db-type",
    "mysql",
    "--endpoint",
    "127.0.0.1",
    "--port",
    "1",
    "--user",
    "u",
];

#[test]
fn env_password_skips_prompt_and_empty_lists_default() {
    let (code, out) = run_cli(&CLOSED_PORT_ARGS, &[("TD_EXPORT_PASSWORD", "secret-xyz")]);
    assert_eq!(code, Some(1), "출력: {out}");
    assert!(out.contains("DB 연결 실패"), "출력: {out}");
    assert!(!out.contains("Password :"), "출력: {out}");
    assert!(!out.contains("secret-xyz"), "비밀번호 노출: {out}");
}

#[test]
fn missing_output_dir_fails_fast() {
    let tmp = tempfile::tempdir().unwrap();
    let missing = tmp.path().join("nope");
    let missing = missing.to_str().unwrap();
    let args: Vec<&str> = ["--output-dir", missing]
        .into_iter()
        .chain(CLOSED_PORT_ARGS)
        .collect();
    let (code, out) = run_cli(&args, &[("TD_EXPORT_PASSWORD", "x")]);
    assert_eq!(code, Some(1), "출력: {out}");
    assert!(out.contains("출력 디렉터리가 없거나"), "출력: {out}");
    assert!(!out.contains("DB 연결 실패"), "출력: {out}");
}

#[test]
fn check_connection_fails_fast_without_files() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().to_str().unwrap().to_string();
    let args: Vec<&str> = [
        "--check-connection",
        "--connect-timeout",
        "2",
        "--output-dir",
        &out,
    ]
    .into_iter()
    .chain(CLOSED_PORT_ARGS)
    .collect();
    let started = Instant::now();
    let (code, output) = run_cli(&args, &[("TD_EXPORT_PASSWORD", "x")]);
    assert_eq!(code, Some(1), "출력: {output}");
    assert!(
        started.elapsed() < Duration::from_secs(8),
        "시간 제한이 적용되지 않음: {output}"
    );
    assert_eq!(
        std::fs::read_dir(tmp.path()).unwrap().count(),
        0,
        "검사 모드가 파일을 만듦"
    );
}
