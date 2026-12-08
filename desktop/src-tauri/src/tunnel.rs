//! SSH 터널 실행 — 시스템 ssh 를 띄우고, ssh 가 포워딩을 열었다고 알릴 때까지 기다리고, 끝나면 종료한다.

use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, ChildStderr, Command};
use tokio::task::JoinHandle;

use crate::i18n::{tr, trf};
use crate::profile::SshTunnel;
use crate::runner::{BatchEvent, Stream, decode_line};
use crate::ssh::{
    AUTO_PORT_ATTEMPTS, READY_TIMEOUT, askpass_env, is_debug_line, is_forward_ready,
    is_port_conflict, pick_free_port, port_available, ssh_args,
};

/// stderr·종료 확인 간격
const POLL: Duration = Duration::from_millis(200);
/// 준비된 뒤의 ssh stderr 는 마지막 몇 줄만 모아 두었다가 닫을 때 보여준다
const TAIL_LINES: usize = 20;
/// ssh 가 끝난 뒤(또는 닫을 때) 남은 stderr 를 기다리는 시간 — 자식이 파이프를 쥐고 있어도 멈추지 않게
const CLOSE_DRAIN: Duration = Duration::from_secs(1);

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

type Emit<'a> = &'a (dyn Fn(BatchEvent) + Sync);
type SharedChild = Arc<tokio::sync::Mutex<Child>>;

/// 열려 있는 터널의 ssh — 앱이 종료될 때(`kill_all_tunnels`) 한꺼번에 끝낸다.
/// Tauri 는 종료할 때 async 작업을 drop 하지 않으므로 kill_on_drop 만으로는 ssh 가 남는다.
static LIVE_TUNNELS: LazyLock<Mutex<HashMap<u64, SharedChild>>> = LazyLock::new(Default::default);
static NEXT_TUNNEL_KEY: AtomicU64 = AtomicU64::new(1);

/// 앱 종료 시 호출 — 열려 있는 모든 터널의 ssh 를 끝낸다 (동기, 이벤트 루프 스레드에서 호출)
pub fn kill_all_tunnels() {
    let children: Vec<SharedChild> = LIVE_TUNNELS
        .lock()
        .map(|mut live| live.drain().map(|(_, c)| c).collect())
        .unwrap_or_default();
    for child in children {
        // close() 가 잡고 있으면 그쪽에서 이미 끝내는 중이다
        if let Ok(mut c) = child.try_lock() {
            let _ = c.start_kill();
        }
    }
}

/// 열려 있는 터널. drop 되거나 close 하면 ssh 를 끝낸다
pub struct Tunnel {
    pub local_port: u16,
    key: u64,
    child: SharedChild,
    tail: Arc<Mutex<VecDeque<String>>>,
    drain: JoinHandle<()>,
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        // 목록에서 빼면 마지막 참조가 사라져 kill_on_drop 이 동작한다
        if let Ok(mut live) = LIVE_TUNNELS.lock() {
            live.remove(&self.key);
        }
    }
}

impl Tunnel {
    /// ssh 를 종료하고, 준비된 뒤에 나온 ssh 메시지를 로그로 보낸다
    pub async fn close(mut self, profile_id: &str, emit: Emit<'_>) {
        if let Ok(mut live) = LIVE_TUNNELS.lock() {
            live.remove(&self.key);
        }
        {
            let mut child = self.child.lock().await;
            let _ = child.start_kill();
            let _ = child.wait().await;
        }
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

/// 터널을 연다. 비밀값이 있으면 앱 실행 파일(`exe`)을 askpass 로 쓴다.
/// `reserved` 는 자동 포트에서 뺄 포트(다른 프로필의 고정 로컬 포트)
#[allow(clippy::too_many_arguments)] // 한 번의 실행에 필요한 값들 — 묶을 공통 단위가 아직 없다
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

#[allow(clippy::too_many_arguments)] // open_tunnel + 테스트용 timeout·추가 옵션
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
            Some(p) if !port_available(p) => {
                return Err(trf!(
                    "로컬 포트 {p} 이 사용 중입니다",
                    "Local port {p} is already in use"
                ));
            }
            Some(p) => p,
            None => pick_free_port(reserved).map_err(|e| {
                trf!(
                    "로컬 포트를 고르지 못했습니다: {e}",
                    "Cannot choose a local port: {e}"
                )
            })?,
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

/// stderr 한 줄 처리 — debug 줄은 숨기고, 나머지는 로그로 보내며 마지막 줄을 기억한다
struct StderrState<'a> {
    profile_id: &'a str,
    emit: Emit<'a>,
    port: u16,
    last_line: String,
    ready: bool,
}

impl StderrState<'_> {
    fn push(&mut self, raw: &[u8]) {
        let line = decode_line(raw);
        if is_forward_ready(&line, self.port) {
            self.ready = true;
        }
        if !is_debug_line(&line) && !line.is_empty() {
            emit_ssh(self.emit, self.profile_id, line.clone());
            self.last_line = line;
        }
    }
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

    let mut child = cmd.spawn().map_err(|e| {
        AttemptError::Failed(trf!(
            "ssh 실행 실패 ({}): {e}",
            "Cannot start ssh ({}): {e}",
            bin.display()
        ))
    })?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| AttemptError::Failed(tr("ssh stderr 파이프 없음", "No ssh stderr pipe")))?;
    let mut reader = BufReader::new(stderr);
    let mut buf = Vec::new();
    let mut state = StderrState {
        profile_id,
        emit,
        port,
        last_line: String::new(),
        ready: false,
    };
    let deadline = Instant::now() + timeout;

    loop {
        // 준비 판정은 ssh 자신의 "Local forwarding listening on 127.0.0.1 port N" 줄로만 한다 —
        // 포트에 접속되는지로 판정하면 그 사이 다른 프로그램이 잡은 포트를 터널로 착각할 수 있다
        if state.ready {
            return match child.try_wait() {
                Ok(None) => Ok(ready(child, reader, port)),
                _ => Err(AttemptError::Failed(trf!(
                    "SSH 터널 실패: ssh 가 바로 끝났습니다 — {}",
                    "SSH tunnel failed: ssh exited right away — {}",
                    state.last_line
                ))),
            };
        }
        if let Ok(Some(status)) = child.try_wait() {
            // 남은 stderr 를 마저 읽되, 자식이 파이프를 쥐고 있어도 오래 기다리지 않는다
            let _ = tokio::time::timeout(CLOSE_DRAIN, async {
                loop {
                    match reader.read_until(b'\n', &mut buf).await {
                        Ok(0) | Err(_) => {
                            if !buf.is_empty() {
                                state.push(&buf);
                                buf.clear();
                            }
                            return;
                        }
                        Ok(_) => {
                            state.push(&buf);
                            buf.clear();
                        }
                    }
                }
            })
            .await;
            let code = status.code().unwrap_or(-1);
            if code == 0 {
                return Err(AttemptError::Failed(trf!(
                    "SSH 터널이 준비되기 전에 ssh 가 끝났습니다 (exit 0) — ~/.ssh/config 의 ForkAfterAuthentication·ControlMaster 설정을 확인하세요 {}",
                    "ssh exited before the tunnel was ready (exit 0) — check ForkAfterAuthentication/ControlMaster in ~/.ssh/config {}",
                    state.last_line
                )));
            }
            let msg = trf!(
                "SSH 터널 실패 (exit {code}): {}",
                "SSH tunnel failed (exit {code}): {}",
                state.last_line
            );
            return Err(if is_port_conflict(&state.last_line) {
                AttemptError::PortConflict(msg)
            } else {
                AttemptError::Failed(msg)
            });
        }
        if Instant::now() >= deadline {
            let _ = child.start_kill();
            let _ = child.wait().await;
            return Err(AttemptError::Failed(trf!(
                "SSH 터널이 {}초 안에 준비되지 않았습니다 {}",
                "The SSH tunnel was not ready within {} s {}",
                timeout.as_secs_f32(),
                state.last_line
            )));
        }
        // read_until 은 시간 초과로 끊겨도 읽은 바이트를 buf 에 남기므로 다음 회차에 이어 읽는다
        match tokio::time::timeout(POLL, reader.read_until(b'\n', &mut buf)).await {
            Ok(Ok(0)) | Ok(Err(_)) => tokio::time::sleep(POLL).await, // stderr 닫힘 — 종료를 기다린다
            Ok(Ok(_)) => {
                state.push(&buf);
                buf.clear();
            }
            Err(_) => {}
        }
    }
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
                    let line = decode_line(&buf);
                    if is_debug_line(&line) {
                        continue;
                    }
                    if let Ok(mut t) = sink.lock() {
                        if t.len() == TAIL_LINES {
                            t.pop_front();
                        }
                        t.push_back(line);
                    }
                }
            }
        }
    });
    let child: SharedChild = Arc::new(tokio::sync::Mutex::new(child));
    let key = NEXT_TUNNEL_KEY.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut live) = LIVE_TUNNELS.lock() {
        live.insert(key, Arc::clone(&child));
    }
    Tunnel {
        local_port: port,
        key,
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

    const ETXTBSY: i32 = 26;
    const PROBE_ARG: &str = "__probe";
    const PROBE_RETRIES: u32 = 100;
    const PROBE_WAIT: Duration = Duration::from_millis(10);

    /// 인자를 무시하는 가짜 ssh 스크립트
    fn fake_ssh(dir: &Path, body: &str) -> PathBuf {
        let path = dir.join("fake-ssh");
        let script = format!("#!/bin/sh\n[ \"$1\" = {PROBE_ARG} ] && exit 0\n{body}\n");
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        wait_until_executable(&path);
        path
    }

    /// 병렬 테스트가 fork 하는 순간 방금 쓴 파일의 쓰기 fd 가 자식에게 잠깐 넘어가
    /// exec 가 ETXTBSY(Text file busy)로 실패할 수 있다(Linux). 한 번 실행에 성공하면
    /// 그 fd 를 쥔 프로세스가 없다는 뜻이라 이후 실행은 안전하다.
    fn wait_until_executable(path: &Path) {
        for _ in 0..PROBE_RETRIES {
            match std::process::Command::new(path).arg(PROBE_ARG).status() {
                Ok(status) => {
                    assert!(status.success(), "fake ssh probe failed: {status}");
                    return;
                }
                Err(e) if e.raw_os_error() == Some(ETXTBSY) => std::thread::sleep(PROBE_WAIT),
                Err(e) => panic!("fake ssh probe failed: {e}"),
            }
        }
        panic!("fake ssh stayed busy: {}", path.display());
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
            // 부하가 큰 병렬 테스트에서도 가짜 ssh 가 pid 를 쓸 시간을 둔다
            Duration::from_millis(1500),
            &[],
            &[],
        )
        .await
        .err()
        .unwrap();
        assert!(err.contains("준비되지 않았습니다"), "{err}");
        // 셸이 pid 를 쓰기 전에 끝난 경우는 남은 프로세스도 없다
        let Ok(pid) = std::fs::read_to_string(&pid_file) else {
            return;
        };
        let pid = pid.trim().to_string();
        std::thread::sleep(Duration::from_millis(200));
        let alive = std::process::Command::new("kill")
            .args(["-0", &pid])
            .status()
            .unwrap()
            .success();
        assert!(!alive, "ssh 프로세스가 남아 있음");
    }

    fn python3_available() -> bool {
        std::process::Command::new("python3")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    }

    /// -L 포트에 리스너를 띄우는 python 스크립트 (가짜 ssh 가 쓰거나, 백그라운드 '남의 리스너' 로 쓴다)
    fn listener_script(dir: &Path) -> PathBuf {
        let py = dir.join("listen.py");
        std::fs::write(&py, "import socket,sys\na=sys.argv[sys.argv.index('-L')+1].split(':')\ns=socket.socket();s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)\ns.bind((a[0],int(a[1])));s.listen()\nsys.stderr.write('debug1: Local forwarding listening on 127.0.0.1 port %s.\\n' % a[1]);sys.stderr.flush()\nwhile True: s.accept()[0].close()\n").unwrap();
        py
    }

    fn kill_pid_file(pid_file: &Path) {
        if let Ok(pid) = std::fs::read_to_string(pid_file) {
            let _ = std::process::Command::new("kill").arg(pid.trim()).status();
        }
    }

    #[tokio::test]
    async fn tunnel_rejects_foreign_listener_when_ssh_exited() {
        // ssh 가 포트를 열기 전에 다른 프로그램이 그 포트를 잡고, ssh 는 포워딩 실패로 끝난 상황
        if !python3_available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let py = listener_script(dir.path());
        let pid_file = dir.path().join("foreign.pid");
        let bin = fake_ssh(
            dir.path(),
            &format!(
                "python3 '{}' \"$@\" 2>/dev/null & echo $! > '{}'; sleep 0.5; echo 'Warning: remote port forwarding failed' >&2; exit 255",
                py.display(),
                pid_file.display()
            ),
        );
        let emit = |_| {};
        let result = open_tunnel_with(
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
        .await;
        kill_pid_file(&pid_file);
        assert!(result.is_err(), "남의 리스너를 터널로 착각함");
    }

    #[tokio::test]
    async fn tunnel_exit_returns_promptly_even_if_stderr_held_open() {
        // ProxyCommand 같은 자식이 stderr 를 쥐고 남아 EOF 가 오지 않아도 멈추지 않아야 한다
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("holder.pid");
        let bin = fake_ssh(
            dir.path(),
            &format!(
                "sleep 30 & echo $! > '{}'; echo 'Permission denied (publickey).' >&2; exit 255",
                pid_file.display()
            ),
        );
        let emit = |_| {};
        let started = std::time::Instant::now();
        let t = agent(None);
        let run = open_tunnel_with(
            &bin,
            &t,
            "db",
            3306,
            None,
            Path::new("/x"),
            "1",
            &emit,
            READY_TIMEOUT,
            &[],
            &[],
        );
        let result = tokio::time::timeout(Duration::from_secs(8), run).await;
        kill_pid_file(&pid_file);
        let err = result.expect("stderr 를 기다리다 멈춤").err().unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(err.contains("Permission denied"), "{err}");
    }

    #[tokio::test]
    async fn tunnel_exit_zero_before_ready_is_explained() {
        let dir = tempfile::tempdir().unwrap();
        let bin = fake_ssh(dir.path(), "exit 0");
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
        assert!(
            err.contains("ControlMaster") || err.contains("준비되기 전에"),
            "{err}"
        );
    }

    #[tokio::test]
    async fn kill_all_tunnels_stops_live_tunnel() {
        // 앱 종료(RunEvent::Exit) 때 부르는 정리 함수 — 열린 터널의 ssh 를 끝내 포트를 놓아야 한다
        if !python3_available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let py = listener_script(dir.path());
        let bin = fake_ssh(
            dir.path(),
            &format!("exec python3 '{}' \"$@\"", py.display()),
        );
        let emit = |_| {};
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
        kill_all_tunnels();
        let mut freed = false;
        for _ in 0..20 {
            if crate::ssh::port_available(port) {
                freed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(freed, "kill_all_tunnels 뒤에도 포트가 열려 있음");
        drop(tunnel);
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
            ssh_link: None,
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

        // ⑤ 사용자 config 가 연결 공유(ControlMaster auto + ControlPersist)를 켜 둬도 닫으면 포워딩이 남지 않는다
        let cfg_dir = tempfile::tempdir().unwrap();
        let cfg = cfg_dir.path().join("config");
        std::fs::write(&cfg, format!(
            "Host *\n  ControlMaster auto\n  ControlPersist 120\n  ControlPath {}/cm-%C\n  UserKnownHostsFile {}\n",
            cfg_dir.path().display(), var("TD_E2E_KNOWN_HOSTS")
        )).unwrap();
        let shared_extra: Vec<OsString> = vec!["-F".into(), cfg.into_os_string()];
        let t = tunnel(SshAuth::KeyFile, Some(var("TD_E2E_SSH_KEY")));
        let shared = open_tunnel_with(
            &super::ssh_binary(),
            &t,
            &db_host,
            3306,
            None,
            &exe,
            "e2e",
            &emit,
            READY_TIMEOUT,
            &[],
            &shared_extra,
        )
        .await
        .expect("연결 공유 config 에서도 터널이 열려야 함");
        let shared_port = shared.local_port;
        shared.close("e2e", &emit).await;
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            crate::ssh::port_available(shared_port),
            "ControlPersist 때문에 포워딩이 남음"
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
        std::fs::write(&py, "import socket,sys\na=sys.argv[sys.argv.index('-L')+1].split(':')\ns=socket.socket();s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)\ns.bind((a[0],int(a[1])));s.listen()\nsys.stderr.write('debug1: Local forwarding listening on 127.0.0.1 port %s.\\n' % a[1]);sys.stderr.flush()\nwhile True: s.accept()[0].close()\n").unwrap();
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
