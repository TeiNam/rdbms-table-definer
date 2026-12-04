// 정보 팝업과 하단 푸터 — 링크는 이름("home"|"repo")만 넘기고 주소는 앱(Rust)에 고정돼 있다.

import { $, tauri } from "./state.js";

const { invoke } = tauri.core;
const box = $("about-dialog");

export function openAbout() {
  box.showModal();
}

export function initAbout(version) {
  for (const el of document.querySelectorAll(".app-version")) el.textContent = version ? `v${version}` : "";
  for (const btn of document.querySelectorAll("[data-link]")) {
    btn.addEventListener("click", () => invoke("open_link", { target: btn.dataset.link }).catch(() => {}));
  }
  $("btn-about-close").addEventListener("click", () => box.close());
}
