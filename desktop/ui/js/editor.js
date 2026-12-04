// 추가·편집 팝업 — 바깥 클릭으로 닫히지 않고(dialog 기본), 변경이 있으면 닫기 전에 확인한다.

import { $, DEFAULT_PORT, getState, tauri } from "./state.js";
import { t } from "./i18n.js";

const { invoke } = tauri.core;
const dialog = tauri.dialog;

const MAX_TAG_LEN = 32; // Rust profile::MAX_TAG_LEN 과 같다
const VERIFY_MODES = new Set(["verify-ca", "verify-full"]);
const SECRET_LABEL = { keyFile: "editor.sshSecretKey", password: "editor.sshSecretPassword" };
const TAB_COPY = {
  mysql: { target: "editor.targetMysql", targetHelp: "editor.targetMysqlHelp" },
  postgres: { target: "editor.targetPg", targetHelp: "editor.targetPgHelp" },
};

const box = $("editor-dialog");
const form = $("profile-form");

// 팝업 안 상태 (불변 객체 교체)
let ed = Object.freeze({ editingId: null, dbTab: "mysql", tags: [], clearPassword: false, snapshot: "" });
let onChanged = () => {};
let onConnectionsChanged = () => {};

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
  $("f-target-label").textContent = t(TAB_COPY[ed.dbTab].target);
  $("f-target-help").textContent = t(TAB_COPY[ed.dbTab].targetHelp);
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
    remove.setAttribute("aria-label", t("editor.tagRemove", { tag }));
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
  $("editor-title").textContent = t(editing ? "editor.titleEdit" : "editor.titleNew");
  $("btn-delete").hidden = !editing;
  $("btn-clear-password").hidden = !editing;
  $("btn-clear-password").setAttribute("aria-pressed", String(ed.clearPassword));
  $("f-password-help").textContent = t(
    ed.clearPassword ? "editor.pwHelpClear" : editing ? "editor.pwHelpKeep" : "editor.pwHelpNew",
  );
  renderTabs();
  renderTags();
  syncSshFields();
}

// ───────────── SSH 터널 ─────────────

const sshOn = () => $("f-ssh-enabled").checked;
// 저장된 SSH 접속을 쓰는지 (Task 9 에서 화면 선택이 생긴다)
const sshSaved = () => sshOn() && form.querySelector('input[name="sshMode"]:checked')?.value === "saved";
const sshManual = () => sshOn() && !sshSaved();
const sshAuth = () => form.querySelector('input[name="sshAuth"]:checked').value;
const sshFixedPort = () => form.querySelector('input[name="sshLocalPort"]:checked').value === "fixed";

/** 저장된 SSH 접속 선택 목록 — 0개면 "저장된 접속"을 못 고르게 한다 */
function renderConnOptions() {
  const conns = getState().sshConnections ?? [];
  const select = $("f-ssh-conn");
  const keep = select.value;
  select.replaceChildren(
    ...conns.map((c) => {
      const o = document.createElement("option");
      o.value = c.id;
      o.textContent = `${c.name} — ${c.host}`;
      return o;
    }),
  );
  if (conns.some((c) => c.id === keep)) select.value = keep;
  $("ssh-mode-saved").disabled = conns.length === 0;
  $("ssh-no-saved").hidden = conns.length > 0 || !sshOn();
  if (conns.length === 0 && sshSaved()) form.querySelector('input[name="sshMode"][value="manual"]').checked = true;
}

function syncSshFields() {
  const on = sshOn();
  const auth = sshAuth();
  renderConnOptions();
  $("ssh-fields").hidden = !on;
  $("ssh-saved").hidden = !sshSaved();
  $("ssh-manual").hidden = !sshManual();
  $("ssh-key-field").hidden = auth !== "keyFile";
  $("ssh-secret-field").hidden = auth === "agent";
  $("f-ssh-secret-label").textContent = SECRET_LABEL[auth] ? t(SECRET_LABEL[auth]) : "";
  $("f-ssh-secret-help").textContent = t(ed.editingId ? "editor.sshSecretHelpKeep" : "editor.sshSecretHelpNew");
  $("f-ssh-local-port").disabled = !sshFixedPort();
  // 터널은 127.0.0.1 로 접속하므로 인증서 호스트 이름 검증(verify-full)은 항상 실패한다
  const fullOption = $("f-sslmode").querySelector('option[value="verify-full"]');
  fullOption.disabled = on;
  const note = $("f-sslmode-note");
  if (on && $("f-sslmode").value === "verify-full") {
    $("f-sslmode").value = "verify-ca";
    note.textContent = t("editor.sshVerifyFull");
    syncSslFields();
  }
  note.hidden = !on || !note.textContent;
  if (!on) note.textContent = "";
}

/** 직접 입력한 값을 저장된 SSH 접속으로 올리고, 이 프로필이 그 접속을 가리키게 바꾼다 */
async function saveAsConnection() {
  const nameInput = $("f-ssh-saveas-name");
  const okBtn = $("btn-ssh-saveas-ok");
  if (nameInput.hidden) {
    nameInput.hidden = false;
    okBtn.hidden = false;
    nameInput.value = "";
    nameInput.focus();
    return;
  }
  $("f-ssh-saveas-error").textContent = "";
  const errors = ["f-ssh-host", "f-ssh-port", "f-ssh-user", "f-ssh-key"].map(validateField).filter(Boolean);
  const name = nameInput.value.trim();
  if (!name) errors.push({ message: t("err.sshConnName") });
  if (errors.length) {
    $("f-ssh-saveas-error").textContent = errors.map((e) => e.message).join(" · ");
    return;
  }
  const manual = readSsh();
  const secret = $("f-ssh-secret").value;
  try {
    const conn = await invoke("save_ssh_connection", {
      connection: { id: "", name, host: manual.host, port: manual.port, user: manual.user, auth: manual.auth, keyFile: manual.keyFile },
      password: secret ? { kind: "set", value: secret } : { kind: "keep" },
      // 저장된 프로필이면 비밀번호 칸이 비어 있어도 그 프로필의 SSH 비밀값을 새 접속으로 옮긴다
      fromProfile: ed.editingId,
    });
    $("f-ssh-secret").value = "";
    onConnectionsChanged(await invoke("list_ssh_connections"));
    nameInput.hidden = true;
    okBtn.hidden = true;
    form.querySelector('input[name="sshMode"][value="saved"]').checked = true;
    syncSshFields();
    $("f-ssh-conn").value = conn.id;
  } catch (err) {
    $("f-ssh-saveas-error").textContent = String(err);
  }
}

async function chooseKeyFile() {
  const file = await dialog.open({ multiple: false });
  if (typeof file === "string") $("f-ssh-key").value = file;
}

// ───────────── 검증 ─────────────

const RULES = {
  "f-name": (v) => (v.trim() ? "" : t("err.name")),
  "f-endpoint": (v) => (v.trim() ? "" : t("err.endpoint")),
  "f-user": (v) => (v.trim() ? "" : t("err.user")),
  "f-port": (v) => portError(v, t("label.port")),
  "f-database": (v) => (ed.dbTab !== "postgres" || v.trim() ? "" : t("err.database")),
  "f-ssh-host": (v) => {
    if (!sshManual()) return "";
    if (!v.trim()) return t("err.sshHost");
    return v.trim().startsWith("-") ? t("err.sshHostDash") : "";
  },
  "f-ssh-port": (v) => (sshManual() ? portError(v, t("label.sshPort")) : ""),
  "f-ssh-user": (v) => (sshManual() && v.trim().startsWith("-") ? t("err.sshUserDash") : ""),
  "f-ssh-key": (v) => (sshManual() && sshAuth() === "keyFile" && !v ? t("err.sshKey") : ""),
  "f-ssh-conn": (v) => (sshSaved() && !v ? t("err.sshConn") : ""),
  "f-ssh-local-port": (v) => {
    if (!sshOn() || !sshFixedPort()) return "";
    return v.trim() ? portError(v, t("label.localPort")) : t("err.localPortRequired");
  },
};

function portError(v, label) {
  if (!v.trim()) return "";
  const n = Number(v);
  return Number.isInteger(n) && n >= 1 && n <= 65535 ? "" : t("err.port", { label });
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
  title.textContent = t("editor.saveFailed");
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
  $("f-tag-error").textContent = tooLong.length > 0 ? t("err.tagTooLong", { n: MAX_TAG_LEN }) : "";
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
    ssh: sshManual() ? readSsh() : null,
    sshLink: sshSaved() ? readLink() : null,
  };
}

function readLocalPort() {
  const local = $("f-ssh-local-port").value.trim();
  return sshFixedPort() && local ? Number(local) : null;
}

function readLink() {
  return { connectionId: $("f-ssh-conn").value, localPort: readLocalPort() };
}

function readSsh() {
  const port = $("f-ssh-port").value.trim();
  const auth = sshAuth();
  return {
    host: $("f-ssh-host").value.trim(),
    port: port ? Number(port) : null,
    user: $("f-ssh-user").value.trim() || null,
    auth,
    keyFile: auth === "keyFile" ? $("f-ssh-key").value || null : null,
    localPort: readLocalPort(),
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

function fillLocalPort(localPort) {
  form.querySelector(`input[name="sshLocalPort"][value="${localPort ? "fixed" : "auto"}"]`).checked = true;
  $("f-ssh-local-port").value = localPort ?? "";
}

function fillSsh(t, link) {
  $("f-ssh-enabled").checked = Boolean(t || link);
  form.querySelector(`input[name="sshMode"][value="${link ? "saved" : "manual"}"]`).checked = true;
  if (link) {
    renderConnOptions();
    $("f-ssh-conn").value = link.connectionId;
    fillLocalPort(link.localPort);
    return;
  }
  if (!t) return;
  $("f-ssh-host").value = t.host;
  $("f-ssh-port").value = t.port ?? "";
  $("f-ssh-user").value = t.user ?? "";
  form.querySelector(`input[name="sshAuth"][value="${t.auth}"]`).checked = true;
  $("f-ssh-key").value = t.keyFile ?? "";
  fillLocalPort(t.localPort);
}

function fillForm(p) {
  form.reset();
  $("f-tag-input").value = "";
  $("f-ssh-saveas-name").hidden = true;
  $("btn-ssh-saveas-ok").hidden = true;
  $("f-ssh-saveas-error").textContent = "";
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
    fillSsh(p.ssh, p.sshLink);
  }
  syncSslFields();
}

// ───────────── 열기·닫기 ─────────────

export function openEditor(id) {
  const p = getState().profiles.find((x) => x.id === id) ?? null;
  fillForm(p);
  setEd({ editingId: p?.id ?? null, dbTab: p?.dbType ?? "mysql", tags: p?.tags ?? [], clearPassword: false });
  setEd({ snapshot: snapshot() });
  resetTest();
  box.showModal();
  $("f-name").focus();
}

async function requestClose() {
  if (snapshot() !== ed.snapshot) {
    const ok = await dialog.ask(t("editor.closeAsk"), {
      title: t("editor.closeTitle"),
      kind: "warning",
      okLabel: t("editor.closeOk"),
      cancelLabel: t("editor.closeKeep"),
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
  const { password, sshPassword } = secretPayloads();
  try {
    await invoke("save_profile", { profile: readForm(), password, sshPassword });
    f.password.value = ""; // 비밀번호는 화면에 남기지 않는다
    $("f-ssh-secret").value = "";
    box.close();
    onChanged(await invoke("list_profiles"));
  } catch (err) {
    showErrorSummary([{ message: String(err) }]);
  }
}

/** 저장·테스트에 함께 쓰는 비밀값 — 칸이 비어 있으면 Keep(저장된 값 사용), "비밀번호 비우기"면 빈 값 */
function secretPayloads() {
  const pw = form.elements.password.value;
  const password = ed.clearPassword ? { kind: "set", value: "" } : pw ? { kind: "set", value: pw } : { kind: "keep" };
  // 저장된 접속을 쓰면 비밀값은 접속 쪽에 있다 — 프로필 자신의 SSH 비밀값은 정리된다(Rust 규칙)
  const sshSecret = sshManual() ? $("f-ssh-secret").value : "";
  const sshPassword = sshSecret ? { kind: "set", value: sshSecret } : { kind: "keep" };
  return { password, sshPassword };
}

// ───────────── 접속 테스트 ─────────────

let testSeq = 0; // 팝업을 닫거나 다시 열면 늘려서 늦게 온 결과를 버린다

function showTest(state, text) {
  const el = $("test-result");
  el.hidden = !state;
  el.dataset.state = state ?? "";
  el.textContent = text ?? "";
}

function resetTest() {
  testSeq += 1;
  showTest(null);
  $("btn-test-conn").disabled = false;
  $("btn-test-conn").textContent = t("editor.test");
}

async function testConnection() {
  const errors = Object.keys(RULES).map(validateField).filter(Boolean);
  if (errors.length > 0) {
    showErrorSummary(errors);
    return;
  }
  showErrorSummary([]);
  const seq = ++testSeq;
  const btn = $("btn-test-conn");
  btn.disabled = true;
  btn.textContent = t("editor.testing");
  showTest("running", t("editor.testing"));
  const { password, sshPassword } = secretPayloads();
  try {
    const r = await invoke("test_connection", { profile: readForm(), password, sshPassword });
    if (seq !== testSeq || !box.open) return;
    // 스키마 0개면 접속은 됐어도 실제 실행은 "Not in Schema" 로 실패한다 — 성공으로 보이지 않게
    if (r.schemas === 0) showTest("warn", t("editor.testNoSchema"));
    else showTest("ok", r.schemas == null ? t("editor.testOkUnknown") : t("editor.testOk", { n: r.schemas }));
  } catch (err) {
    if (seq !== testSeq || !box.open) return;
    showTest("fail", String(err));
  } finally {
    if (seq === testSeq) {
      btn.disabled = false;
      btn.textContent = t("editor.test");
    }
  }
}

async function remove() {
  const p = getState().profiles.find((x) => x.id === ed.editingId);
  if (!p) return;
  const ok = await dialog.ask(t("editor.deleteAsk", { name: p.name }), {
    title: t("editor.deleteTitle"),
    kind: "warning",
    okLabel: t("editor.delete"),
    cancelLabel: t("editor.cancel"),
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
  const file = await dialog.open({ multiple: false, filters: [{ name: t("editor.pemFilter"), extensions: ["pem", "crt", "cer"] }] });
  if (typeof file === "string") $("f-sslca").value = file;
}

export function initEditor(changed, connectionsChanged) {
  onChanged = changed;
  onConnectionsChanged = connectionsChanged;
  for (const r of form.querySelectorAll('input[name="sshMode"]')) r.addEventListener("change", syncSshFields);
  $("btn-ssh-saveas").addEventListener("click", saveAsConnection);
  $("btn-test-conn").addEventListener("click", testConnection);
  box.addEventListener("close", resetTest);
  $("btn-ssh-saveas-ok").addEventListener("click", saveAsConnection);
  // 이름 칸의 Enter 가 프로필 폼 전체를 제출하지 않게 — 접속 저장으로 처리한다
  $("f-ssh-saveas-name").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing) {
      e.preventDefault();
      saveAsConnection();
    }
  });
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
