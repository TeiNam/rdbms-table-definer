//! td-export 데스크톱 앱 — CLI(`td-export`)를 사이드카로 실행하는 얇은 GUI.

mod profile;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .run(tauri::generate_context!())
        .expect("td-export 데스크톱 앱 실행 실패");
}
