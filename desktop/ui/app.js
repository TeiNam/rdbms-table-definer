// td-export 데스크톱 화면 — 상태는 불변 객체 하나로 두고 setState 로만 갱신한다.
// 동적 값은 모두 textContent / value 로 넣는다 (innerHTML 금지).

const { invoke, Channel } = window.__TAURI__.core;
const dialog = window.__TAURI__.dialog;
const { downloadDir } = window.__TAURI__.path;

const DEFAULT_PORT = { mysql: "3306", postgres: "5432" };
const VERIFY_MODES = new Set(["verify-ca", "verify-full"]);
// CLI 가 stdin EOF 로 넘기는 프롬프트 문구 — 줄바꿈 없이 다음 로그 줄 앞에 붙어 나온다
const CLI_PROMPTS = [
  "DB(Seperator , or Space(All)) : ",
  "Exception Tables(Seperator , or Space(none) / Use wildcard) : ",
];

const $ = (id) => document.getElementById(id);

let state = Object.freeze({
  profiles: [],
  selectedIds: [],
  editingId: null, // null = 새 프로필
  dbTab: "mysql", // 편집 폼의 DB 종류 탭
  clearPassword: false,
  outputDir: "",
  running: false,
  progress: null, // { total, done, failed }
});

function setState(patch) {
  state = Object.freeze({ ...state, ...patch });
  render();
}

// ───────────── 렌더링 ─────────────

function profileMeta(p) {
  const kind = p.dbType === "postgres" ? "PG" : "MySQL";
  const port = p.port ?? DEFAULT_PORT[p.dbType];
  const db = p.dbType === "postgres" && p.database ? `/${p.database}` : "";
  return `${kind} · ${p.endpoint}:${port}${db}`;
}

function renderList() {
  const list = $("profile-list");
  list.replaceChildren(
    ...state.profiles.map((p) => {
      const li = document.createElement("li");
      li.className = "profile-item";
      li.setAttribute("aria-current", String(p.id === state.editingId));

      const check = document.createElement("input");
      check.type = "checkbox";
      check.checked = state.selectedIds.includes(p.id);
      check.disabled = state.running;
      check.setAttribute("aria-label", `${p.name} 실행 대상으로 선택`);
      check.addEventListener("change", () => toggleSelected(p.id, check.checked));

      const open = document.createElement("button");
      open.type = "button";
      open.className = "profile-open";
      open.setAttribute("aria-label", `${p.name} 편집`);
      const name = document.createElement("span");
      name.className = "profile-name";
      name.textContent = p.name;
      const meta = document.createElement("span");
      meta.className = "profile-meta";
      meta.textContent = profileMeta(p);
      open.append(name, meta);
      open.addEventListener("click", () => editProfile(p.id));

      li.append(check, open);
      return li;
    }),
  );

  const total = state.profiles.length;
  const selected = state.selectedIds.length;
  $("profile-count").textContent = String(total);
  $("profile-empty").hidden = total > 0;
  const all = $("select-all");
  all.checked = total > 0 && selected === total;
  all.indeterminate = selected > 0 && selected < total;
  all.disabled = total === 0 || state.running;
}

function renderRunControls() {
  const selected = state.selectedIds.length;
  $("run-selected-label").textContent = `선택 ${selected}개 생성`;
  $("btn-run-selected").disabled = state.running || selected === 0 || !state.outputDir;
  $("btn-run-all").disabled = state.running || state.profiles.length === 0 || !state.outputDir;
  for (const id of ["btn-run-selected", "btn-run-all"]) {
    $(id).setAttribute("aria-busy", String(state.running));
  }
  $("output-dir").value = state.outputDir;
  $("btn-output-dir").disabled = state.running;
  $("btn-save").disabled = state.running;
  $("btn-delete").disabled = state.running;
  $("btn-new").disabled = state.running;

  const p = state.progress;
  $("progress").textContent = p ? `${p.done}/${p.total} 완료 · 실패 ${p.failed}` : "";
}

function renderEditorChrome() {
  const editing = state.editingId !== null;
  $("editor-title").textContent = editing ? "프로필 편집" : "새 프로필";
  $("btn-delete").hidden = !editing;
  $("btn-clear-password").hidden = !editing;
  $("btn-clear-password").setAttribute("aria-pressed", String(state.clearPassword));
  $("f-password-help").textContent = state.clearPassword
    ? "저장하면 비밀번호가 빈 값으로 바뀝니다."
    : editing
      ? "비워 두면 저장된 비밀번호를 유지합니다."
      : "키체인에 저장됩니다.";
}

function render() {
  renderDbTab();
  renderList();
  renderRunControls();
  renderEditorChrome();
}

// ───────────── 폼 ─────────────

const form = $("profile-form");

// DB 종류별로 다른 입력 — 라벨·도움말·placeholder
const TAB_COPY = {
  mysql: { target: "대상 DB", targetHelp: "쉼표 구분, 비우면 시스템 DB 제외 전체" },
  postgres: { target: "대상 스키마", targetHelp: "쉼표 구분, 비우면 시스템 스키마 제외 전체" },
};

function dbType() {
  return state.dbTab;
}

function renderDbTab() {
  const db = state.dbTab;
  for (const tab of document.querySelectorAll('[role="tab"]')) {
    const selected = tab.dataset.db === db;
    tab.setAttribute("aria-selected", String(selected));
    tab.tabIndex = selected ? 0 : -1;
    if (selected) form.setAttribute("aria-labelledby", tab.id);
  }
  for (const el of form.querySelectorAll("[data-db]")) el.hidden = el.dataset.db !== db;
  $("f-port").placeholder = DEFAULT_PORT[db];
  $("f-target-label").textContent = TAB_COPY[db].target;
  $("f-target-help").textContent = TAB_COPY[db].targetHelp;
}

function selectDbTab(db) {
  // 숨겨지는 필드의 에러가 남지 않게
  $("f-database-error").textContent = "";
  $("f-database").removeAttribute("aria-invalid");
  setState({ dbTab: db });
}

// 탭 키보드 조작 — 좌우 화살표·Home·End 로 이동하며 바로 선택
function onTabKey(event) {
  const tabs = [...document.querySelectorAll('[role="tab"]')];
  const i = tabs.indexOf(event.currentTarget);
  const next = {
    ArrowRight: tabs[(i + 1) % tabs.length],
    ArrowLeft: tabs[(i - 1 + tabs.length) % tabs.length],
    Home: tabs[0],
    End: tabs[tabs.length - 1],
  }[event.key];
  if (!next) return;
  event.preventDefault();
  selectDbTab(next.dataset.db);
  next.focus();
}

function syncSslFields() {
  const verify = VERIFY_MODES.has($("f-sslmode").value);
  $("btn-sslca").disabled = !verify;
  if (!verify) $("f-sslca").value = "";
}

function fillForm(p) {
  form.reset();
  clearErrors();
  if (p) {
    form.elements.name.value = p.name;
    form.elements.endpoint.value = p.endpoint;
    form.elements.port.value = p.port ?? "";
    form.elements.user.value = p.user;
    form.elements.database.value = p.database ?? "";
    form.elements.targetDb.value = p.targetDb;
    form.elements.exceptTables.value = p.exceptTables;
    form.elements.sslMode.value = p.sslMode ?? "";
    form.elements.sslCa.value = p.sslCa ?? "";
    form.elements.skipDefiner.checked = p.skipDefiner;
  }
  setState({ dbTab: p?.dbType ?? "mysql" });
  syncSslFields();
}

// 필드별 검증 규칙 — Rust 쪽 Profile::validate 와 같은 규칙 (중복 이름은 저장 시 Rust 가 판단)
const RULES = {
  "f-name": (v) => (v.trim() ? "" : "이름을 입력하세요"),
  "f-endpoint": (v) => (v.trim() ? "" : "Endpoint 를 입력하세요"),
  "f-user": (v) => (v.trim() ? "" : "User 를 입력하세요"),
  "f-port": (v) => {
    if (!v.trim()) return "";
    const n = Number(v);
    return Number.isInteger(n) && n >= 1 && n <= 65535 ? "" : "Port 는 1~65535 사이의 숫자여야 합니다";
  },
  "f-database": (v) =>
    dbType() !== "postgres" || v.trim() ? "" : "PostgreSQL 은 Database 를 입력해야 합니다",
};

function validateField(id) {
  const input = $(id);
  const message = RULES[id](input.value);
  $(`${id}-error`).textContent = message;
  input.setAttribute("aria-invalid", String(Boolean(message)));
  return message ? { id, message } : null;
}

function clearErrors() {
  for (const id of Object.keys(RULES)) {
    $(`${id}-error`).textContent = "";
    $(id).removeAttribute("aria-invalid");
    delete $(id).dataset.dirty;
  }
  showErrorSummary([]);
}

function showErrorSummary(errors) {
  const box = $("error-summary");
  if (errors.length === 0) {
    box.hidden = true;
    box.replaceChildren();
    return;
  }
  const title = document.createElement("strong");
  title.textContent = "저장하지 못했습니다";
  const list = document.createElement("ul");
  for (const err of errors) {
    const li = document.createElement("li");
    if (err.id) {
      const a = document.createElement("a");
      a.href = `#${err.id}`;
      a.textContent = err.message;
      a.addEventListener("click", (e) => {
        e.preventDefault();
        $(err.id).focus();
      });
      li.append(a);
    } else {
      li.textContent = err.message;
    }
    list.append(li);
  }
  box.replaceChildren(title, list);
  box.hidden = false;
  box.focus();
}

function readForm() {
  const f = form.elements;
  const port = f.port.value.trim();
  return {
    id: state.editingId ?? "",
    name: f.name.value.trim(),
    dbType: dbType(),
    endpoint: f.endpoint.value.trim(),
    port: port ? Number(port) : null,
    user: f.user.value.trim(),
    database: dbType() === "postgres" ? f.database.value.trim() : null,
    targetDb: f.targetDb.value.trim(),
    exceptTables: f.exceptTables.value.trim(),
    sslMode: f.sslMode.value || null,
    sslCa: f.sslCa.value || null,
    skipDefiner: dbType() === "mysql" && f.skipDefiner.checked, // MySQL 전용
  };
}

function passwordUpdate() {
  const value = form.elements.password.value;
  if (state.clearPassword) return { kind: "set", value: "" };
  return value ? { kind: "set", value } : { kind: "keep" };
}

async function saveProfile(event) {
  event.preventDefault();
  const errors = Object.keys(RULES).map(validateField).filter(Boolean);
  if (errors.length > 0) {
    showErrorSummary(errors);
    return;
  }
  try {
    const saved = await invoke("save_profile", { profile: readForm(), password: passwordUpdate() });
    form.elements.password.value = ""; // 비밀번호는 화면 상태에 남기지 않는다
    const profiles = await invoke("list_profiles");
    showErrorSummary([]);
    setState({ profiles, editingId: saved.id, clearPassword: false });
  } catch (err) {
    showErrorSummary([{ message: String(err) }]);
  }
}

function editProfile(id) {
  const p = state.profiles.find((x) => x.id === id);
  fillForm(p);
  setState({ editingId: p ? id : null, clearPassword: false });
  $("f-name").focus();
}

async function deleteProfile() {
  const p = state.profiles.find((x) => x.id === state.editingId);
  if (!p) return;
  const ok = await dialog.ask(
    `"${p.name}" 프로필을 삭제할까요?\n키체인에 저장된 비밀번호도 함께 삭제됩니다.`,
    { title: "프로필 삭제", kind: "warning", okLabel: "삭제", cancelLabel: "취소" },
  );
  if (!ok) return;
  try {
    await invoke("delete_profile", { id: p.id });
    const profiles = await invoke("list_profiles");
    fillForm(null);
    setState({
      profiles,
      editingId: null,
      selectedIds: state.selectedIds.filter((x) => x !== p.id),
    });
  } catch (err) {
    showErrorSummary([{ message: String(err) }]);
  }
}

// ───────────── 선택 · 실행 ─────────────

function toggleSelected(id, checked) {
  const rest = state.selectedIds.filter((x) => x !== id);
  setState({ selectedIds: checked ? [...rest, id] : rest });
}

function toggleAll(checked) {
  setState({ selectedIds: checked ? state.profiles.map((p) => p.id) : [] });
}

const logBody = $("log-body");
let stickToBottom = true;

logBody.addEventListener("scroll", () => {
  stickToBottom = logBody.scrollHeight - logBody.scrollTop - logBody.clientHeight < 8;
});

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
      const p = state.progress;
      setState({ progress: { ...p, done: p.done + 1, failed: p.failed + (ok ? 0 : 1) } });
      break;
    }
    case "batchDone":
      appendLog(`— 전체 ${ev.ok + ev.failed}개 중 성공 ${ev.ok}, 실패 ${ev.failed}`, "section");
      break;
  }
}

async function runBatch(profileIds) {
  if (profileIds.length === 0 || state.running) return;
  const names = new Map(state.profiles.map((p) => [p.id, p.name]));
  const channel = new Channel();
  channel.onmessage = (ev) => handleEvent(ev, names);
  logBody.replaceChildren();
  stickToBottom = true;
  setState({ running: true, progress: { total: profileIds.length, done: 0, failed: 0 } });
  try {
    await invoke("run_batch", {
      profileIds,
      outputFormat: document.querySelector('input[name="outputFormat"]:checked').value,
      outputDir: state.outputDir,
      strict: $("strict").checked,
      onEvent: channel,
    });
  } catch (err) {
    appendLog(`✗ 실행하지 못했습니다: ${err}`, "done-fail");
  } finally {
    setState({ running: false });
  }
}

async function chooseOutputDir() {
  const dir = await dialog.open({ directory: true, multiple: false, defaultPath: state.outputDir || undefined });
  if (typeof dir === "string") setState({ outputDir: dir });
}

async function chooseCaFile() {
  const file = await dialog.open({
    multiple: false,
    filters: [{ name: "PEM 인증서", extensions: ["pem", "crt", "cer"] }],
  });
  if (typeof file === "string") $("f-sslca").value = file;
}

// ───────────── 시작 ─────────────

function bind() {
  form.addEventListener("submit", saveProfile);
  for (const id of Object.keys(RULES)) {
    const input = $(id);
    // 손대지 않은 필드는 blur 로 검증하지 않는다 — 에러 줄이 생기며 레이아웃이 밀려 클릭이 빗나가는 것을 막는다
    input.addEventListener("input", () => (input.dataset.dirty = "true"));
    input.addEventListener("blur", () => {
      if (input.dataset.dirty || input.getAttribute("aria-invalid") === "true") validateField(id);
    });
  }
  for (const tab of document.querySelectorAll('[role="tab"]')) {
    tab.addEventListener("click", () => selectDbTab(tab.dataset.db));
    tab.addEventListener("keydown", onTabKey);
  }
  $("f-sslmode").addEventListener("change", syncSslFields);
  $("btn-sslca").addEventListener("click", chooseCaFile);
  $("btn-new").addEventListener("click", () => editProfile(null));
  $("btn-delete").addEventListener("click", deleteProfile);
  $("btn-clear-password").addEventListener("click", () => {
    form.elements.password.value = "";
    setState({ clearPassword: !state.clearPassword });
  });
  $("select-all").addEventListener("change", (e) => toggleAll(e.target.checked));
  $("btn-output-dir").addEventListener("click", chooseOutputDir);
  $("btn-run-selected").addEventListener("click", () =>
    // 목록 순서대로 실행
    runBatch(state.profiles.map((p) => p.id).filter((id) => state.selectedIds.includes(id))),
  );
  $("btn-run-all").addEventListener("click", () => runBatch(state.profiles.map((p) => p.id)));
}

async function init() {
  bind();
  fillForm(null);
  try {
    const [profiles, dir] = await Promise.all([invoke("list_profiles"), downloadDir().catch(() => "")]);
    setState({ profiles, outputDir: dir });
  } catch (err) {
    setState({ outputDir: await downloadDir().catch(() => "") });
    showErrorSummary([{ message: String(err) }]);
  }
}

init();
