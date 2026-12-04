//! td-export 데스크톱 앱 — CLI(`td-export`)를 사이드카로 실행하는 얇은 GUI.

mod args;
mod commands;
mod conn_test;
mod i18n;
mod json_store;
mod menu;
mod profile;
mod runner;
mod secrets;
mod settings;
mod ssh;
mod ssh_conn;
mod tunnel;
mod update;

/// 앱 실행 파일이 ssh 의 askpass 로 불렸으면 돌려줄 비밀값 — main 맨 앞에서 확인하고, 있으면 창 없이 끝낸다
pub fn askpass_reply_from_env() -> Option<String> {
    let flag = std::env::var(ssh::ASKPASS_FLAG_ENV).ok();
    let secret = std::env::var(ssh::ASKPASS_SECRET_ENV).ok();
    ssh::askpass_reply(flag.as_deref(), secret.as_deref())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        // Rust 쪽에서만 URL 을 연다 (프런트엔드 capability 에는 opener 권한을 주지 않는다)
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // 저장된 언어가 있으면 앱 문구(오류 등)를 그 언어로
            if let Some(lang) = settings::load_settings(app.handle()).language {
                i18n::set_lang(lang);
            }
            app.set_menu(menu::build_menu(app.handle())?)?;
            Ok(())
        })
        .on_menu_event(|app, event| menu::on_menu_event(app, event.id().as_ref()))
        .manage(runner::BatchLock::default())
        .invoke_handler(tauri::generate_handler![
            commands::list_profiles,
            commands::save_profile,
            commands::delete_profile,
            runner::run_batch,
            conn_test::test_connection,
            settings::get_settings,
            settings::save_settings,
            settings::get_startup_output_dir,
            ssh_conn::list_ssh_connections,
            ssh_conn::save_ssh_connection,
            ssh_conn::delete_ssh_connection,
            update::get_version,
            update::check_update,
            update::open_release_page,
            update::open_link,
        ])
        .build(tauri::generate_context!())
        .expect("Table Definer failed to start")
        .run(|_, event| {
            // 종료할 때 async 작업은 drop 되지 않으므로, 열려 있는 SSH 터널을 직접 끝낸다
            if let tauri::RunEvent::Exit = event {
                tunnel::kill_all_tunnels();
            }
        });
}

#[cfg(test)]
mod tests {
    /// 앱 버전은 함께 번들하는 CLI 버전과 같아야 한다 (업데이트 확인이 같은 릴리즈 태그와 비교)
    #[test]
    fn desktop_version_matches_cli_version() {
        let root = include_str!("../../../Cargo.toml");
        let cli = root
            .lines()
            .find_map(|l| l.strip_prefix("version = \""))
            .and_then(|v| v.strip_suffix('"'))
            .expect("루트 Cargo.toml 에 version 없음");
        assert_eq!(env!("CARGO_PKG_VERSION"), cli);
    }
}
