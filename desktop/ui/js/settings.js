// 설정 팝업 — 언어(즉시 반영)·업데이트 확인·시작할 때 자동 확인. 메뉴 "설정…"(⌘,)으로 연다.

import { $, setState, tauri } from "./state.js";
import { setLang, t } from "./i18n.js";

const { invoke } = tauri.core;
const box = $("settings-dialog");

let settings = Object.freeze({ language: "ko", checkUpdatesOnStartup: true });
let version = "";
let update = null; // 마지막 확인 결과 { kind: "latest" | "newer" | "error", info?, err? }

/** 설정 일부를 바꿔 저장한다 — 다른 값(언어·저장 경로 등)은 그대로 둔다 */
export async function saveSettings(patch) {
  settings = Object.freeze({ ...settings, ...patch });
  try {
    settings = Object.freeze(await invoke("save_settings", { settings }));
  } catch (err) {
    showResult({ kind: "error", err });
  }
}

function showResult(result) {
  update = result;
  renderResult();
}

function renderResult() {
  const msg = $("update-message");
  const open = $("btn-open-release");
  $("update-result").dataset.state = update?.kind ?? "";
  open.hidden = update?.kind !== "newer";
  msg.textContent = !update
    ? ""
    : update.kind === "error"
      ? t("settings.checkFailed", { err: update.err })
      : update.kind === "newer"
        ? t("settings.newer", { v: update.info.latest.replace(/^v/, "") })
        : t("settings.latest");
}

function render() {
  for (const r of box.querySelectorAll('input[name="language"]')) r.checked = r.value === settings.language;
  $("auto-update").checked = settings.checkUpdatesOnStartup;
  $("settings-version").textContent = t("settings.current", { v: version });
  renderResult();
}

/** 업데이트 확인 — 수동은 결과를 보여주고, 자동(quiet)은 새 버전일 때만 헤더 배지를 띄운다 */
export async function checkUpdate({ quiet = false } = {}) {
  const btn = $("btn-check-update");
  if (!quiet) {
    btn.disabled = true;
    btn.textContent = t("settings.checking");
  }
  try {
    const info = await invoke("check_update");
    if (!quiet) showResult({ kind: info.hasUpdate ? "newer" : "latest", info });
    showBadge(info);
  } catch (err) {
    if (!quiet) showResult({ kind: "error", err });
  } finally {
    btn.disabled = false;
    btn.textContent = t("settings.check");
  }
}

let badgeInfo = null;
function showBadge(info) {
  badgeInfo = info?.hasUpdate ? info : null;
  const badge = $("update-badge");
  badge.hidden = !badgeInfo;
  if (badgeInfo) badge.textContent = t("app.updateBadge", { v: badgeInfo.latest.replace(/^v/, "") });
}

function openRelease(info) {
  // 주소가 아니라 태그만 넘긴다 — 앱(Rust)이 이 저장소의 릴리즈 주소를 만든다
  if (info?.latest) invoke("open_release_page", { tag: info.latest }).catch((err) => showResult({ kind: "error", err }));
}

export function openSettings() {
  render();
  box.showModal();
}

/** 언어가 바뀐 뒤 이 모듈이 그린 동적 문구를 다시 그린다 */
export function refreshSettingsText() {
  render();
  showBadge(badgeInfo);
}

export async function initSettings(initial) {
  settings = Object.freeze({ ...initial }); // outputDir 등 모든 값을 들고 있어야 저장할 때 지워지지 않는다
  version = await invoke("get_version").catch(() => "");
  for (const r of box.querySelectorAll('input[name="language"]')) {
    r.addEventListener("change", async () => {
      await saveSettings({ language: r.value });
      setLang(r.value);
      refreshSettingsText();
      setState({}); // 목록·버튼 문구 다시 그리기
    });
  }
  $("auto-update").addEventListener("change", (e) => saveSettings({ checkUpdatesOnStartup: e.target.checked }));
  $("btn-check-update").addEventListener("click", () => checkUpdate());
  $("btn-open-release").addEventListener("click", () => openRelease(update?.info));
  $("update-badge").addEventListener("click", () => openRelease(badgeInfo));
  $("btn-settings-close").addEventListener("click", () => box.close());
  if (settings.checkUpdatesOnStartup) checkUpdate({ quiet: true });
}
