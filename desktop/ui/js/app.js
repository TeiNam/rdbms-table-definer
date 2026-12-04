// Table Definer 진입점 — 목록·저장 설정을 그리고 팝업 모듈을 연결한다.

import { $, getState, setState, subscribe, tauri } from "./state.js";
import { detectLang, setLang, t } from "./i18n.js";
import { bindList, renderList } from "./list.js";
import { initEditor, openEditor } from "./editor.js";
import { initRunner, runBatch } from "./runner.js";
import { initSettings, openSettings, saveSettings } from "./settings.js";
import { initAbout, openAbout } from "./about.js";
import { initSshConnections, openSshConnections, reloadConnections } from "./ssh-connections.js";

const { invoke } = tauri.core;
const dialog = tauri.dialog;

function renderSettings(s) {
  const selected = s.selectedIds.length;
  $("run-selected-label").textContent = t("run.selected", { n: selected });
  $("btn-run-selected").disabled = s.running || selected === 0 || !s.outputDir;
  $("btn-run-all").disabled = s.running || s.profiles.length === 0 || !s.outputDir;
  $("output-dir").value = s.outputDir;
  $("btn-output-dir").disabled = s.running;
  $("btn-new").disabled = s.running;
}

function render(s) {
  renderList(openEditor);
  renderSettings(s);
}

function onProfilesChanged(profiles, removedId) {
  const ids = new Set(profiles.map((p) => p.id));
  setState({
    profiles,
    selectedIds: getState().selectedIds.filter((id) => id !== removedId && ids.has(id)),
  });
}

async function chooseOutputDir() {
  const dir = await dialog.open({ directory: true, multiple: false, defaultPath: getState().outputDir || undefined });
  if (typeof dir !== "string") return;
  setState({ outputDir: dir });
  saveSettings({ outputDir: dir }); // 다음에 앱을 켤 때도 이 경로로
}

function showLoadError(err) {
  const p = $("profile-empty");
  p.textContent = t("list.loadError", { err });
  p.hidden = false;
  p.classList.add("error");
}

/** 저장된 언어 — 없으면 OS 언어로 정해 저장한다 */
async function initLanguage() {
  const settings = await invoke("get_settings");
  const lang = settings.language ?? detectLang(navigator.language);
  if (!settings.language) {
    await invoke("save_settings", { settings: { ...settings, language: lang } }).catch(() => {});
  }
  setLang(lang);
  return { ...settings, language: lang };
}

/** 메뉴 이벤트 — 다른 팝업이 열려 있으면 겹치지 않게 무시한다 */
function onMenu(open) {
  return () => {
    if (document.querySelector("dialog[open]")) return;
    open();
  };
}

async function init() {
  const fallback = { language: detectLang(navigator.language), checkUpdatesOnStartup: true };
  const settings = await initLanguage().catch(() => {
    setLang(fallback.language);
    return fallback;
  });
  subscribe(render);
  bindList();
  initEditor(onProfilesChanged, (sshConnections) => setState({ sshConnections }));
  initSshConnections();
  initRunner();
  await initSettings(settings);
  tauri.event.listen("menu://settings", onMenu(openSettings));
  tauri.event.listen("menu://ssh-connections", onMenu(openSshConnections));
  tauri.event.listen("menu://about", onMenu(openAbout));
  initAbout(await invoke("get_version").catch(() => ""));
  $("btn-new").addEventListener("click", () => openEditor(null));
  $("btn-output-dir").addEventListener("click", chooseOutputDir);
  $("btn-run-selected").addEventListener("click", () => runBatch(getState().selectedIds));
  $("btn-run-all").addEventListener("click", () => runBatch(getState().profiles.map((p) => p.id)));

  // 마지막으로 고른 경로가 지금도 있으면 그 경로, 아니면 다운로드 폴더
  const saved = await invoke("get_startup_output_dir").catch(() => null);
  const outputDir = saved || (await tauri.path.downloadDir().catch(() => ""));
  try {
    setState({ profiles: await invoke("list_profiles"), outputDir });
    await reloadConnections();
  } catch (err) {
    setState({ outputDir });
    showLoadError(err);
  }
}

init();
