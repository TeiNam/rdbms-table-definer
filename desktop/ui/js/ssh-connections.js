// SSH 접속 관리 팝업 — 공유 bastion 목록(추가·편집·삭제). 프로필은 이 접속을 id 로 가리킨다(참조).
// 바깥 클릭으로 닫히지 않고, 편집 중 Esc·목록으로·닫기는 변경이 있으면 확인한다.

import { $, getState, setState, tauri } from "./state.js";
import { t } from "./i18n.js";

const { invoke } = tauri.core;
const dialog = tauri.dialog;
const box = $("ssh-dialog");
const form = $("ssh-form");

const AUTH_LABEL = { agent: "editor.sshAuthAgent", keyFile: "editor.sshAuthKey", password: "editor.sshAuthPassword" };
const SECRET_LABEL = { keyFile: "editor.sshSecretKey", password: "editor.sshSecretPassword" };

// 팝업 안 상태: view "list" | "form", editingId, snapshot(변경 감지)
let ui = Object.freeze({ view: "list", editingId: null, snapshot: "" });
const setUi = (patch) => {
  ui = Object.freeze({ ...ui, ...patch });
  render();
};

const auth = () => form.querySelector('input[name="sAuth"]:checked').value;
const usersOf = (id) => getState().profiles.filter((p) => p.sshLink?.connectionId === id).map((p) => p.name);

export async function reloadConnections() {
  const sshConnections = await invoke("list_ssh_connections").catch(() => getState().sshConnections);
  setState({ sshConnections });
  return sshConnections;
}

// ───────────── 목록 ─────────────

function cell(text, cls = "") {
  const td = document.createElement("td");
  td.textContent = text;
  if (cls) td.className = cls;
  return td;
}

function renderList() {
  const conns = getState().sshConnections;
  const rows = conns.map((c) => {
    const tr = document.createElement("tr");
    const users = usersOf(c.id);
    const used = cell(users.length ? t("ssh.usedCount", { n: users.length }) : "—");
    if (users.length) used.title = t("ssh.inUse", { names: users.join(", ") });
    const edit = document.createElement("button");
    edit.type = "button";
    edit.className = "btn btn-ghost";
    edit.textContent = t("ssh.edit");
    edit.setAttribute("aria-label", `${t("ssh.edit")} ${c.name}`);
    edit.addEventListener("click", () => openForm(c.id));
    const editTd = document.createElement("td");
    editTd.className = "col-edit";
    editTd.append(edit);
    tr.append(
      cell(c.name, "name"),
      cell(c.host, "mono"),
      cell(String(c.port ?? 22), "mono col-port"),
      cell(c.user ?? "—", "mono"),
      cell(t(AUTH_LABEL[c.auth])),
      used,
      editTd,
    );
    return tr;
  });
  $("ssh-rows").replaceChildren(...rows);
  $("ssh-empty").hidden = conns.length > 0;
  $("ssh-table").hidden = conns.length === 0;
}

// ───────────── 편집 폼 ─────────────

const RULES = {
  "s-name": (v) => (v.trim() ? "" : t("err.sshConnName")),
  "s-host": (v) => (!v.trim() ? t("err.sshHost") : v.trim().startsWith("-") ? t("err.sshHostDash") : ""),
  "s-port": (v) => {
    if (!v.trim()) return "";
    const n = Number(v);
    return Number.isInteger(n) && n >= 1 && n <= 65535 ? "" : t("err.port", { label: t("label.sshPort") });
  },
  "s-user": (v) => (v.trim().startsWith("-") ? t("err.sshUserDash") : ""),
  "s-key": (v) => (auth() === "keyFile" && !v ? t("err.sshKey") : ""),
};

function validateField(id) {
  const message = RULES[id]($(id).value);
  $(`${id}-error`).textContent = message;
  $(id).setAttribute("aria-invalid", String(Boolean(message)));
  return message ? { id, message } : null;
}

function readForm() {
  const port = $("s-port").value.trim();
  const a = auth();
  return {
    id: ui.editingId ?? "",
    name: $("s-name").value.trim(),
    host: $("s-host").value.trim(),
    port: port ? Number(port) : null,
    user: $("s-user").value.trim() || null,
    auth: a,
    keyFile: a === "keyFile" ? $("s-key").value || null : null,
  };
}

const snapshot = () => JSON.stringify({ c: readForm(), s: $("s-secret").value });

function fillForm(c) {
  $("s-name").value = c?.name ?? "";
  $("s-host").value = c?.host ?? "";
  $("s-port").value = c?.port ?? "";
  $("s-user").value = c?.user ?? "";
  form.querySelector(`input[name="sAuth"][value="${c?.auth ?? "agent"}"]`).checked = true;
  $("s-key").value = c?.keyFile ?? "";
  $("s-secret").value = "";
  for (const id of Object.keys(RULES)) {
    $(`${id}-error`).textContent = "";
    $(id).removeAttribute("aria-invalid");
  }
  $("ssh-error-summary").hidden = true;
}

function renderForm() {
  const a = auth();
  const editing = ui.editingId !== null;
  $("ssh-form-title").textContent = t(editing ? "ssh.editTitleEdit" : "ssh.editTitleNew");
  $("s-key-field").hidden = a !== "keyFile";
  $("s-secret-field").hidden = a === "agent";
  $("s-secret-label").textContent = SECRET_LABEL[a] ? t(SECRET_LABEL[a]) : "";
  $("s-secret-help").textContent = t(editing ? "editor.sshSecretHelpKeep" : "editor.sshSecretHelpNew");
  const users = editing ? usersOf(ui.editingId) : [];
  const inUse = $("s-in-use");
  inUse.hidden = users.length === 0;
  inUse.textContent = users.length ? t("ssh.inUse", { names: users.join(", ") }) : "";
  // 쓰는 프로필이 있으면 삭제를 막는다 (서버에서도 거절)
  const del = $("btn-s-delete");
  del.hidden = !editing;
  del.disabled = users.length > 0;
  del.title = users.length ? inUse.textContent : "";
}

function render() {
  const formView = ui.view === "form";
  $("ssh-list-view").hidden = formView;
  form.hidden = !formView;
  $("btn-ssh-add").hidden = formView;
  $("btn-s-back").hidden = !formView;
  $("btn-s-save").hidden = !formView;
  if (formView) renderForm();
  else {
    $("btn-s-delete").hidden = true;
    renderList();
  }
}

function openForm(id) {
  const c = getState().sshConnections.find((x) => x.id === id) ?? null;
  fillForm(c);
  setUi({ view: "form", editingId: c?.id ?? null });
  setUi({ snapshot: snapshot() });
  $("s-name").focus();
}

async function confirmDiscard() {
  if (ui.view !== "form" || snapshot() === ui.snapshot) return true;
  return dialog.ask(t("editor.closeAsk"), {
    title: t("editor.closeTitle"),
    kind: "warning",
    okLabel: t("editor.closeOk"),
    cancelLabel: t("editor.closeKeep"),
  });
}

function showSummary(message) {
  const summary = $("ssh-error-summary");
  summary.textContent = message;
  summary.hidden = !message;
  if (message) summary.focus();
}

async function save() {
  const errors = Object.keys(RULES).map(validateField).filter(Boolean);
  if (errors.length) {
    showSummary(errors.map((e) => e.message).join(" · "));
    return;
  }
  const secret = $("s-secret").value;
  try {
    await invoke("save_ssh_connection", {
      connection: readForm(),
      password: secret ? { kind: "set", value: secret } : { kind: "keep" },
      fromProfile: null,
    });
    $("s-secret").value = ""; // 비밀값은 화면에 남기지 않는다
    await reloadConnections();
    setUi({ view: "list", editingId: null });
  } catch (err) {
    showSummary(String(err));
  }
}

async function remove() {
  const c = getState().sshConnections.find((x) => x.id === ui.editingId);
  if (!c) return;
  const ok = await dialog.ask(t("ssh.deleteAsk", { name: c.name }), {
    title: t("ssh.deleteTitle"),
    kind: "warning",
    okLabel: t("ssh.delete"),
    cancelLabel: t("editor.cancel"),
  });
  if (!ok) return;
  try {
    await invoke("delete_ssh_connection", { id: c.id });
    await reloadConnections();
    setUi({ view: "list", editingId: null });
  } catch (err) {
    showSummary(String(err));
  }
}

async function chooseKey() {
  const file = await dialog.open({ multiple: false });
  if (typeof file === "string") $("s-key").value = file;
}

export async function openSshConnections() {
  await reloadConnections();
  setUi({ view: "list", editingId: null });
  box.showModal();
}

/** 언어가 바뀐 뒤 동적 문구 다시 그리기 */
export function refreshSshText() {
  if (box.open) render();
}

export function initSshConnections() {
  $("btn-ssh-add").addEventListener("click", () => openForm(null));
  $("btn-s-back").addEventListener("click", async () => {
    if (await confirmDiscard()) setUi({ view: "list", editingId: null });
  });
  $("btn-s-save").addEventListener("click", save);
  $("btn-s-delete").addEventListener("click", remove);
  $("btn-s-key").addEventListener("click", chooseKey);
  $("btn-ssh-close").addEventListener("click", async () => {
    if (await confirmDiscard()) {
      $("s-secret").value = "";
      box.close();
    }
  });
  box.addEventListener("cancel", async (e) => {
    e.preventDefault(); // Esc 는 닫기 버튼과 같게 — 편집 중 변경이 있으면 확인
    if (await confirmDiscard()) {
      $("s-secret").value = "";
      box.close();
    }
  });
  form.addEventListener("submit", (e) => {
    e.preventDefault();
    save();
  });
  for (const r of form.querySelectorAll('input[name="sAuth"]')) r.addEventListener("change", renderForm);
  for (const id of Object.keys(RULES)) $(id).addEventListener("blur", () => $(id).value && validateField(id));
}
