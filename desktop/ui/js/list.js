// 접속 목록 — 환경별(그룹) 또는 전체 보기로 한 줄짜리 표를 그린다.

import { $, DEFAULT_PORT, ENV_ORDER, envKey, envLabel, getState, setState } from "./state.js";
import { t } from "./i18n.js";

const KIND_LABEL = { mysql: "MySQL", postgres: "PostgreSQL" };

function el(tag, props = {}, children = []) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === "text") node.textContent = v;
    else if (k === "class") node.className = v;
    else if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
    else node.setAttribute(k, v);
  }
  node.append(...children);
  return node;
}

function envBadge(key) {
  return el("span", { class: `badge env-${key}`, text: envLabel(key) });
}

function useIcon(id) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("class", "icon");
  svg.setAttribute("aria-hidden", "true");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", `#${id}`);
  svg.append(use);
  return svg;
}

function toggleIds(ids, checked) {
  const rest = getState().selectedIds.filter((id) => !ids.includes(id));
  setState({ selectedIds: checked ? [...rest, ...ids] : rest });
}

function setCheckbox(box, ids) {
  const selected = getState().selectedIds;
  const count = ids.filter((id) => selected.includes(id)).length;
  box.checked = ids.length > 0 && count === ids.length;
  box.indeterminate = count > 0 && count < ids.length;
}

/** 터널 경유 표시 — 직접 입력은 bastion 호스트, 연결은 "접속 이름(호스트)" */
function sshVia(p) {
  if (p.ssh) return p.ssh.host;
  if (!p.sshLink) return null;
  const conn = (getState().sshConnections ?? []).find((c) => c.id === p.sshLink.connectionId);
  return conn ? `${conn.name}(${conn.host})` : "?";
}

function endpointCell(p) {
  const via = sshVia(p);
  if (!via) return el("td", { class: "col-endpoint mono", title: p.endpoint, text: p.endpoint });
  return el("td", { class: "col-endpoint mono", title: t("list.viaSsh", { endpoint: p.endpoint, via }) }, [
    el("span", { class: "badge ssh", text: "SSH" }),
    p.endpoint,
  ]);
}

function profileRow(p, { showEnv, onEdit }) {
  const { selectedIds, running } = getState();
  const check = el("input", { type: "checkbox", "aria-label": t("list.rowSelect", { name: p.name }), "data-focus-key": `row:${p.id}` });
  check.checked = selectedIds.includes(p.id);
  check.disabled = running;
  check.addEventListener("change", () => toggleIds([p.id], check.checked));

  const nameCell = el("td", { class: "col-name" }, [
    el("span", { class: "name", title: p.name, text: p.name }),
  ]);
  if (p.dbType === "postgres" && p.database) {
    nameCell.append(el("span", { class: "sub mono", title: p.database, text: p.database }));
  }
  if (showEnv) nameCell.prepend(envBadge(envKey(p)));

  const tags = el("ul", { class: "chips", "aria-label": t("list.rowTags", { name: p.name }) }, p.tags.map((t) => el("li", { class: "chip", text: t })));

  const edit = el("button", { type: "button", class: "btn btn-ghost", "aria-label": t("list.rowEdit", { name: p.name }), "data-focus-key": `edit:${p.id}` }, [useIcon("i-pencil"), t("list.edit")]);
  edit.disabled = running;
  edit.addEventListener("click", () => onEdit(p.id));

  return el("tr", {}, [
    el("td", { class: "col-check" }, [check]),
    nameCell,
    el("td", { class: "col-kind", text: KIND_LABEL[p.dbType] }),
    endpointCell(p),
    el("td", { class: "col-port mono", text: String(p.port ?? DEFAULT_PORT[p.dbType]) }),
    el("td", { class: "col-tags" }, [tags]),
    el("td", { class: "col-edit" }, [edit]),
  ]);
}

function groupBody(key, profiles, onEdit) {
  const { collapsed, running } = getState();
  const isCollapsed = collapsed.includes(key);
  const ids = profiles.map((p) => p.id);
  const label = envLabel(key);

  const groupCheck = el("input", { type: "checkbox", "aria-label": t("list.groupSelect", { label }), "data-focus-key": `group:${key}` });
  setCheckbox(groupCheck, ids);
  groupCheck.disabled = running;
  groupCheck.addEventListener("change", () => toggleIds(ids, groupCheck.checked));

  const toggle = el("button", { type: "button", class: "group-toggle", "aria-expanded": String(!isCollapsed), "data-focus-key": `toggle:${key}` }, [
    useIcon("i-chevron"),
    envBadge(key),
    el("span", { class: "group-count", text: t("list.groupCount", { n: profiles.length }) }),
  ]);
  toggle.addEventListener("click", () => {
    const now = getState().collapsed;
    setState({ collapsed: now.includes(key) ? now.filter((k) => k !== key) : [...now, key] });
  });

  const head = el("tr", { class: "group-head" }, [
    el("td", { class: "col-check" }, [groupCheck]),
    el("td", { colspan: "6" }, [toggle]),
  ]);
  const rows = isCollapsed ? [] : profiles.map((p) => profileRow(p, { showEnv: false, onEdit }));
  return el("tbody", { class: `group env-group-${key}` }, [head, ...rows]);
}

export function renderList(onEdit) {
  const { profiles, view, running } = getState();
  const table = $("profiles-table");
  // 다시 그리면 요소가 바뀌므로, 키보드로 조작하던 요소의 포커스를 같은 키의 새 요소로 옮긴다
  const focusKey = table.contains(document.activeElement) ? document.activeElement.dataset.focusKey : undefined;
  for (const body of table.querySelectorAll("tbody")) body.remove();

  if (view === "env") {
    for (const env of ENV_ORDER) {
      const key = env ?? "none";
      const group = profiles.filter((p) => envKey(p) === key);
      if (group.length > 0) table.append(groupBody(key, group, onEdit));
    }
  } else {
    table.append(el("tbody", {}, profiles.map((p) => profileRow(p, { showEnv: true, onEdit }))));
  }

  if (focusKey) table.querySelector(`[data-focus-key="${CSS.escape(focusKey)}"]`)?.focus();

  $("profile-count").textContent = String(profiles.length);
  $("profile-empty").hidden = profiles.length > 0;
  table.hidden = profiles.length === 0;
  const all = $("select-all");
  setCheckbox(all, profiles.map((p) => p.id));
  all.disabled = profiles.length === 0 || running;
  for (const r of document.querySelectorAll('input[name="view"]')) r.checked = r.value === view;
}

export function bindList() {
  $("select-all").addEventListener("change", (e) => {
    setState({ selectedIds: e.target.checked ? getState().profiles.map((p) => p.id) : [] });
  });
  for (const r of document.querySelectorAll('input[name="view"]')) {
    r.addEventListener("change", () => setState({ view: r.value }));
  }
}
