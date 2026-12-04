// 추가·편집 팝업 — 바깥 클릭으로 닫히지 않고(dialog 기본), 변경이 있으면 닫기 전에 확인한다.

import { $, DEFAULT_PORT, getState, tauri } from "./state.js";

const { invoke } = tauri.core;
const dialog = tauri.dialog;

const MAX_TAG_LEN = 32; // Rust profile::MAX_TAG_LEN 과 같다
const VERIFY_MODES = new Set(["verify-ca", "verify-full"]);
// Rust profile::SSH_VERIFY_FULL_MSG 와 같은 문구
const SSH_VERIFY_FULL_MSG = "SSH 터널에서는 호스트 이름 검증(verify-full)을 쓸 수 없습니다. verify-ca를 쓰세요.";
const SECRET_LABEL = { keyFile: "키 암호 (있으면)", password: "SSH 비밀번호" };
const TAB_COPY = {
  mysql: { target: "대상 DB", targetHelp: "쉼표 구분, 비우면 시스템 DB 제외 전체" },
  postgres: { target: "대상 스키마", targetHelp: "쉼표 구분, 비우면 시스템 스키마 제외 전체" },
};

const box = $("editor-dialog");
const form = $("profile-form");

// 팝업 안 상태 (불변 객체 교체)
let ed = Object.freeze({ editingId: null, dbTab: "mysql", tags: [], clearPassword: false, snapshot: "" });
let onChanged = () => {};

function setEd(patch) {
  ed = Object.freeze({ ...ed, ...patch });
  renderEditor();
}

// ───────────── 렌더링 ─────────────

function renderTabs() {
  for (const tab of box.querySelectorAll('[role="tab"]')) {
    const selected = tab.dataset.db === ed.dbTab;
    tab.setAttribute("aria-selected", String(selected));
    tab.tabIndex = selected ? 0 : -1;
    if (selected) form.setAttribute("aria-labelledby", tab.id);
  }
  for (const node of form.querySelectorAll("[data-db]")) node.hidden = node.dataset.db !== ed.dbTab;
  $("f-port").placeholder = DEFAULT_PORT[ed.dbTab];
  $("f-target-label").textContent = TAB_COPY[ed.dbTab].target;
  $("f-target-help").textContent = TAB_COPY[ed.dbTab].targetHelp;
}

function renderTags() {
  const chips = ed.tags.map((tag) => {
    const li = document.createElement("li");
    li.className = "chip";
    const text = document.createElement("span");
    text.textContent = tag;
    const remove = document.createElement("button");
    remove.type = "button";
    remove.className = "chip-remove";
    remove.setAttribute("aria-label", `태그 ${tag} 삭제`);
    remove.textContent = "×";
    remove.addEventListener("click", () => {
      setEd({ tags: ed.tags.filter((t) => t !== tag) });
      $("f-tag-input").focus();
    });
    li.append(text, remove);
    return li;
  });
  $("tag-chips").replaceChildren(...chips);
}

function renderEditor() {
  const editing = ed.editingId !== null;
  $("editor-title").textContent = editing ? "프로필 편집" : "새 프로필";
  $("btn-delete").hidden = !editing;
  $("btn-clear-password").hidden = !editing;
  $("btn-clear-password").setAttribute("aria-pressed", String(ed.clearPassword));
  $("f-password-help").textContent = ed.clearPassword
    ? "저장하면 비밀번호가 빈 값으로 바뀝니다."
    : editing
      ? "비워 두면 저장된 비밀번호를 유지합니다."
      : "키체인에 저장됩니다.";
  renderTabs();
  renderTags();
  syncSshFields();
}

// ───────────── SSH 터널 ─────────────

const sshOn = () => $("f-ssh-enabled").checked;
const sshAuth = () => form.querySelector('input[name="sshAuth"]:checked').value;
const sshFixedPort = () => form.querySelector('input[name="sshLocalPort"]:checked').value === "fixed";

function syncSshFields() {
  const on = sshOn();
  const auth = sshAuth();
  $("ssh-fields").hidden = !on;
  $("ssh-key-field").hidden = auth !== "keyFile";
  $("ssh-secret-field").hidden = auth === "agent";
  $("f-ssh-secret-label").textContent = SECRET_LABEL[auth] ?? "";
  $("f-ssh-secret-help").textContent = ed.editingId
    ? "비워 두면 저장된 값을 유지합니다. 키체인에 저장됩니다."
    : "키체인에 저장됩니다.";
  $("f-ssh-local-port").disabled = !sshFixedPort();
  // 터널은 127.0.0.1 로 접속하므로 인증서 호스트 이름 검증(verify-full)은 항상 실패한다
  const fullOption = $("f-sslmode").querySelector('option[value="verify-full"]');
  fullOption.disabled = on;
  const note = $("f-sslmode-note");
  if (on && $("f-sslmode").value === "verify-full") {
    $("f-sslmode").value = "verify-ca";
    note.textContent = SSH_VERIFY_FULL_MSG;
    syncSslFields();
  }
  note.hidden = !on || !note.textContent;
  if (!on) note.textContent = "";
}

async function chooseKeyFile() {
  const file = await dialog.open({ multiple: false });
  if (typeof file === "string") $("f-ssh-key").value = file;
}

// ───────────── 검증 ─────────────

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
    ed.dbTab !== "postgres" || v.trim() ? "" : "PostgreSQL 은 Database 를 입력해야 합니다",
  "f-ssh-host": (v) => {
    if (!sshOn()) return "";
    if (!v.trim()) return "SSH 호스트를 입력하세요";
    return v.trim().startsWith("-") ? "SSH 호스트는 '-' 로 시작할 수 없습니다" : "";
  },
  "f-ssh-port": (v) => (sshOn() ? portError(v, "SSH 포트") : ""),
  "f-ssh-user": (v) => (sshOn() && v.trim().startsWith("-") ? "SSH 사용자는 '-' 로 시작할 수 없습니다" : ""),
  "f-ssh-key": (v) => (sshOn() && sshAuth() === "keyFile" && !v ? "SSH 키 파일을 선택하세요" : ""),
  "f-ssh-local-port": (v) => {
    if (!sshOn() || !sshFixedPort()) return "";
    return v.trim() ? portError(v, "로컬 포트") : "고정 로컬 포트를 입력하세요";
  },
};

function portError(v, label) {
  if (!v.trim()) return "";
  const n = Number(v);
  return Number.isInteger(n) && n >= 1 && n <= 65535 ? "" : `${label}는 1~65535 사이의 숫자여야 합니다`;
}

function validateField(id) {
  const input = $(id);
  const message = RULES[id](input.value);
  $(`${id}-error`).textContent = message;
  input.setAttribute("aria-invalid", String(Boolean(message)));
  return message ? { id, message } : null;
}

function clearErrors() {
  for (const id of [...Object.keys(RULES), "f-tag"]) {
    $(`${id}-error`).textContent = "";
    if (id !== "f-tag") {
      $(id).removeAttribute("aria-invalid");
      delete $(id).dataset.dirty;
    }
  }
  showErrorSummary([]);
}

function showErrorSummary(errors) {
  const summary = $("error-summary");
  if (errors.length === 0) {
    summary.hidden = true;
    summary.replaceChildren();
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
  summary.replaceChildren(title, list);
  summary.hidden = false;
  summary.focus();
}

// ───────────── 태그 ─────────────

/** 입력칸 값을 태그로 추가(쉼표로 여러 개 가능). 너무 긴 조각은 입력칸에 남기고 false */
function commitTagInput() {
  const input = $("f-tag-input");
  const pieces = input.value.split(",").map((t) => t.trim()).filter(Boolean);
  const tooLong = pieces.filter((t) => [...t].length > MAX_TAG_LEN);
  const accepted = pieces
    .filter((t) => [...t].length <= MAX_TAG_LEN)
    .reduce((tags, t) => (tags.some((x) => x.toLowerCase() === t.toLowerCase()) ? tags : [...tags, t]), ed.tags);
  input.value = tooLong.join(", ");
  $("f-tag-error").textContent = tooLong.length > 0 ? `태그는 ${MAX_TAG_LEN}자 이하여야 합니다` : "";
  if (accepted !== ed.tags) setEd({ tags: accepted });
  return tooLong.length === 0;
}

function onTagKey(event) {
  // 한글 등 IME 조합 중의 Enter·쉼표는 조합 확정용이다 — 여기서 태그를 만들면 마지막 음절이 따로 남는다
  if (event.isComposing || event.keyCode === 229) return;
  const input = event.currentTarget;
  if (event.key === "Enter" || event.key === ",") {
    event.preventDefault();
    commitTagInput();
  } else if (event.key === "Backspace" && input.value === "" && ed.tags.length > 0) {
    setEd({ tags: ed.tags.slice(0, -1) });
  }
}

// ───────────── 폼 값 ─────────────

function readForm() {
  const f = form.elements;
  const port = f.port.value.trim();
  const isPg = ed.dbTab === "postgres";
  return {
    id: ed.editingId ?? "",
    name: f.name.value.trim(),
    dbType: ed.dbTab,
    environment: f.environment.value || null,
    endpoint: f.endpoint.value.trim(),
    port: port ? Number(port) : null,
    user: f.user.value.trim(),
    database: isPg ? f.database.value.trim() : null,
    targetDb: f.targetDb.value.trim(),
    exceptTables: f.exceptTables.value.trim(),
    sslMode: f.sslMode.value || null,
    sslCa: f.sslCa.value || null,
    skipDefiner: !isPg && f.skipDefiner.checked, // MySQL 전용
    tags: ed.tags,
    ssh: sshOn() ? readSsh() : null,
  };
}

function readSsh() {
  const port = $("f-ssh-port").value.trim();
  const local = $("f-ssh-local-port").value.trim();
  const auth = sshAuth();
  return {
    host: $("f-ssh-host").value.trim(),
    port: port ? Number(port) : null,
    user: $("f-ssh-user").value.trim() || null,
    auth,
    keyFile: auth === "keyFile" ? $("f-ssh-key").value || null : null,
    localPort: sshFixedPort() && local ? Number(local) : null,
  };
}

function snapshot() {
  return JSON.stringify({
    form: readForm(),
    pw: form.elements.password.value,
    sshPw: $("f-ssh-secret").value,
    clear: ed.clearPassword,
    pending: $("f-tag-input").value,
  });
}

function syncSslFields() {
  const verify = VERIFY_MODES.has($("f-sslmode").value);
  $("btn-sslca").disabled = !verify;
  if (!verify) $("f-sslca").value = "";
}

function fillSsh(t) {
  $("f-ssh-enabled").checked = Boolean(t);
  if (!t) return;
  $("f-ssh-host").value = t.host;
  $("f-ssh-port").value = t.port ?? "";
  $("f-ssh-user").value = t.user ?? "";
  form.querySelector(`input[name="sshAuth"][value="${t.auth}"]`).checked = true;
  $("f-ssh-key").value = t.keyFile ?? "";
  form.querySelector(`input[name="sshLocalPort"][value="${t.localPort ? "fixed" : "auto"}"]`).checked = true;
  $("f-ssh-local-port").value = t.localPort ?? "";
}

function fillForm(p) {
  form.reset();
  $("f-tag-input").value = "";
  $("f-sslmode-note").textContent = "";
  clearErrors();
  if (p) {
    const f = form.elements;
    f.name.value = p.name;
    f.environment.value = p.environment ?? "";
    f.endpoint.value = p.endpoint;
    f.port.value = p.port ?? "";
    f.user.value = p.user;
    f.database.value = p.database ?? "";
    f.targetDb.value = p.targetDb;
    f.exceptTables.value = p.exceptTables;
    f.sslMode.value = p.sslMode ?? "";
    f.sslCa.value = p.sslCa ?? "";
    f.skipDefiner.checked = p.skipDefiner;
    fillSsh(p.ssh);
  }
  syncSslFields();
}

// ───────────── 열기·닫기 ─────────────

export function openEditor(id) {
  const p = getState().profiles.find((x) => x.id === id) ?? null;
  fillForm(p);
  setEd({ editingId: p?.id ?? null, dbTab: p?.dbType ?? "mysql", tags: p?.tags ?? [], clearPassword: false });
  setEd({ snapshot: snapshot() });
  box.showModal();
  $("f-name").focus();
}

async function requestClose() {
  if (snapshot() !== ed.snapshot) {
    const ok = await dialog.ask("저장하지 않은 변경이 있습니다. 닫을까요?", {
      title: "편집 닫기",
      kind: "warning",
      okLabel: "닫기",
      cancelLabel: "계속 편집",
    });
    if (!ok) return;
  }
  form.elements.password.value = "";
  $("f-ssh-secret").value = "";
  box.close();
}

async function save(event) {
  event.preventDefault();
  const tagOk = commitTagInput();
  const errors = Object.keys(RULES).map(validateField).filter(Boolean);
  if (!tagOk) errors.push({ id: "f-tag-input", message: $("f-tag-error").textContent });
  if (errors.length > 0) {
    showErrorSummary(errors);
    return;
  }
  const f = form.elements;
  const password = ed.clearPassword
    ? { kind: "set", value: "" }
    : f.password.value
      ? { kind: "set", value: f.password.value }
      : { kind: "keep" };
  try {
    const sshSecret = $("f-ssh-secret").value;
    const sshPassword = sshSecret ? { kind: "set", value: sshSecret } : { kind: "keep" };
    await invoke("save_profile", { profile: readForm(), password, sshPassword });
    f.password.value = ""; // 비밀번호는 화면에 남기지 않는다
    $("f-ssh-secret").value = "";
    box.close();
    onChanged(await invoke("list_profiles"));
  } catch (err) {
    showErrorSummary([{ message: String(err) }]);
  }
}

async function remove() {
  const p = getState().profiles.find((x) => x.id === ed.editingId);
  if (!p) return;
  const ok = await dialog.ask(`"${p.name}" 프로필을 삭제할까요?\n키체인에 저장된 비밀번호도 함께 삭제됩니다.`, {
    title: "프로필 삭제",
    kind: "warning",
    okLabel: "삭제",
    cancelLabel: "취소",
  });
  if (!ok) return;
  try {
    await invoke("delete_profile", { id: p.id });
    box.close();
    onChanged(await invoke("list_profiles"), p.id);
  } catch (err) {
    showErrorSummary([{ message: String(err) }]);
  }
}

function selectDbTab(db) {
  $("f-database-error").textContent = "";
  $("f-database").removeAttribute("aria-invalid");
  setEd({ dbTab: db });
}

function onTabKey(event) {
  const tabs = [...box.querySelectorAll('[role="tab"]')];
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

async function chooseCaFile() {
  const file = await dialog.open({ multiple: false, filters: [{ name: "PEM 인증서", extensions: ["pem", "crt", "cer"] }] });
  if (typeof file === "string") $("f-sslca").value = file;
}

export function initEditor(changed) {
  onChanged = changed;
  form.addEventListener("submit", save);
  box.addEventListener("cancel", (e) => {
    e.preventDefault(); // Esc 는 "취소" 버튼과 같게 — 변경이 있으면 확인
    requestClose();
  });
  $("btn-cancel").addEventListener("click", requestClose);
  $("btn-delete").addEventListener("click", remove);
  $("btn-clear-password").addEventListener("click", () => {
    form.elements.password.value = "";
    setEd({ clearPassword: !ed.clearPassword });
  });
  $("btn-sslca").addEventListener("click", chooseCaFile);
  $("f-sslmode").addEventListener("change", syncSslFields);
  $("f-ssh-enabled").addEventListener("change", syncSshFields);
  for (const r of form.querySelectorAll('input[name="sshAuth"], input[name="sshLocalPort"]')) {
    r.addEventListener("change", syncSshFields);
  }
  $("btn-ssh-key").addEventListener("click", chooseKeyFile);
  $("f-tag-input").addEventListener("keydown", onTagKey);
  for (const tab of box.querySelectorAll('[role="tab"]')) {
    tab.addEventListener("click", () => selectDbTab(tab.dataset.db));
    tab.addEventListener("keydown", onTabKey);
  }
  for (const id of Object.keys(RULES)) {
    const input = $(id);
    // 손대지 않은 필드는 blur 로 검증하지 않는다 — 에러 줄이 생기며 레이아웃이 밀려 클릭이 빗나가는 것을 막는다
    input.addEventListener("input", () => (input.dataset.dirty = "true"));
    input.addEventListener("blur", () => {
      if (input.dataset.dirty || input.getAttribute("aria-invalid") === "true") validateField(id);
    });
  }
  renderEditor();
}
