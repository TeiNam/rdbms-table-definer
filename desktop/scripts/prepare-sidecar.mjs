// tauri dev/build 전에 실행: CLI 바이너리를 사이드카 위치로 복사하고, 번들할 폰트를 ui/fonts 로 모은다.
// Node 표준 라이브러리만 사용한다.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const desktopDir = join(dirname(fileURLToPath(import.meta.url)), "..");
const rootDir = join(desktopDir, "..");
const exe = process.platform === "win32" ? ".exe" : "";

const FONT_PACKAGES = ["ibm-plex-sans", "jetbrains-mono"];
const FONT_FILE = /-latin-(400|500|600)-normal\.woff2$/;

function step(label, fn) {
  try {
    fn();
  } catch (err) {
    console.error(`[prepare-sidecar] ${label} 실패: ${err.message}`);
    process.exit(1);
  }
}

step("CLI 릴리즈 빌드", () => {
  execFileSync("cargo", ["build", "--release"], { cwd: rootDir, stdio: "inherit" });
});

step("사이드카 복사", () => {
  const rustcInfo = execFileSync("rustc", ["-vV"], { encoding: "utf8" });
  const triple = rustcInfo.match(/^host: (\S+)$/m)?.[1];
  if (!triple) throw new Error("rustc -vV 출력에서 host triple 을 찾지 못함");
  const binDir = join(desktopDir, "src-tauri", "binaries");
  mkdirSync(binDir, { recursive: true });
  copyFileSync(
    join(rootDir, "target", "release", `td-export${exe}`),
    join(binDir, `td-export-${triple}${exe}`),
  );
});

step("폰트 복사", () => {
  const fontDir = join(desktopDir, "ui", "fonts");
  mkdirSync(fontDir, { recursive: true });
  for (const pkg of FONT_PACKAGES) {
    const pkgDir = join(desktopDir, "node_modules", "@fontsource", pkg);
    const files = readdirSync(join(pkgDir, "files")).filter((f) => FONT_FILE.test(f));
    if (files.length === 0) throw new Error(`${pkg} 폰트 파일 없음`);
    for (const f of files) copyFileSync(join(pkgDir, "files", f), join(fontDir, f));
    copyFileSync(join(pkgDir, "LICENSE"), join(fontDir, `LICENSE-${pkg}.txt`));
  }
});
