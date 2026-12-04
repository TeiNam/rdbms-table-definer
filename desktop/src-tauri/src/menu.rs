//! 메뉴바와 About — 문구는 현재 언어를 따르고, 언어를 바꾸면 다시 만든다.

use tauri::menu::{Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Runtime};

use crate::i18n::tr;

pub const REPO_URL: &str = "https://github.com/TeiNam/table-define-exporter";
pub const MENU_SETTINGS: &str = "settings";
pub const MENU_SSH: &str = "ssh-connections";
/// 링크를 누를 수 있게 기본 About 대신 앱 안의 정보 창을 연다
pub const MENU_ABOUT: &str = "about";
const APP_NAME: &str = "Table Definer";

/// 메뉴 문구 묶음 (현재 언어)
#[derive(Debug, PartialEq)]
pub struct MenuLabels {
    pub about: String,
    pub settings: String,
    pub ssh: String,
    pub edit: String,
    pub window: String,
    pub file: String,
    pub help: String,
    pub undo: String,
    pub redo: String,
    pub cut: String,
    pub copy: String,
    pub paste: String,
    pub select_all: String,
    pub services: String,
    pub hide: String,
    pub hide_others: String,
    pub show_all: String,
    pub quit: String,
    pub minimize: String,
    pub zoom: String,
}

pub fn menu_labels() -> MenuLabels {
    MenuLabels {
        about: tr("Table Definer 정보", "About Table Definer"),
        settings: tr("설정…", "Settings…"),
        ssh: tr("SSH 접속 관리…", "SSH Connections…"),
        edit: tr("편집", "Edit"),
        window: tr("윈도우", "Window"),
        file: tr("파일", "File"),
        help: tr("도움말", "Help"),
        undo: tr("실행 취소", "Undo"),
        redo: tr("다시 실행", "Redo"),
        cut: tr("오려두기", "Cut"),
        copy: tr("복사하기", "Copy"),
        paste: tr("붙여넣기", "Paste"),
        select_all: tr("전체 선택", "Select All"),
        services: tr("서비스", "Services"),
        hide: tr("Table Definer 가리기", "Hide Table Definer"),
        hide_others: tr("기타 가리기", "Hide Others"),
        show_all: tr("모두 보기", "Show All"),
        quit: tr("Table Definer 종료", "Quit Table Definer"),
        minimize: tr("최소화", "Minimize"),
        zoom: tr("확대/축소", "Zoom"),
    }
}

pub fn build_menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let labels = menu_labels();
    let about = MenuItemBuilder::with_id(MENU_ABOUT, &labels.about).build(app)?;
    let settings = MenuItemBuilder::with_id(MENU_SETTINGS, &labels.settings)
        .accelerator("CmdOrCtrl+,")
        .build(app)?;
    let ssh = MenuItemBuilder::with_id(MENU_SSH, &labels.ssh).build(app)?;
    let edit = SubmenuBuilder::new(app, &labels.edit)
        .undo_with_text(&labels.undo)
        .redo_with_text(&labels.redo)
        .separator()
        .cut_with_text(&labels.cut)
        .copy_with_text(&labels.copy)
        .paste_with_text(&labels.paste)
        .select_all_with_text(&labels.select_all)
        .build()?;

    #[cfg(target_os = "macos")]
    {
        let app_menu = SubmenuBuilder::new(app, APP_NAME)
            .item(&about)
            .separator()
            .item(&settings)
            .item(&ssh)
            .separator()
            .services_with_text(&labels.services)
            .separator()
            .hide_with_text(&labels.hide)
            .hide_others_with_text(&labels.hide_others)
            .show_all_with_text(&labels.show_all)
            .separator()
            .quit_with_text(&labels.quit)
            .build()?;
        let window = SubmenuBuilder::new(app, &labels.window)
            .minimize_with_text(&labels.minimize)
            .maximize_with_text(&labels.zoom)
            .build()?;
        MenuBuilder::new(app)
            .items(&[&app_menu, &edit, &window])
            .build()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let file = SubmenuBuilder::new(app, &labels.file)
            .item(&settings)
            .item(&ssh)
            .separator()
            .quit_with_text(&labels.quit)
            .build()?;
        let help = SubmenuBuilder::new(app, &labels.help)
            .item(&about)
            .build()?;
        MenuBuilder::new(app).items(&[&file, &edit, &help]).build()
    }
}

/// 메뉴 클릭 — 설정·SSH 관리·정보는 화면에 이벤트로 알린다 ("menu://<id>")
pub fn on_menu_event<R: Runtime>(app: &AppHandle<R>, id: &str) {
    if [MENU_SETTINGS, MENU_SSH, MENU_ABOUT].contains(&id) {
        let _ = app.emit(&format!("menu://{id}"), ());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, set_lang};

    #[test]
    fn about_opens_in_app_dialog() {
        // 링크를 누를 수 있게 앱 안의 정보 창으로 연다 (메뉴 이벤트)
        assert_eq!(MENU_ABOUT, "about");
    }

    #[test]
    fn system_menu_items_are_translated() {
        let ko = menu_labels();
        assert_eq!(ko.undo, "실행 취소");
        assert_eq!(ko.quit, "Table Definer 종료");
        set_lang(Lang::En);
        let en = menu_labels();
        set_lang(Lang::Ko);
        assert_eq!(en.copy, "Copy");
        assert_eq!(en.hide, "Hide Table Definer");
    }

    #[test]
    fn menu_labels_follow_language() {
        assert_eq!(menu_labels().settings, "설정…");
        set_lang(Lang::En);
        let en = menu_labels();
        set_lang(Lang::Ko);
        assert_eq!(en.settings, "Settings…");
        assert_eq!(en.about, "About Table Definer");
    }
}
