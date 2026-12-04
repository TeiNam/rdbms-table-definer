//! SSH 터널용 순수 함수 — ssh 인자, 로컬 포트, 파일 이름 라벨, askpass 환경.
//!
//! 비밀번호는 인자에 넣지 않는다. askpass 로 쓸 때만 자식 환경변수로 넘긴다.

use std::ffi::OsString;
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;

use crate::profile::{DbKind, Profile, SshAuth, SshTunnel};

/// 터널 준비(로컬 포트 접속 가능)를 기다리는 최대 시간
pub const READY_TIMEOUT: Duration = Duration::from_secs(20);
/// 자동 포트가 그 사이 다른 프로세스에 잡혔을 때 다시 시도하는 횟수
pub const AUTO_PORT_ATTEMPTS: usize = 3;

/// 앱 실행 파일이 askpass 로 불렸음을 알리는 환경변수와, 그때 돌려줄 비밀값
pub const ASKPASS_FLAG_ENV: &str = "TD_DEFINER_ASKPASS";
pub const ASKPASS_SECRET_ENV: &str = "TD_DEFINER_SSH_SECRET";

/// 공통 옵션 (spec): 포워딩 실패 시 종료, 처음 보는 호스트 키만 자동 신뢰, 연결 유지·시간 제한.
/// ControlMaster/ControlPath 는 사용자 config 의 연결 공유(ControlPersist)가 터널을 앱 밖으로 빼돌리지 않게 끈다
const COMMON_OPTIONS: [&str; 6] = [
    "ExitOnForwardFailure=yes",
    "StrictHostKeyChecking=accept-new",
    "ServerAliveInterval=30",
    "ConnectTimeout=15",
    "ControlMaster=no",
    "ControlPath=none",
];

/// ssh 가 `-v` 로 알려 주는 "포워딩 준비됨" 줄 — 이 줄이 나와야 그 포트를 ssh 가 직접 연 것으로 본다
pub fn is_forward_ready(stderr_line: &str, local_port: u16) -> bool {
    stderr_line.contains(&format!(
        "Local forwarding listening on 127.0.0.1 port {local_port}."
    ))
}

/// `-v` 디버그 줄 — 로그 화면에는 보여주지 않는다
pub fn is_debug_line(stderr_line: &str) -> bool {
    stderr_line.starts_with("debug")
}

/// 로컬 포워딩 지정 — 항상 127.0.0.1 에만 bind 한다. IPv6 DB 주소는 대괄호로 감싼다
pub fn forward_spec(local_port: u16, db_host: &str, db_port: u16) -> String {
    let host = db_host.trim();
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    format!("127.0.0.1:{local_port}:{host}:{db_port}")
}

/// ssh 인자 (셸을 거치지 않고 그대로 실행). host 는 맨 끝 — 그 뒤 인자는 원격 명령이 된다
pub fn ssh_args(
    t: &SshTunnel,
    db_host: &str,
    db_port: u16,
    local_port: u16,
    use_askpass: bool,
) -> Vec<OsString> {
    // -v: 준비 신호("Local forwarding listening on ...")를 받으려고 켠다 (debug 줄은 화면에 안 보임)
    let mut args: Vec<OsString> = vec!["-N".into(), "-T".into(), "-v".into()];
    let mut opt = |value: &str| args.extend(["-o".into(), OsString::from(value)]);
    COMMON_OPTIONS.iter().for_each(|o| opt(o));
    if !use_askpass {
        // 대화형 질문 없이 바로 실패하게 (agent·암호 없는 키)
        opt("BatchMode=yes");
    }
    match t.auth {
        SshAuth::Password => {
            opt("PreferredAuthentications=password,keyboard-interactive");
            // 틀린 비밀번호를 여러 번 보내 계정이 잠기지 않게
            opt("NumberOfPasswordPrompts=1");
        }
        // 공개키가 거부돼도 키 암호가 서버 로그인 비밀번호로 나가지 않게
        SshAuth::KeyFile => opt("PreferredAuthentications=publickey"),
        SshAuth::Agent => {}
    }
    if let (SshAuth::KeyFile, Some(key)) = (t.auth, &t.key_file) {
        args.extend([
            "-i".into(),
            key.as_os_str().to_owned(),
            "-o".into(),
            "IdentitiesOnly=yes".into(),
        ]);
    }
    if let Some(port) = t.port {
        args.extend(["-p".into(), port.to_string().into()]);
    }
    if let Some(user) = &t.user {
        args.extend(["-l".into(), user.into()]);
    }
    args.extend([
        "-L".into(),
        forward_spec(local_port, db_host, db_port).into(),
        t.host.trim().into(),
    ]);
    args
}

/// 자동 포트로 OS 에 받아 볼 후보 수
const PICK_CANDIDATES: usize = 32;
/// 이미 누가 듣고 있는지 확인하는 접속 시도 시간
const CONNECT_PROBE: Duration = Duration::from_millis(150);
/// 사용 여부를 확인할 주소 — macOS 는 0.0.0.0·::1 에 열린 포트가 있어도 127.0.0.1 bind 가 성공한다
const PROBE_BIND_ADDRS: [IpAddr; 4] = [
    IpAddr::V4(Ipv4Addr::LOCALHOST),
    IpAddr::V4(Ipv4Addr::UNSPECIFIED),
    IpAddr::V6(Ipv6Addr::LOCALHOST),
    IpAddr::V6(Ipv6Addr::UNSPECIFIED),
];
const PROBE_CONNECT_ADDRS: [IpAddr; 2] = [
    IpAddr::V4(Ipv4Addr::LOCALHOST),
    IpAddr::V6(Ipv6Addr::LOCALHOST),
];

/// 자동 포트 — OS 가 준 후보 중 예약(다른 프로필의 고정 포트)이 아니고 어디서도 쓰지 않는 포트
pub fn pick_free_port(reserved: &[u16]) -> std::io::Result<u16> {
    let candidates = (0..PICK_CANDIDATES).filter_map(|_| {
        TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map(|a| a.port())
            .ok()
    });
    pick_port_from(candidates, reserved, |p| !port_available(p)).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            crate::i18n::tr(
                "비어 있는 로컬 포트를 찾지 못했습니다",
                "No free local port was found",
            ),
        )
    })
}

/// 후보 중 첫 번째로 쓸 수 있는 포트
pub fn pick_port_from(
    candidates: impl Iterator<Item = u16>,
    reserved: &[u16],
    in_use: impl Fn(u16) -> bool,
) -> Option<u16> {
    candidates
        .into_iter()
        .find(|p| *p != 0 && !reserved.contains(p) && !in_use(*p))
}

/// 이 포트를 지금 쓸 수 있는지 — 모든 로컬 주소에서 bind 가 되고, 아무도 듣고 있지 않아야 한다
pub fn port_available(port: u16) -> bool {
    let binds_ok = PROBE_BIND_ADDRS
        .iter()
        .all(|ip| match TcpListener::bind((*ip, port)) {
            Ok(_) => true,
            // 이 주소 체계가 없는 환경(IPv6 꺼짐 등)은 건너뛰고, 사용 중·권한 없음만 막는다
            Err(e) => !matches!(e.kind(), ErrorKind::AddrInUse | ErrorKind::PermissionDenied),
        });
    binds_ok
        && !PROBE_CONNECT_ADDRS.iter().any(|ip| {
            TcpStream::connect_timeout(&SocketAddr::new(*ip, port), CONNECT_PROBE).is_ok()
        })
}

/// ssh 가 로컬 포트를 열지 못했다는 메시지인지 (자동 포트 재시도 판단)
pub fn is_port_conflict(stderr_line: &str) -> bool {
    stderr_line.contains("Address already in use") || stderr_line.contains("cannot listen to port")
}

/// 결과 파일 이름 라벨 — CLI `source_label` 규칙과 같다 (터널이어도 직접 접속할 때와 같은 이름)
pub fn source_label(p: &Profile) -> String {
    let endpoint = p.endpoint.trim();
    let port = p.port.unwrap_or_else(|| p.db_type.default_port());
    let port_part = if port == p.db_type.default_port() {
        String::new()
    } else {
        format!("_{port}")
    };
    let db_part = match (p.db_type, p.database.as_deref().map(str::trim)) {
        (DbKind::Postgres, Some(db)) if !db.is_empty() => format!("@{db}"),
        _ => String::new(),
    };
    format!("{endpoint}{port_part}{db_part}")
}

/// ssh 가 비밀번호·키 암호를 물을 때 앱 실행 파일을 askpass 로 부르게 하는 환경
pub fn askpass_env(secret: &str, exe: &Path) -> Vec<(OsString, OsString)> {
    let mut env = vec![
        ("SSH_ASKPASS".into(), exe.as_os_str().to_owned()),
        ("SSH_ASKPASS_REQUIRE".into(), "force".into()),
        (ASKPASS_FLAG_ENV.into(), "1".into()),
        (ASKPASS_SECRET_ENV.into(), secret.into()),
    ];
    if std::env::var_os("DISPLAY").is_none() {
        // 구버전 OpenSSH 는 DISPLAY 가 있어야 askpass 를 쓴다
        env.push(("DISPLAY".into(), ":0".into()));
    }
    env
}

/// askpass 로 불렸으면 돌려줄 값 (main 맨 앞에서 확인)
pub fn askpass_reply(flag: Option<&str>, secret: Option<&str>) -> Option<String> {
    (flag == Some("1")).then(|| secret.unwrap_or_default().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{DbKind, SshAuth};

    fn agent() -> SshTunnel {
        SshTunnel {
            host: "bastion".into(),
            port: None,
            user: None,
            auth: SshAuth::Agent,
            key_file: None,
            local_port: None,
        }
    }

    fn strs(args: &[OsString]) -> Vec<String> {
        args.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn has_pair(args: &[String], a: &str, b: &str) -> bool {
        args.windows(2).any(|w| w[0] == a && w[1] == b)
    }

    #[test]
    fn ssh_args_agent() {
        let args = strs(&ssh_args(&agent(), "db.internal", 3306, 15000, false));
        assert!(has_pair(&args, "-o", "BatchMode=yes"));
        assert!(has_pair(&args, "-o", "ExitOnForwardFailure=yes"));
        assert!(has_pair(&args, "-o", "StrictHostKeyChecking=accept-new"));
        assert!(has_pair(&args, "-L", "127.0.0.1:15000:db.internal:3306"));
        assert!(args.contains(&"-N".to_string()) && args.contains(&"-T".to_string()));
        assert_eq!(args.last().unwrap(), "bastion");
    }

    #[test]
    fn ssh_args_keyfile_with_secret_uses_askpass() {
        let t = SshTunnel {
            auth: SshAuth::KeyFile,
            key_file: Some("/k/id".into()),
            port: Some(2222),
            user: Some("ec2".into()),
            ..agent()
        };
        let args = strs(&ssh_args(&t, "db", 5432, 15001, true));
        assert!(!args.iter().any(|a| a == "BatchMode=yes"));
        assert!(has_pair(&args, "-i", "/k/id"));
        assert!(has_pair(&args, "-o", "IdentitiesOnly=yes"));
        assert!(has_pair(&args, "-p", "2222"));
        assert!(has_pair(&args, "-l", "ec2"));
        assert_eq!(args.last().unwrap(), "bastion");
    }

    #[test]
    fn ssh_args_password() {
        let t = SshTunnel {
            auth: SshAuth::Password,
            ..agent()
        };
        let args = strs(&ssh_args(&t, "db", 3306, 15002, true));
        assert!(has_pair(
            &args,
            "-o",
            "PreferredAuthentications=password,keyboard-interactive"
        ));
    }

    #[test]
    fn ssh_args_never_contains_secret_or_gateway() {
        let t = SshTunnel {
            auth: SshAuth::Password,
            ..agent()
        };
        let args = strs(&ssh_args(&t, "db", 3306, 15003, true));
        assert!(!args.iter().any(|a| a == "-g" || a.contains("GatewayPorts")));
        let forward = &args[args.iter().position(|a| a == "-L").unwrap() + 1];
        assert!(forward.starts_with("127.0.0.1:"));
        assert_eq!(args.iter().filter(|a| *a == "-L").count(), 1);
    }

    #[test]
    fn ssh_args_disable_connection_sharing() {
        // ~/.ssh/config 의 ControlMaster/ControlPersist 가 터널을 앱 밖으로 빼돌리지 않게
        let args = strs(&ssh_args(&agent(), "db", 3306, 15000, false));
        assert!(has_pair(&args, "-o", "ControlMaster=no"));
        assert!(has_pair(&args, "-o", "ControlPath=none"));
    }

    #[test]
    fn ssh_args_keyfile_is_publickey_only() {
        // 공개키가 거부돼도 키 암호가 서버 로그인 비밀번호로 나가지 않게
        let t = SshTunnel {
            auth: SshAuth::KeyFile,
            key_file: Some("/k".into()),
            ..agent()
        };
        let args = strs(&ssh_args(&t, "db", 3306, 15000, true));
        assert!(has_pair(&args, "-o", "PreferredAuthentications=publickey"));
    }

    #[test]
    fn ssh_args_password_tries_once() {
        let t = SshTunnel {
            auth: SshAuth::Password,
            ..agent()
        };
        let args = strs(&ssh_args(&t, "db", 3306, 15000, true));
        assert!(has_pair(&args, "-o", "NumberOfPasswordPrompts=1"));
    }

    #[test]
    fn forward_spec_wraps_ipv6() {
        assert_eq!(
            forward_spec(15000, "::1", 5432),
            "127.0.0.1:15000:[::1]:5432"
        );
        assert_eq!(forward_spec(15000, "db", 5432), "127.0.0.1:15000:db:5432");
    }

    // 병렬로 도는 다른 테스트도 임시 포트를 잡으므로, "놓았다가 다시 잡기"는 단언하지 않는다
    #[test]
    fn pick_free_port_gives_distinct_nonzero_ports() {
        let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let held_port = held.local_addr().unwrap().port();
        let picked = pick_free_port(&[]).unwrap();
        assert_ne!(picked, 0);
        assert_ne!(picked, held_port, "잡혀 있는 포트를 다시 고름");
    }

    #[test]
    fn port_available_false_when_bound() {
        let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        assert!(!port_available(held.local_addr().unwrap().port()));
    }

    #[test]
    fn port_in_use_detects_wildcard_listener() {
        // macOS 는 0.0.0.0:P 가 열려 있어도 127.0.0.1:P bind 가 성공하므로 따로 확인해야 한다
        let held = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
        assert!(!port_available(held.local_addr().unwrap().port()));
    }

    #[test]
    fn port_in_use_detects_ipv6_loopback_listener() {
        let Ok(held) = std::net::TcpListener::bind("[::1]:0") else {
            return; // IPv6 를 쓸 수 없는 환경
        };
        assert!(!port_available(held.local_addr().unwrap().port()));
    }

    #[test]
    fn pick_port_skips_reserved_and_in_use() {
        let picked = pick_port_from([5000, 5001, 5002].into_iter(), &[5000], |p| p == 5001);
        assert_eq!(picked, Some(5002));
        assert_eq!(pick_port_from([5000].into_iter(), &[5000], |_| false), None);
    }

    #[test]
    fn is_port_conflict_matches_openssh_messages() {
        assert!(is_port_conflict(
            "bind [127.0.0.1]:15000: Address already in use"
        ));
        assert!(is_port_conflict(
            "channel_setup_fwd_listener_tcpip: cannot listen to port: 15000"
        ));
        assert!(!is_port_conflict("Permission denied (publickey)."));
    }

    #[test]
    fn source_label_matches_cli_rule() {
        let base = crate::profile::Profile {
            id: "1".into(),
            name: "a".into(),
            db_type: DbKind::Mysql,
            endpoint: " db ".into(),
            port: None,
            user: "u".into(),
            database: Some("ignored".into()),
            target_db: String::new(),
            except_tables: String::new(),
            ssl_mode: None,
            ssl_ca: None,
            skip_definer: false,
            environment: None,
            tags: Vec::new(),
            ssh: None,
            ssh_link: None,
        };
        assert_eq!(source_label(&base), "db");
        assert_eq!(
            source_label(&crate::profile::Profile {
                port: Some(3307),
                ..base.clone()
            }),
            "db_3307"
        );
        let pg = crate::profile::Profile {
            db_type: DbKind::Postgres,
            database: Some("app".into()),
            ..base.clone()
        };
        assert_eq!(source_label(&pg), "db@app");
        assert_eq!(
            source_label(&crate::profile::Profile {
                port: Some(5432),
                ..pg
            }),
            "db@app"
        );
    }

    #[test]
    fn askpass_env_sets_required_vars_without_leaking_elsewhere() {
        let env = askpass_env("s3cret", Path::new("/app/td"));
        let get = |k: &str| {
            env.iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.to_string_lossy().into_owned())
        };
        assert_eq!(get("SSH_ASKPASS").as_deref(), Some("/app/td"));
        assert_eq!(get("SSH_ASKPASS_REQUIRE").as_deref(), Some("force"));
        assert_eq!(get("TD_DEFINER_ASKPASS").as_deref(), Some("1"));
        assert_eq!(get("TD_DEFINER_SSH_SECRET").as_deref(), Some("s3cret"));
    }

    #[test]
    fn askpass_reply_only_when_flag_set() {
        assert_eq!(askpass_reply(Some("1"), Some("pw")), Some("pw".into()));
        assert_eq!(askpass_reply(Some("1"), None), Some(String::new()));
        assert_eq!(askpass_reply(None, Some("pw")), None);
        assert_eq!(askpass_reply(Some("0"), Some("pw")), None);
    }
}
