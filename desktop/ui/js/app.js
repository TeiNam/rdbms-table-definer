// Table Definer 진입점 — 목록·저장 설정을 그리고 팝업 모듈을 연결한다.

import { $, getState, setState, subscribe, tauri } from "./state.js";
import { bindList, renderList } from "./list.js";
import { initEditor, openEditor } from "./editor.js";
import { initRunner, runBatch } from "./runner.js";

const { invoke } = tauri.core;
const dialog = tauri.dialog;

function renderSettings(s) {
  const selected = s.selectedIds.length;
  $("run-selected-label").textContent = `선택 ${selected}개 생성`;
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
  if (typeof dir === "string") setState({ outputDir: dir });
}

function showLoadError(err) {
  const p = $("profile-empty");
  p.textContent = `프로필을 불러오지 못했습니다: ${err}`;
  p.hidden = false;
  p.classList.add("error");
}

async function init() {
  subscribe(render);
  bindList();
  initEditor(onProfilesChanged);
  initRunner();
  $("btn-new").addEventListener("click", () => openEditor(null));
  $("btn-output-dir").addEventListener("click", chooseOutputDir);
  $("btn-run-selected").addEventListener("click", () => runBatch(getState().selectedIds));
  $("btn-run-all").addEventListener("click", () => runBatch(getState().profiles.map((p) => p.id)));

  const outputDir = await tauri.path.downloadDir().catch(() => "");
  try {
    setState({ profiles: await invoke("list_profiles"), outputDir });
  } catch (err) {
    setState({ outputDir });
    showLoadError(err);
  }
}

init();
