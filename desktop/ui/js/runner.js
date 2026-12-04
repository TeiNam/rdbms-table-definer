// 실행 로그 팝업 — 생성할 때만 뜨고, 실행 중에는 닫을 수 없으며, 끝나도 사람이 "닫기"를 눌러야 닫힌다.

import { $, getState, orderForRun, setState, tauri } from "./state.js";

const { invoke, Channel } = tauri.core;

// CLI 가 stdin EOF 로 넘기는 프롬프트 문구 — 줄바꿈 없이 다음 로그 줄 앞에 붙어 나온다
const CLI_PROMPTS = [
  "DB(Seperator , or Space(All)) : ",
  "Exception Tables(Seperator , or Space(none) / Use wildcard) : ",
];

const box = $("log-dialog");
const logBody = $("log-body");
let stickToBottom = true;
let progress = Object.freeze({ total: 0, done: 0, failed: 0, finished: false });

function setProgress(patch) {
  progress = Object.freeze({ ...progress, ...patch });
  const p = progress;
  $("progress").textContent = p.finished
    ? `완료 — 성공 ${p.done - p.failed}, 실패 ${p.failed}`
    : `${p.done}/${p.total} 완료 · 실패 ${p.failed}`;
  $("progress").dataset.state = p.finished ? (p.failed > 0 ? "fail" : "ok") : "running";
}

function stripPrompts(text) {
  return CLI_PROMPTS.reduce((t, prompt) => t.split(prompt).join(""), text);
}

function lineClass(text, stream) {
  if (/\bERROR\b/.test(text)) return "error";
  if (/\bWARN\b/.test(text)) return "warn";
  return stream === "stderr" ? "stderr" : "";
}

function appendLog(text, cls = "") {
  const div = document.createElement("div");
  div.className = `log-line ${cls}`.trim();
  div.textContent = text;
  logBody.append(div);
  if (stickToBottom) logBody.scrollTop = logBody.scrollHeight;
}

function handleEvent(ev, names) {
  switch (ev.event) {
    case "started":
      appendLog(`▶ ${ev.name}`, "section");
      break;
    case "line": {
      const text = stripPrompts(ev.text);
      if (text) appendLog(text, lineClass(text, ev.stream));
      break;
    }
    case "finished": {
      const name = names.get(ev.profileId) ?? ev.profileId;
      const ok = ev.exitCode === 0;
      const detail = ev.error ?? `exit ${ev.exitCode}`;
      appendLog(`${ok ? "✓" : "✗"} ${name} ${ok ? "완료" : "실패"} (${detail})`, ok ? "done-ok" : "done-fail");
      setProgress({ done: progress.done + 1, failed: progress.failed + (ok ? 0 : 1) });
      break;
    }
    case "batchDone":
      appendLog(`— 전체 ${ev.ok + ev.failed}개 중 성공 ${ev.ok}, 실패 ${ev.failed}`, "section");
      break;
  }
}

function setRunning(running) {
  setState({ running });
  $("btn-log-close").disabled = running;
  $("log-hint").textContent = running ? "실행이 끝나면 닫을 수 있습니다." : "확인했으면 닫으세요.";
}

export async function runBatch(ids) {
  const { profiles, outputDir, running } = getState();
  if (ids.length === 0 || running) return;
  const profileIds = orderForRun(profiles, ids);
  const names = new Map(profiles.map((p) => [p.id, p.name]));
  const channel = new Channel();
  channel.onmessage = (ev) => handleEvent(ev, names);

  logBody.replaceChildren();
  stickToBottom = true;
  setProgress({ total: profileIds.length, done: 0, failed: 0, finished: false });
  setRunning(true);
  box.showModal();
  try {
    await invoke("run_batch", {
      profileIds,
      outputFormat: document.querySelector('input[name="outputFormat"]:checked').value,
      outputDir,
      strict: $("strict").checked,
      onEvent: channel,
    });
  } catch (err) {
    appendLog(`✗ 실행하지 못했습니다: ${err}`, "done-fail");
  } finally {
    setProgress({ finished: true });
    setRunning(false);
    $("btn-log-close").focus();
  }
}

export function initRunner() {
  logBody.addEventListener("scroll", () => {
    stickToBottom = logBody.scrollHeight - logBody.scrollTop - logBody.clientHeight < 8;
  });
  box.addEventListener("cancel", (e) => {
    if (getState().running) e.preventDefault(); // 실행 중 Esc 무시
  });
  box.addEventListener("close", () => {
    // WebView 가 cancel 방지를 무시하고 닫아 버린 경우 — 실행 중이면 다시 연다
    if (getState().running) box.showModal();
  });
  $("btn-log-close").addEventListener("click", () => {
    if (!getState().running) box.close();
  });
}
