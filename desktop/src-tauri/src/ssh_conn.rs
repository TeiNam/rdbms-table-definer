//! 저장된 SSH 접속(공유 bastion) — `ssh_connections.json`. 프로필은 id 로 가리킨다(참조).
//!
//! 비밀번호·키 암호는 접속마다 키체인 `ssh-conn:<id>` 에 한 번만 저장한다.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::commands::{
    PasswordUpdate, SecretAction, new_id, ssh_secret_action, store as profile_store,
};
use crate::i18n::{tr, trf};
use crate::json_store::JsonStore;
use crate::profile::{Profile, SshAuth, SshTunnel, validate_ssh};
use crate::secrets;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SshConnection {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: Option<u16>,
    pub user: Option<String>,
    pub auth: SshAuth,
    pub key_file: Option<PathBuf>,
}

pub type SshConnStore = JsonStore<Vec<SshConnection>>;

impl SshConnection {
    /// 실행용 터널 설정 — 로컬 포트는 프로필 값
    pub fn tunnel(&self, local_port: Option<u16>) -> SshTunnel {
        SshTunnel {
            host: self.host.clone(),
            port: self.port,
            user: self.user.clone(),
            auth: self.auth,
            key_file: self.key_file.clone(),
            local_port,
        }
    }

    pub fn tidy(self) -> Self {
        SshConnection {
            name: self.name.trim().to_string(),
            host: self.host.trim().to_string(),
            user: self
                .user
                .map(|u| u.trim().to_string())
                .filter(|u| !u.is_empty()),
            ..self
        }
    }

    /// 이름 필수·대소문자 무시 중복 금지 + 프로필 SSH 와 같은 host/user/port/keyFile 규칙
    pub fn validate(&self, others: &[SshConnection]) -> Result<(), String> {
        let name = self.name.trim().to_lowercase();
        if name.is_empty() {
            return Err(tr(
                "SSH 접속 이름을 입력하세요",
                "Enter a name for the SSH connection",
            ));
        }
        if others
            .iter()
            .any(|o| o.id != self.id && o.name.trim().to_lowercase() == name)
        {
            return Err(tr(
                "같은 이름의 SSH 접속이 있습니다",
                "An SSH connection with this name already exists",
            ));
        }
        validate_ssh(&self.tunnel(None), None)
    }
}

pub fn conn_store(app: &AppHandle) -> Result<SshConnStore, String> {
    let dir = app.path().app_config_dir().map_err(|e| {
        trf!(
            "설정 폴더 위치를 찾을 수 없습니다: {e}",
            "Cannot locate the settings folder: {e}"
        )
    })?;
    Ok(SshConnStore::new(dir.join("ssh_connections.json")))
}

/// 이 접속을 쓰는 프로필 이름
pub fn users_of(id: &str, profiles: &[Profile]) -> Vec<String> {
    profiles
        .iter()
        .filter(|p| p.ssh_link.as_ref().is_some_and(|l| l.connection_id == id))
        .map(|p| p.name.clone())
        .collect()
}

/// 접속 삭제 — 쓰는 프로필이 있으면 거절, 없으면 키체인부터 지우고 목록 저장 (순서를 테스트로 고정)
pub(crate) fn remove_connection(
    store: &SshConnStore,
    profiles: &[Profile],
    id: &str,
    delete_secret: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    let users = users_of(id, profiles);
    if !users.is_empty() {
        let names = users.join(", ");
        return Err(trf!(
            "이 SSH 접속을 쓰는 프로필이 있어 삭제할 수 없습니다: {names}",
            "This SSH connection is used by profiles and cannot be deleted: {names}"
        ));
    }
    let conns = store.load()?;
    delete_secret(&secrets::ssh_conn_account(id))?;
    let next: Vec<SshConnection> = conns.into_iter().filter(|c| c.id != id).collect();
    store.save(&next)
}

/// 실행할 터널과 비밀값 키체인 계정 — 직접 입력이면 `<프로필 id>:ssh`, 연결이면 `ssh-conn:<접속 id>`
pub fn resolve_tunnel(
    p: &Profile,
    conns: &[SshConnection],
) -> Result<Option<(SshTunnel, String)>, String> {
    if let Some(t) = &p.ssh {
        return Ok(Some((t.clone(), secrets::ssh_account(&p.id))));
    }
    let Some(link) = &p.ssh_link else {
        return Ok(None);
    };
    let conn = conns
        .iter()
        .find(|c| c.id == link.connection_id)
        .ok_or_else(|| tr("SSH 접속을 찾을 수 없습니다", "SSH connection not found"))?;
    Ok(Some((
        conn.tunnel(link.local_port),
        secrets::ssh_conn_account(&conn.id),
    )))
}

/// 자동 포트에서 뺄 포트 — 직접 입력·연결 양쪽의 고정 로컬 포트
pub fn reserved_ports(profiles: &[Profile]) -> Vec<u16> {
    profiles
        .iter()
        .filter_map(|p| {
            p.ssh
                .as_ref()
                .and_then(|t| t.local_port)
                .or(p.ssh_link.as_ref().and_then(|l| l.local_port))
        })
        .collect()
}

/// 저장된 프로필을 접속으로 올릴 때 — 비밀번호 칸이 비어 있으면(Keep) 그 프로필의 SSH 비밀값을 옮겨 온다.
/// 그러지 않으면 프로필 저장 때 `<프로필 id>:ssh` 가 지워져 비밀번호가 사라진다
pub(crate) fn conn_secret_update(
    update: PasswordUpdate,
    from_profile: Option<&str>,
    get: impl Fn(&str) -> Result<Option<String>, String>,
) -> Result<PasswordUpdate, String> {
    match (update, from_profile) {
        (PasswordUpdate::Keep, Some(pid)) => Ok(get(&secrets::ssh_account(pid))?
            .map(PasswordUpdate::Set)
            .unwrap_or(PasswordUpdate::Keep)),
        (update, _) => Ok(update),
    }
}

#[tauri::command]
pub fn list_ssh_connections(app: AppHandle) -> Result<Vec<SshConnection>, String> {
    conn_store(&app)?.load()
}

#[tauri::command]
pub fn save_ssh_connection(
    app: AppHandle,
    connection: SshConnection,
    password: PasswordUpdate,
    // "새 SSH 접속으로 저장" 을 누른 프로필 (이미 저장된 프로필일 때만)
    from_profile: Option<String>,
) -> Result<SshConnection, String> {
    let password = conn_secret_update(password, from_profile.as_deref(), secrets::get_password)?;
    let store = conn_store(&app)?;
    let conns = store.load()?;
    let conn = if connection.id.trim().is_empty() {
        SshConnection {
            id: new_id(),
            ..connection
        }
    } else {
        connection
    }
    .tidy();
    conn.validate(&conns)?;

    let account = secrets::ssh_conn_account(&conn.id);
    match ssh_secret_action(Some(&conn.tunnel(None)), &password) {
        SecretAction::Delete => secrets::delete_password(&account)?,
        SecretAction::Set(v) => secrets::set_password(&account, &v)?,
        SecretAction::Keep => {}
    }

    let replaced = conns.iter().any(|c| c.id == conn.id);
    let next: Vec<SshConnection> = if replaced {
        conns
            .into_iter()
            .map(|c| if c.id == conn.id { conn.clone() } else { c })
            .collect()
    } else {
        conns.into_iter().chain([conn.clone()]).collect()
    };
    store.save(&next)?;
    Ok(conn)
}

#[tauri::command]
pub fn delete_ssh_connection(app: AppHandle, id: String) -> Result<(), String> {
    let profiles = profile_store(&app)?.load()?;
    remove_connection(&conn_store(&app)?, &profiles, &id, secrets::delete_password)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{DbKind, Profile, SshLink, SslMode};

    fn conn(id: &str, name: &str) -> SshConnection {
        SshConnection {
            id: id.into(),
            name: name.into(),
            host: "bastion".into(),
            port: None,
            user: Some("ec2".into()),
            auth: SshAuth::Agent,
            key_file: None,
        }
    }

    fn profile(id: &str, name: &str, link: Option<&str>) -> Profile {
        Profile {
            id: id.into(),
            name: name.into(),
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
            ssh_link: link.map(|c| SshLink {
                connection_id: c.into(),
                local_port: None,
            }),
        }
    }

    #[test]
    fn resolve_manual_tunnel() {
        let mut p = profile("p1", "a", None);
        p.ssh = Some(conn("x", "x").tunnel(Some(15000)));
        let (t, account) = resolve_tunnel(&p, &[]).unwrap().unwrap();
        assert_eq!(t.local_port, Some(15000));
        assert_eq!(account, "p1:ssh");
    }

    #[test]
    fn resolve_linked_tunnel_uses_profile_local_port() {
        let mut p = profile("p1", "a", Some("c1"));
        p.ssh_link.as_mut().unwrap().local_port = Some(15432);
        let (t, account) = resolve_tunnel(&p, &[conn("c1", "bastion")])
            .unwrap()
            .unwrap();
        assert_eq!(t.host, "bastion");
        assert_eq!(t.local_port, Some(15432));
        assert_eq!(account, "ssh-conn:c1");
    }

    #[test]
    fn resolve_missing_connection_errors() {
        let p = profile("p1", "a", Some("gone"));
        assert!(resolve_tunnel(&p, &[conn("c1", "bastion")]).is_err());
        assert_eq!(
            resolve_tunnel(&profile("p2", "b", None), &[]).unwrap(),
            None
        );
    }

    #[test]
    fn reserved_ports_include_linked() {
        let mut manual = profile("p1", "a", None);
        manual.ssh = Some(conn("x", "x").tunnel(Some(15000)));
        let mut linked = profile("p2", "b", Some("c1"));
        linked.ssh_link.as_mut().unwrap().local_port = Some(15001);
        let auto = profile("p3", "c", Some("c1"));
        assert_eq!(reserved_ports(&[manual, linked, auto]), [15000, 15001]);
    }

    #[test]
    fn save_as_copies_profile_secret_when_kept() {
        // 저장된 프로필을 접속으로 올릴 때 비밀번호 칸이 비어 있으면(Keep) 프로필의 SSH 비밀값을 옮긴다
        let get = |account: &str| -> Result<Option<String>, String> {
            Ok((account == "p1:ssh").then(|| "stored".to_string()))
        };
        assert_eq!(
            conn_secret_update(PasswordUpdate::Keep, Some("p1"), get).unwrap(),
            PasswordUpdate::Set("stored".into())
        );
        assert_eq!(
            conn_secret_update(PasswordUpdate::Keep, None, get).unwrap(),
            PasswordUpdate::Keep
        );
        assert_eq!(
            conn_secret_update(PasswordUpdate::Set("typed".into()), Some("p1"), get).unwrap(),
            PasswordUpdate::Set("typed".into())
        );
        assert_eq!(
            conn_secret_update(PasswordUpdate::Keep, Some("none"), get).unwrap(),
            PasswordUpdate::Keep
        );
    }

    #[test]
    fn connection_validate_rules() {
        assert!(conn("1", " ").validate(&[]).is_err());
        assert!(
            conn("2", "Bastion")
                .validate(&[conn("1", "bastion")])
                .is_err()
        );
        assert!(
            conn("1", "bastion")
                .validate(&[conn("1", "bastion")])
                .is_ok()
        );
        assert!(
            SshConnection {
                host: "-x".into(),
                ..conn("1", "a")
            }
            .validate(&[])
            .is_err()
        );
        assert!(
            SshConnection {
                auth: SshAuth::KeyFile,
                ..conn("1", "a")
            }
            .validate(&[])
            .is_err()
        );
    }

    #[test]
    fn connection_tunnel_uses_given_local_port() {
        let t = conn("1", "a").tunnel(Some(15432));
        assert_eq!(t.host, "bastion");
        assert_eq!(t.local_port, Some(15432));
    }

    #[test]
    fn profile_rejects_both_manual_and_link() {
        let mut p = profile("p", "a", Some("1"));
        p.ssh = Some(conn("1", "x").tunnel(None));
        assert!(p.validate(&[]).is_err());
    }

    #[test]
    fn profile_link_rejects_verify_full() {
        let p = Profile {
            ssl_mode: Some(SslMode::VerifyFull),
            ..profile("p", "a", Some("1"))
        };
        assert!(p.validate(&[]).unwrap_err().contains("verify-full"));
        let p = Profile {
            ssl_mode: Some(SslMode::VerifyCa),
            ..p
        };
        assert!(p.validate(&[]).is_ok());
    }

    #[test]
    fn loads_profile_without_ssh_link() {
        let json = r#"{"id":"1","name":"a","dbType":"mysql","endpoint":"h","port":null,"user":"u",
            "database":null,"targetDb":"","exceptTables":"","sslMode":null,"sslCa":null,
            "skipDefiner":false,"environment":null,"tags":[],"ssh":null}"#;
        let p: Profile = serde_json::from_str(json).unwrap();
        assert_eq!(p.ssh_link, None);
    }

    #[test]
    fn users_of_lists_profile_names() {
        let profiles = [
            profile("p1", "prod", Some("c1")),
            profile("p2", "stg", Some("c2")),
            profile("p3", "dev", Some("c1")),
        ];
        assert_eq!(users_of("c1", &profiles), ["prod", "dev"]);
    }

    #[test]
    fn delete_connection_in_use_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let store = SshConnStore::new(dir.path().join("ssh_connections.json"));
        store.save(&vec![conn("c1", "bastion")]).unwrap();
        let profiles = [profile("p1", "prod-db", Some("c1"))];
        let mut deleted = Vec::new();
        let err = remove_connection(&store, &profiles, "c1", |a| {
            deleted.push(a.to_string());
            Ok(())
        })
        .unwrap_err();
        assert!(err.contains("prod-db"), "{err}");
        assert!(deleted.is_empty());
        assert_eq!(store.load().unwrap().len(), 1);
    }

    #[test]
    fn delete_unused_connection_deletes_secret_first() {
        let dir = tempfile::tempdir().unwrap();
        let store = SshConnStore::new(dir.path().join("ssh_connections.json"));
        store.save(&vec![conn("c1", "bastion")]).unwrap();
        let err = remove_connection(&store, &[], "c1", |_| Err("잠김".into())).unwrap_err();
        assert!(err.contains("잠김"));
        assert_eq!(
            store.load().unwrap().len(),
            1,
            "키체인 삭제 실패 시 목록은 그대로"
        );
        remove_connection(&store, &[], "c1", |a| {
            assert_eq!(a, "ssh-conn:c1");
            Ok(())
        })
        .unwrap();
        assert!(store.load().unwrap().is_empty());
    }
}
