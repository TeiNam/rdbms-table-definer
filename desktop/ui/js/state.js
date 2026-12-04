// 화면 전역 상태 — 불변 객체 하나를 setState 로만 바꾸고, 바뀔 때마다 구독자에게 알린다.

export const tauri = window.__TAURI__;

export const DEFAULT_PORT = Object.freeze({ mysql: "3306", postgres: "5432" });

// 목록 그룹·실행 순서. null = 미지정
export const ENV_ORDER = Object.freeze(["prd", "stg", "dev", null]);
import { t } from "./i18n.js";

export const ENV_LABEL = Object.freeze({ prd: "prd", stg: "stg", dev: "dev" });
/** 환경 표시 이름 — 미지정은 언어를 따른다 */
export const envLabel = (key) => ENV_LABEL[key] ?? t("env.none");

export const $ = (id) => document.getElementById(id);

let state = Object.freeze({
  profiles: [],
  selectedIds: [],
  view: "env", // 앱을 켤 때마다 환경별 보기로 시작
  collapsed: [], // 접힌 환경 키 ("prd" | "stg" | "dev" | "none")
  outputDir: "",
  sshConnections: [], // 저장된 SSH 접속 (메뉴 "SSH 접속 관리…")
  running: false,
});

const listeners = [];

export function getState() {
  return state;
}

export function setState(patch) {
  state = Object.freeze({ ...state, ...patch });
  for (const fn of listeners) fn(state);
}

export function subscribe(fn) {
  listeners.push(fn);
}

export function envKey(profile) {
  return profile.environment ?? "none";
}

/** 실행 순서 — 환경 순서(prd → stg → dev → 미지정), 같은 환경 안에서는 목록 순서 */
export function orderForRun(profiles, ids) {
  const rank = (p) => ENV_ORDER.indexOf(p.environment ?? null);
  return profiles
    .map((p, index) => ({ p, index }))
    .filter(({ p }) => ids.includes(p.id))
    .sort((a, b) => rank(a.p) - rank(b.p) || a.index - b.index)
    .map(({ p }) => p.id);
}
