//! SSH 터널 실행 — 시스템 ssh 를 띄우고, 로컬 포트가 열릴 때까지 기다리고, 끝나면 종료한다.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, ChildStderr, Command};
use tokio::task::JoinHandle;

use crate::profile::SshTunnel;
use crate::runner::{BatchEvent, Stream, decode_line};
use crate::ssh::{
    AUTO_PORT_ATTEMPTS, READY_TIMEOUT, askpass_env, is_port_conflict, pick_free_port,
    port_available, ssh_args,
};

/// 준비 확인·stderr 대기 간격
const POLL: Duration = Duration::from_millis(200);
/// 준비된 뒤의 ssh stderr 는 마지막 몇 줄만 모아 두었다가 닫을 때 보여준다
const TAIL_LINES: usize = 20;
/// 닫을 때 남은 stderr 를 기다리는 시간
const CLOSE_DRAIN: Duration = Duration::from_secs(1);

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

type Emit<'a> = &'a (dyn Fn(BatchEvent) + Sync);

/// 열려 있는 터널. drop 되면 ssh 를 kill 한다 (kill_on_drop)
pub struct Tunnel {
    pub local_port: u16,
    child: Child,
    tail: Arc<Mutex<VecDeque<String>>>,
    drain: JoinHandle<()>,
}

impl Tunnel {
    /// ssh 를 종료하고, 준비된 뒤에 나온 ssh 메시지를 로그로 보낸다
    pub async fn close(mut self, profile_id: &str, emit: Emit<'_>) {
        let _ = self.child.start_kill();
        let _ = self.child.wait().await;
        let _ = tokio::time::timeout(CLOSE_DRAIN, &mut self.drain).await;
        let lines: Vec<String> = self
            .tail
            .lock()
            .map(|mut t| t.drain(..).collect())
            .unwrap_or_default();
        for line in lines {
            emit_ssh(emit, profile_id, line);
        }
    }
}

enum AttemptError {
    PortConflict(String),
    Failed(String),
}

fn emit_ssh(emit: Emit<'_>, profile_id: &str, line: String) {
    emit(BatchEvent::Line {
        profile_id: profile_id.into(),
        stream: Stream::Stderr,
        text: format!("[ssh] {line}"),
    });
}

/// 시스템 ssh (PATH 에서 찾는다)
pub fn ssh_binary() -> PathBuf {
    PathBuf::from(if cfg!(windows) { "ssh.exe" } else { "ssh" })
}

/// 터널을 연다. 비밀값이 있으면 앱 실행 파일(`exe`)을 askpass 로 쓴다
#[allow(clippy::too_many_arguments)]
pub async fn open_tunnel(
    ssh_bin: &Path,
    t: &SshTunnel,
    db_host: &str,
    db_port: u16,
    secret: Option<&str>,
    exe: &Path,
    profile_id: &str,
    emit: Emit<'_>,
    reserved: &[u16],
) -> Result<Tunnel, String> {
    open_tunnel_with(
        ssh_bin,
        t,
        db_host,
        db_port,
        secret,
        exe,
        profile_id,
        emit,
        READY_TIMEOUT,
        reserved,
        &[],
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn open_tunnel_with(
    ssh_bin: &Path,
    t: &SshTunnel,
    db_host: &str,
    db_port: u16,
    secret: Option<&str>,
    exe: &Path,
    profile_id: &str,
    emit: Emit<'_>,
    timeout: Duration,
    // 자동 포트에서 뺄 포트 (다른 프로필의 고정 로컬 포트)
    reserved: &[u16],
    // 테스트용 추가 ssh 옵션 (host 앞에 넣는다) — 예: 사용자 known_hosts 를 건드리지 않게
    extra: &[OsString],
) -> Result<Tunnel, String> {
    let secret = secret.filter(|s| !s.is_empty());
    let envs = secret.map(|s| askpass_env(s, exe)).unwrap_or_default();
    let attempts = if t.local_port.is_some() {
        1
    } else {
        AUTO_PORT_ATTEMPTS
    };
    let mut last_error = String::new();
    for _ in 0..attempts {
        let port = match t.local_port {
            Some(p) if !port_available(p) => return Err(format!("로컬 포트 {p} 이 사용 중입니다")),
            Some(p) => p,
            None => pick_free_port(reserved)
                .map_err(|e| format!("로컬 포트를 고르지 못했습니다: {e}"))?,
        };
        let mut args = ssh_args(t, db_host, db_port, port, secret.is_some());
        let host_at = args.len() - 1;
        args.splice(host_at..host_at, extra.iter().cloned());
        match attempt(ssh_bin, &args, &envs, port, profile_id, emit, timeout).await {
            Ok(tunnel) => return Ok(tunnel),
            // 고른 포트를 그 사이 다른 프로세스가 잡은 경우 — 자동 포트만 다시 시도
            Err(AttemptError::PortConflict(msg)) if t.local_port.is_none() => last_error = msg,
            Err(AttemptError::PortConflict(msg) | AttemptError::Failed(msg)) => return Err(msg),
        }
    }
    Err(last_error)
}

async fn attempt(
    bin: &Path,
    args: &[OsString],
    envs: &[(OsString, OsString)],
    port: u16,
    profile_id: &str,
    emit: Emit<'_>,
    timeout: Duration,
) -> Result<Tunnel, AttemptError> {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .envs(envs.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| AttemptError::Failed(format!("ssh 실행 실패 ({}): {e}", bin.display())))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| AttemptError::Failed("ssh stderr 파이프 없음".into()))?;
    let mut reader = BufReader::new(stderr);
    let mut buf = Vec::new();
    let mut last_line = String::new();
    let mut stderr_open = true;
    let deadline = Instant::now() + timeout;

    loop {
        if tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_ok()
        {
            return Ok(ready(child, reader, port));
        }
        if let Ok(Some(status)) = child.try_wait() {
            // 남은 stderr 를 마저 읽어 이유를 보여준다
            while stderr_open {
                buf.clear();
                match reader.read_until(b'\n', &mut buf).await {
                    Ok(0) | Err(_) => stderr_open = false,
                    Ok(_) => last_line = push_line(&buf, profile_id, emit),
                }
            }
            let msg = format!(
                "SSH 터널 실패 (exit {}): {last_line}",
                status.code().unwrap_or(-1)
            );
            return Err(if is_port_conflict(&last_line) {
                AttemptError::PortConflict(msg)
            } else {
                AttemptError::Failed(msg)
            });
        }
        if Instant::now() >= deadline {
            let _ = child.start_kill();
            let _ = child.wait().await;
            return Err(AttemptError::Failed(format!(
                "SSH 터널이 {}초 안에 준비되지 않았습니다",
                timeout.as_secs_f32()
            )));
        }
        if !stderr_open {
            tokio::time::sleep(POLL).await;
            continue;
        }
        // read_until 은 시간 초과로 끊겨도 읽은 바이트를 buf 에 남기므로 다음 회차에 이어 읽는다
        match tokio::time::timeout(POLL, reader.read_until(b'\n', &mut buf)).await {
            Ok(Ok(0)) | Ok(Err(_)) => stderr_open = false,
            Ok(Ok(_)) => {
                last_line = push_line(&buf, profile_id, emit);
                buf.clear();
            }
            Err(_) => {}
        }
    }
}

fn push_line(buf: &[u8], profile_id: &str, emit: Emit<'_>) -> String {
    let line = decode_line(buf);
    emit_ssh(emit, profile_id, line.clone());
    line
}

/// 준비된 뒤: stderr 는 배경에서 마지막 몇 줄만 모아 둔다 (파이프가 차서 ssh 가 멈추지 않게)
fn ready(child: Child, mut reader: BufReader<ChildStderr>, port: u16) -> Tunnel {
    let tail = Arc::new(Mutex::new(VecDeque::with_capacity(TAIL_LINES)));
    let sink = Arc::clone(&tail);
    let drain = tokio::spawn(async move {
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf).await {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    if let Ok(mut t) = sink.lock() {
                        if t.len() == TAIL_LINES {
                            t.pop_front();
                        }
                        t.push_back(decode_line(&buf));
                    }
                }
            }
        }
    });
    Tunnel {
        local_port: port,
        child,
        tail,
        drain,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::profile::{SshAuth, SshTunnel};
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Mutex;

    fn agent(local_port: Option<u16>) -> SshTunnel {
        SshTunnel {
            host: "bastion".into(),
            port: None,
            user: None,
            auth: SshAuth::Agent,
            key_file: None,
            local_port,
        }
    }

    /// 인자를 무시하는 가짜 ssh 스크립트
    fn fake_ssh(dir: &Path, body: &str) -> PathBuf {
        let path = dir.join("fake-ssh");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn lines(events: &Mutex<Vec<BatchEvent>>) -> Vec<String> {
        events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                BatchEvent::Line { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn tunnel_fails_fast_when_ssh_exits() {
        let dir = tempfile::tempdir().unwrap();
        let bin = fake_ssh(
            dir.path(),
            "echo 'Permission denied (publickey).' >&2; exit 255",
        );
        let events = Mutex::new(Vec::new());
        let emit = |e| events.lock().unwrap().push(e);
        let started = std::time::Instant::now();
        let err = open_tunnel_with(
            &bin,
            &agent(None),
            "db",
            3306,
            None,
            Path::new("/x"),
            "1",
            &emit,
            READY_TIMEOUT,
            &[],
            &[],
        )
        .await
        .err()
        .unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(3));
        assert!(err.contains("Permission denied"), "{err}");
        assert!(lines(&events).iter().any(|l| l.starts_with("[ssh] ")));
    }

    #[tokio::test]
    async fn fixed_port_in_use_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let bin = fake_ssh(dir.path(), "sleep 30");
        let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = held.local_addr().unwrap().port();
        let emit = |_| {};
        let err = open_tunnel_with(
            &bin,
            &agent(Some(port)),
            "db",
            3306,
            None,
            Path::new("/x"),
            "1",
            &emit,
            READY_TIMEOUT,
            &[],
            &[],
        )
        .await
        .err()
        .unwrap();
        assert!(
            err.contains(&format!("로컬 포트 {port}")) && err.contains("사용 중"),
            "{err}"
        );
    }

    #[tokio::test]
    async fn auto_port_conflict_retries_then_fails() {
        let dir = tempfile::tempdir().unwrap();
        let count = dir.path().join("count");
        let bin = fake_ssh(
            dir.path(),
            &format!(
                "echo x >> '{}'; echo 'bind [127.0.0.1]:1: Address already in use' >&2; exit 255",
                count.display()
            ),
        );
        let emit = |_| {};
        let err = open_tunnel_with(
            &bin,
            &agent(None),
            "db",
            3306,
            None,
            Path::new("/x"),
            "1",
            &emit,
            READY_TIMEOUT,
            &[],
            &[],
        )
        .await
        .err()
        .unwrap();
        assert!(err.contains("Address already in use"), "{err}");
        assert_eq!(
            std::fs::read_to_string(&count).unwrap().lines().count(),
            AUTO_PORT_ATTEMPTS
        );
    }

    #[tokio::test]
    async fn tunnel_times_out_and_kills_ssh() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let bin = fake_ssh(
            dir.path(),
            &format!("echo $$ > '{}'; exec sleep 30", pid_file.display()),
        );
        let emit = |_| {};
        let err = open_tunnel_with(
            &bin,
            &agent(None),
            "db",
            3306,
            None,
            Path::new("/x"),
            "1",
            &emit,
            Duration::from_millis(600),
            &[],
            &[],
        )
        .await
        .err()
        .unwrap();
        assert!(err.contains("준비되지 않았습니다"), "{err}");
        let pid = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .to_string();
        std::thread::sleep(Duration::from_millis(200));
        let alive = std::process::Command::new("kill")
            .args(["-0", &pid])
            .status()
            .unwrap()
            .success();
        assert!(!alive, "ssh 프로세스가 남아 있음");
    }

    /// 실제 sshd·MySQL 로 확인하는 종단 테스트 — `TD_E2E_*` 환경변수가 있을 때만 의미가 있다.
    /// 실행: README 의 Docker 절차 참고, `cargo test --lib -- --ignored tunnel_e2e`
    #[tokio::test]
    #[ignore]
    async fn tunnel_e2e_against_env() {
        use crate::args::{OutputFormat, Via, build_args};
        use crate::profile::{DbKind, Profile};
        use crate::runner::run_one;
        let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} 필요"));
        let ssh_port: u16 = var("TD_E2E_SSH_PORT").parse().unwrap();
        let exe = PathBuf::from(var("TD_E2E_ASKPASS_EXE"));
        let cli = PathBuf::from(var("TD_E2E_CLI"));
        let db_host = var("TD_E2E_DB_HOST");
        // 사용자 ~/.ssh/known_hosts 와 config 를 건드리지 않는다
        let extra: Vec<OsString> = ["-F", "none", "-o"]
            .iter()
            .map(OsString::from)
            .chain([format!("UserKnownHostsFile={}", var("TD_E2E_KNOWN_HOSTS")).into()])
            .collect();
        let tunnel = |auth, key: Option<String>| SshTunnel {
            host: "127.0.0.1".into(),
            port: Some(ssh_port),
            user: Some(var("TD_E2E_SSH_USER")),
            auth,
            key_file: key.map(PathBuf::from),
            local_port: None,
        };
        let events = Mutex::new(Vec::new());
        let emit = |e| events.lock().unwrap().push(e);
        let open = |t: SshTunnel, secret: Option<String>| {
            let (db_host, exe, extra, emit) = (db_host.clone(), exe.clone(), extra.clone(), &emit);
            async move {
                open_tunnel_with(
                    &super::ssh_binary(),
                    &t,
                    &db_host,
                    3306,
                    secret.as_deref(),
                    &exe,
                    "e2e",
                    emit,
                    READY_TIMEOUT,
                    &[],
                    &extra,
                )
                .await
            }
        };

        // ① 비밀번호(askpass) 로 터널 → CLI 실행 → 파일 이름이 라벨대로
        let pw = open(
            tunnel(SshAuth::Password, None),
            Some(var("TD_E2E_SSH_PASSWORD")),
        )
        .await
        .expect("비밀번호 터널");
        // ② 동시에 암호 없는 키(BatchMode) 터널 — 포트가 겹치지 않아야 한다
        let key = open(tunnel(SshAuth::KeyFile, Some(var("TD_E2E_SSH_KEY"))), None)
            .await
            .expect("키 터널");
        assert_ne!(pw.local_port, key.local_port);
        // ③ 암호 걸린 키(askpass 로 passphrase)
        let enc = open(
            tunnel(SshAuth::KeyFile, Some(var("TD_E2E_SSH_KEY_ENC"))),
            Some(var("TD_E2E_SSH_KEY_PASS")),
        )
        .await
        .expect("암호 키 터널");
        assert!(enc.local_port != pw.local_port && enc.local_port != key.local_port);

        let out = tempfile::tempdir().unwrap();
        let profile = Profile {
            id: "e2e".into(),
            name: "e2e".into(),
            db_type: DbKind::Mysql,
            endpoint: db_host.clone(),
            port: None,
            user: "root".into(),
            database: None,
            target_db: "shop".into(),
            except_tables: String::new(),
            ssl_mode: None,
            ssl_ca: None,
            skip_definer: false,
            environment: None,
            tags: Vec::new(),
            ssh: None,
        };
        let via = Via {
            local_port: pw.local_port,
            label: crate::ssh::source_label(&profile),
        };
        let args = build_args(&profile, OutputFormat::Excel, false, out.path(), Some(&via));
        let code = run_one(&cli, &args, &var("TD_E2E_DB_PASSWORD"), "e2e", &emit)
            .await
            .unwrap();
        assert_eq!(code, 0, "CLI 실패: {:?}", lines(&events));
        assert!(
            out.path().join(format!("{db_host}.xlsx")).exists(),
            "파일 이름이 라벨과 다름"
        );

        let ports = [pw.local_port, key.local_port, enc.local_port];
        pw.close("e2e", &emit).await;
        key.close("e2e", &emit).await;
        enc.close("e2e", &emit).await;
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            ports.iter().all(|p| crate::ssh::port_available(*p)),
            "닫은 터널 포트가 남아 있음"
        );

        // ④ 틀린 비밀번호는 빠르게 실패
        let started = std::time::Instant::now();
        let err = open(tunnel(SshAuth::Password, None), Some("wrong".into()))
            .await
            .err()
            .expect("틀린 비밀번호가 통과함");
        assert!(started.elapsed() < Duration::from_secs(15), "{err}");
        assert!(err.contains("SSH 터널 실패"), "{err}");
    }

    /// python3 가 있으면 -L 포트를 실제로 열어 주는 가짜 ssh 로 성공 경로와 close 를 확인
    #[tokio::test]
    async fn tunnel_ready_then_close_releases_port() {
        if std::process::Command::new("python3")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let py = dir.path().join("listen.py");
        std::fs::write(&py, "import socket,sys\na=sys.argv[sys.argv.index('-L')+1].split(':')\ns=socket.socket();s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)\ns.bind((a[0],int(a[1])));s.listen()\nwhile True: s.accept()[0].close()\n").unwrap();
        let bin = fake_ssh(
            dir.path(),
            &format!("exec python3 '{}' \"$@\"", py.display()),
        );
        let events = Mutex::new(Vec::new());
        let emit = |e| events.lock().unwrap().push(e);
        let tunnel = open_tunnel_with(
            &bin,
            &agent(None),
            "db",
            3306,
            None,
            Path::new("/x"),
            "1",
            &emit,
            READY_TIMEOUT,
            &[],
            &[],
        )
        .await
        .unwrap();
        let port = tunnel.local_port;
        assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_ok());
        tunnel.close("1", &emit).await;
        std::thread::sleep(Duration::from_millis(200));
        assert!(
            crate::ssh::port_available(port),
            "터널을 닫았는데 포트가 남아 있음"
        );
    }
}
