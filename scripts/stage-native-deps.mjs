import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import {
  FFMPEG_DLLS,
  HOOK_FILES,
  LEGAL_FILES,
  LINUX_ENGINE_STAGED_NAME,
  LINUX_FFMPEG_LIBS,
  LINUX_HOOK_FILE,
  LINUX_LEGAL_FILES,
} from "./native-deps-manifest.mjs";

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "..",
);
const srcTauri = path.join(repoRoot, "src-tauri");
const staging = path.join(srcTauri, "binaries");
const profile = process.argv.includes("--debug") ? "debug" : "release";
const fromDir = path.join(srcTauri, "target", profile);

const UNIVERSAL_MAC_TARGET = "universal-apple-darwin";
const MAC_TARGETS = ["aarch64-apple-darwin", "x86_64-apple-darwin"];

const ok = (msg) => console.log(`  \x1b[32m+\x1b[0m ${msg}`);
const step = (msg) => console.log(`    ${msg}`);
const mb = (bytes) => (bytes / 1048576).toFixed(1);

if (process.platform === "darwin") {
  const targetIndex = process.argv.indexOf("--target");
  const target = targetIndex >= 0 ? process.argv[targetIndex + 1] : null;
  fs.mkdirSync(staging, { recursive: true });
  if (target === UNIVERSAL_MAC_TARGET) {
    const engines = MAC_TARGETS.map(stageMacEngine);
    const universal = path.join(staging, `norisk-capture-${target}`);
    execFileSync("lipo", ["-create", "-output", universal, ...engines]);
    ok(`norisk-capture-${target}`);
  } else {
    stageMacEngine(target);
  }
  process.exit(0);
}

if (process.platform === "linux") {
  const ffmpegLib = path.join(srcTauri, "third-party", "ffmpeg", "lib");
  if (!fs.existsSync(path.join(ffmpegLib, LINUX_FFMPEG_LIBS[0])) && !process.argv.includes("--required")) {
    console.log("FFmpeg is not set up, so the capture engine is not staged. Run: node scripts/setup-native-deps.mjs --required");
    process.exit(0);
  }
  console.log(`\nStaging capture binaries (${profile})`);
  step("building norisk-capture and the GL hook");
  const release = profile === "release" ? ["--release"] : [];
  for (const args of [["-p", "norisk-capture", "--bin", "norisk-capture"], ["-p", "norisk-glhook", "--lib"]]) {
    execFileSync("cargo", ["build", ...release, ...args], { cwd: srcTauri, stdio: "inherit" });
  }
  fs.mkdirSync(path.join(staging, "lib"), { recursive: true });

  const engine = path.join(staging, LINUX_ENGINE_STAGED_NAME);
  fs.copyFileSync(path.join(fromDir, "norisk-capture"), engine);
  fs.chmodSync(engine, 0o755);
  ok(`${LINUX_ENGINE_STAGED_NAME}  (${mb(fs.statSync(engine).size)} MB)`);

  fs.copyFileSync(path.join(fromDir, LINUX_HOOK_FILE), path.join(staging, LINUX_HOOK_FILE));
  ok(LINUX_HOOK_FILE);

  let bytes = 0;
  for (const lib of LINUX_FFMPEG_LIBS) {
    const from = path.join(ffmpegLib, lib);
    if (!fs.existsSync(from)) {
      throw new Error(`${lib} is missing from ${ffmpegLib}.\nFetch FFmpeg first:  node scripts/setup-native-deps.mjs --required`);
    }
    fs.copyFileSync(fs.realpathSync(from), path.join(staging, "lib", lib));
    bytes += fs.statSync(from).size;
  }
  ok(`FFmpeg: ${LINUX_FFMPEG_LIBS.length} libraries (${mb(bytes)} MB)`);

  const thirdParty = path.join(srcTauri, "third-party");
  for (const file of LINUX_LEGAL_FILES) {
    copyIn(path.join(thirdParty, file.dir), file.name, file.dir, file.as);
  }
  ok(`licences: ${LINUX_LEGAL_FILES.length} file(s)`);
  process.exit(0);
}

if (process.platform !== "win32") {
  console.log("No capture runtime to stage on this platform.");
  process.exit(0);
}

console.log(`\nStaging capture binaries (${profile})`);

step("building norisk-capture");
execFileSync(
  "cargo",
  [
    "build",
    ...(profile === "release" ? ["--release"] : []),
    "-p",
    "norisk-capture",
    "--bin",
    "norisk-capture",
  ],
  { cwd: srcTauri, stdio: "inherit" },
);

freeLockedHooks();

const triple = readHostTriple();
fs.mkdirSync(staging, { recursive: true });

const daemon = path.join(fromDir, "norisk-capture.exe");
if (!fs.existsSync(daemon)) {
  throw new Error(
    `norisk-capture.exe is not in ${fromDir} even after building.`,
  );
}
const daemonTarget = path.join(staging, `norisk-capture-${triple}.exe`);
fs.copyFileSync(daemon, daemonTarget);
ok(`norisk-capture-${triple}.exe  (${mb(fs.statSync(daemonTarget).size)} MB)`);

const ffmpegBin = path.join(srcTauri, "third-party", "ffmpeg", "bin");
const hookDir = path.join(srcTauri, "third-party", "graphics-hook");

let ffmpegBytes = 0;
for (const dll of FFMPEG_DLLS) {
  ffmpegBytes += copyIn(ffmpegBin, dll, "FFmpeg");
}
ok(`FFmpeg: ${FFMPEG_DLLS.length} DLLs (${mb(ffmpegBytes)} MB)`);

for (const file of HOOK_FILES) {
  copyIn(hookDir, file, "the graphics hook");
}
ok("graphics hook");

const thirdParty = path.join(srcTauri, "third-party");
for (const file of LEGAL_FILES) {
  copyIn(path.join(thirdParty, file.dir), file.name, file.dir, file.as);
}
ok(`licences: ${LEGAL_FILES.length} file(s)`);

const staged = fs
  .readdirSync(staging)
  .reduce((sum, name) => sum + fs.statSync(path.join(staging, name)).size, 0);
console.log(`\n  Staged ${mb(staged)} MB into src-tauri\\binaries\n`);

function copyIn(dir, name, what, as_ = name) {
  const from = path.join(dir, name);
  if (!fs.existsSync(from)) {
    throw new Error(
      `${name} is missing from ${dir}.\n` +
        `Fetch ${what} first:  node scripts/setup-native-deps.mjs`,
    );
  }
  fs.copyFileSync(from, path.join(staging, as_));
  return fs.statSync(from).size;
}

function freeLockedHooks() {
  for (const name of HOOK_FILES) {
    const inUse = path.join(fromDir, name);
    if (!fs.existsSync(inUse)) continue;

    try {
      fs.closeSync(fs.openSync(inUse, "r+"));
      continue;
    } catch (e) {
      if (e.code !== "EBUSY" && e.code !== "EPERM" && e.code !== "EACCES")
        throw e;
    }

    const parked = `${inUse}.inuse-${Date.now()}`;
    try {
      fs.renameSync(inUse, parked);
      step(
        `${name} is loaded in another process; parked as ${path.basename(parked)}`,
      );
    } catch (e) {
      throw new Error(
        `${name} is loaded in another process and could not be moved aside (${e.code}). ` +
          `Close whatever the launcher recorded and build again.`,
      );
    }
  }

  for (const name of fs.readdirSync(fromDir)) {
    if (!name.includes(".dll.inuse-")) continue;
    try {
      fs.unlinkSync(path.join(fromDir, name));
    } catch {}
  }
}

function stageMacEngine(target) {
  const release = profile === "release" ? ["--release"] : [];
  const targetArgs = target ? ["--target", target] : [];
  execFileSync(
    "cargo",
    ["build", "-p", "norisk-capture", ...release, ...targetArgs],
    { cwd: srcTauri, stdio: "inherit" },
  );
  const engine = `norisk-capture-${target || readHostTriple()}`;
  const destination = path.join(staging, engine);
  fs.copyFileSync(
    path.join(srcTauri, "target", target || "", profile, "norisk-capture"),
    destination,
  );
  fs.chmodSync(destination, 0o755);
  ok(engine);
  return destination;
}

function readHostTriple() {
  const out = execFileSync("rustc", ["-vV"], { encoding: "utf8" });
  const line = out.split(/\r?\n/).find((l) => l.startsWith("host:"));
  const triple = line?.slice("host:".length).trim();
  if (!triple) {
    throw new Error("Could not read the host triple from `rustc -vV`.");
  }
  step(`triple   ${triple}`);
  return triple;
}
