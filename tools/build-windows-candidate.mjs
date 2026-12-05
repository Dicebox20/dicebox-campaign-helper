// Internal, unsigned DCH candidate only. Compile and bundle are separate
// invocations, each with a durable receipt. This tool never installs or launches.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { constants, copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { resolveOwnerSourceBinding } from "./owner-source-binding.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const app = join(root, "apps", "campaign-helper-desktop");
const native = join(app, "src-tauri");
const target = join(native, "target");
const release = join(target, "release");
const evidence = join(target, "dch-candidate-evidence");
const main = join(release, "dicebox-campaign-helper-desktop.exe");
const relay = join(release, "dicebox-campaign-helper-relay-debug.exe");
const nodePin = "9a4eb5f1c29c6a2e93852ead46b999e284a6a5ca8bab4d4e241d587d025a52de";
const licensePin = "148eacf7863ef4329224a29398623077200a27194aa075569faf4a0a85566ca5";
const lock = join(root, "package-lock.json");
const cargoLock = join(native, "Cargo.lock");
const overlay = join(native, "tauri.candidate.conf.json");
const cli = join(root, "node_modules", "@tauri-apps", "cli", "tauri.js");
const sha = bytes => createHash("sha256").update(bytes).digest("hex");
const hash = path => sha(readFileSync(path));
const gate = (ok, why) => { if (!ok) throw new Error(why); };
const env = { ...process.env, GIT_OPTIONAL_LOCKS: "0", CARGO_NET_OFFLINE: "true",
  npm_config_offline: "true", CARGO_TARGET_DIR: target };
const git = (...args) => {
  const r = spawnSync("git", ["-C", root, ...args], { env, timeout: 15000, maxBuffer: 4 * 1024 * 1024 });
  gate(r.status === 0, "Git verification failed"); return r.stdout;
};
const status = () => git("status", "--porcelain=v1", "--untracked-files=normal").toString().trim();
const requireSource = (allowGenerated) => {
  const actual = status();
  gate(!actual || (allowGenerated && actual === "?? apps/campaign-helper-desktop/src-tauri/gen/"),
       "Unexpected checkout changes: " + actual);
  gate(!git("diff", "--numstat").toString().trim(), "Tracked source changed");
};
const record = (path, value) => writeFileSync(path, JSON.stringify(value, null, 2) + "\n", { flag: "wx" });
const run = (args) => {
  const r = spawnSync(process.execPath, [cli, ...args], { cwd: app, env, stdio: "inherit", windowsHide: true });
  gate(!r.error && r.status === 0, "Tauri phase failed; reconcile output and original receipt before retry");
};
const args = process.argv.slice(2);
gate(process.platform === "win32" && (args.length === 2 || (args.length === 4 && args[2] === "--owner-source-identity")) &&
     ["compile", "bundle"].includes(args[0]) && args[1] === "--unsigned-internal-candidate",
     "Use compile|bundle --unsigned-internal-candidate [--owner-source-identity absolute-record-path] on Windows");
for (const k of ["DCH_BUILD_OWNER_CANONICAL_ROOT", "DCH_BUILD_OWNER_CANONICAL_HEAD", "DCH_BUILD_OWNER_CANONICAL_BRANCH"]) {
  gate(process.env[k] === undefined, "Owner binding must come from the explicitly verified identity record");
}
gate(!git("remote").toString().trim(), "Use an isolated checkout with no remotes");
gate(git("config", "--local", "--get", "core.autocrlf").toString().trim() === "false",
     "Use an LF checkout (git clone -c core.autocrlf=false)");
for (const k of Object.keys(process.env)) {
  gate(!process.env[k] || (!k.startsWith("VITE_") && !k.startsWith("TAURI_") &&
       !["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS"].includes(k)), "Unexpected build override: " + k);
}
for (const directory of [root, app]) {
  gate(!readdirSync(directory).some(name => /^\.env(?:\.|$)/.test(name)),
       "Environment file present; independently reconcile build flags");
}
gate(existsSync(cli), "Install exact locked dependencies using npm ci --offline --ignore-scripts");
gate(hash(process.execPath) === nodePin, "Pinned internal Node executable required");
const license = git("show", "HEAD:apps/campaign-helper-desktop/src-tauri/resources/third-party/node-v24.18.0-LICENSE.txt");
gate(sha(license) === licensePin, "Pinned original Node license required");
const base = JSON.parse(readFileSync(join(native, "tauri.conf.json"), "utf8"));
const config = JSON.parse(readFileSync(overlay, "utf8"));
gate(base.bundle.active === false && base.identifier === "com.dicebox.campaign-helper", "Base release contract changed");
gate(config.bundle.active === true && JSON.stringify(config.bundle.targets) === '["nsis"]' &&
     config.bundle.windows.nsis.installMode === "currentUser" &&
     config.bundle.resources["target/release/node.exe"] === "node.exe" &&
     config.bundle.resources["target/release/dch-packaging/node-v24.18.0-LICENSE.txt"] === "THIRD_PARTY_NOTICES/node-v24.18.0-LICENSE.txt",
     "Candidate overlay changed");
const revision = git("rev-parse", "HEAD").toString().trim();
const tree = git("rev-parse", "HEAD^{tree}").toString().trim();
const ownerSourceBinding = args.length === 4 ? resolveOwnerSourceBinding(args[3], root, revision, tree) : null;
if (ownerSourceBinding) {
  env.DCH_BUILD_OWNER_CANONICAL_ROOT = ownerSourceBinding.root;
  env.DCH_BUILD_OWNER_CANONICAL_HEAD = ownerSourceBinding.revision;
  env.DCH_BUILD_OWNER_CANONICAL_BRANCH = ownerSourceBinding.branch;
}
const pins = { npm: hash(lock), cargo: hash(cargoLock), overlay: hash(overlay) };
const checkPins = () => {
  gate(pins.npm === hash(lock) && pins.cargo === hash(cargoLock) &&
    pins.overlay === hash(overlay) && revision === git("rev-parse", "HEAD").toString().trim(),
    "Source or lockfile drift");
  if (ownerSourceBinding) gate(JSON.stringify(resolveOwnerSourceBinding(args[3], root, revision, tree)) ===
    JSON.stringify(ownerSourceBinding), "Owner canonical binding drift");
};
const compileReceipt = join(evidence, "compile.json");
const bundleReceipt = join(evidence, "bundle.json");
const loose = join(evidence, "loose-desktop.exe");

if (args[0] === "compile") {
  requireSource(false);
  gate(!existsSync(target), "Fresh target required; do not retry an uncertain compile");
  // Tauri's normal beforeBuildCommand builds the frontend while the LF checkout is clean.
  run(["build", "--no-bundle", "--no-sign", "--", "--locked", "--offline"]);
  checkPins(); requireSource(true);
  gate(existsSync(main) && !existsSync(relay), "Expected exactly one DCH release executable");
  const assets = join(app, "dist", "assets");
  const matching = readdirSync(assets).filter(n => n.endsWith(".js")).filter(n => {
    const text = readFileSync(join(assets, n), "utf8");
    return text.includes(revision) && text.includes("Source revision") &&
      /["']?checkoutState["']?\s*:\s*["']clean["']/.test(text);
  });
  gate(matching.length === 1, "Clean exact source identity not embedded");
  mkdirSync(evidence, { recursive: true });
  copyFileSync(main, loose, constants.COPYFILE_EXCL);
  gate(hash(main) === hash(loose), "Loose binary copy mismatch");
  record(compileReceipt, { status: "COMPILED_NOT_BUNDLED", revision, pins, ownerSourceBinding, profile: "release",
    looseBinarySha256: hash(loose), frontendAsset: matching[0], frontendSha256: hash(join(assets, matching[0])),
    sourceCheckoutAtBundleTime: "clean", installed: false, runtimeLaunched: false });
  console.log(JSON.stringify({ phase: "COMPILE_COMPLETE", receipt: compileReceipt, revision }));
} else {
  requireSource(true);
  gate(existsSync(compileReceipt) && !existsSync(bundleReceipt), "Require one completed compile receipt");
  const c = JSON.parse(readFileSync(compileReceipt, "utf8"));
  gate(c.status === "COMPILED_NOT_BUNDLED" && c.revision === revision &&
    JSON.stringify(c.pins) === JSON.stringify(pins) &&
    JSON.stringify(c.ownerSourceBinding ?? null) === JSON.stringify(ownerSourceBinding) && c.looseBinarySha256 === hash(loose) &&
    c.looseBinarySha256 === hash(main) && c.frontendSha256 === hash(join(app, "dist", "assets", c.frontendAsset)),
    "Compile identity mismatch; do not bundle");
  gate(!existsSync(relay) && !existsSync(join(release, "bundle", "nsis")) &&
    !existsSync(join(release, "node.exe")) && !existsSync(join(release, "dch-packaging")),
    "Existing bundle or resources; reconcile instead of replay");
  const resources = join(release, "dch-packaging");
  mkdirSync(resources);
  copyFileSync(process.execPath, join(release, "node.exe"), constants.COPYFILE_EXCL);
  writeFileSync(join(resources, "node-v24.18.0-LICENSE.txt"), license, { flag: "wx" });
  gate(hash(join(release, "node.exe")) === nodePin &&
       hash(join(resources, "node-v24.18.0-LICENSE.txt")) === licensePin, "Pinned resource copy mismatch");
  run(["bundle", "--config", overlay, "--bundles", "nsis", "--no-sign"]);
  checkPins(); requireSource(true);
  const nsis = join(release, "bundle", "nsis");
  const files = readdirSync(nsis).filter(n => n.endsWith("-setup.exe"));
  gate(files.length === 1 && !existsSync(relay) && hash(loose) === c.looseBinarySha256, "Unexpected candidate set");
  const installer = join(nsis, files[0]);
  record(bundleReceipt, { status: "BUNDLED_PAYLOAD_VERIFICATION_REQUIRED", revision, pins, ownerSourceBinding,
    installer, installerSha256: hash(installer), looseBinary: loose, looseBinarySha256: hash(loose),
    postBundleBinarySha256: hash(main), nodeSha256: nodePin, licenseSha256: licensePin,
    payloadVerified: false, installed: false, runtimeLaunched: false });
  console.log(JSON.stringify({ phase: "BUNDLE_COMPLETE", receipt: bundleReceipt, revision }));
}
