// Windows 릴리즈 빌드에서 콘솔 창이 함께 뜨지 않게 한다
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // ssh 가 비밀번호·키 암호를 물을 때(SSH_ASKPASS) — 창을 띄우지 않고 값만 출력한다
    if let Some(reply) = td_export_desktop::askpass_reply_from_env() {
        println!("{reply}");
        return;
    }
    td_export_desktop::run();
}
