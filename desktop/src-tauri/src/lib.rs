//! td-export 데스크톱 앱 — CLI(`td-export`)를 사이드카로 실행하는 얇은 GUI.

mod commands;
mod profile;
mod secrets;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::list_profiles,
            commands::save_profile,
            commands::delete_profile,
        ])
        .run(tauri::generate_context!())
        .expect("td-export 데스크톱 앱 실행 실패");
}
