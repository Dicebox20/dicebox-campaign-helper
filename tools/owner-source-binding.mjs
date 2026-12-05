// Build-operator-only binding for the private owner-enrolled release.
// No runtime selection, no writes to the designated source, no enrollment.
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { lstatSync, readFileSync, realpathSync } from "node:fs";
import { basename, dirname, isAbsolute, relative, sep, join } from "node:path";
const gate = (ok, why) => { if (!ok) throw new Error(why); };
const sha = bytes => createHash("sha256").update(bytes).digest("hex");
const git = (root, ...args) => {
  const r = spawnSync("git", ["-C", root, ...args], {
    env: { ...process.env, GIT_OPTIONAL_LOCKS: "0", GIT_TERMINAL_PROMPT: "0" },
    timeout: 15000, maxBuffer: 4 * 1024 * 1024
  });
  gate(!r.error && r.status === 0, "Owner source Git verification failed");
  return r.stdout.toString("utf8").trim();
};
function physical(path) {
  gate(typeof path === "string" && isAbsolute(path), "Owner source path must be absolute");
  for (let p = path; ; p = dirname(p)) {
    gate(!lstatSync(p).isSymbolicLink(), "Owner source path contains a symlink or junction");
    if (dirname(p) === p) break;
  }
  return realpathSync.native(path);
}
function disjoint(a, b) {
  const outside = (x, y) => {
    const rel = relative(x, y);
    return rel === ".." || rel.startsWith(".." + sep) || isAbsolute(rel);
  };
  return outside(a,b) && outside(b,a);
}
export function resolveOwnerSourceBinding(identityPath, buildRoot, revision, tree) {
  gate(typeof identityPath === "string" && basename(identityPath) === "DCH-CURRENT-PRODUCT-IDENTITY.json",
    "Use the explicit owner product identity record");
  const record = physical(identityPath);
  const st = lstatSync(record);
  gate(st.isFile() && st.size <= 256 * 1024, "Invalid owner source identity record");
  const bytes = readFileSync(record);
  const c = JSON.parse(bytes.toString("utf8")).canonicalDevelopment;
  gate(c && /^[0-9a-f]{40}$/.test(revision) && /^[0-9a-f]{40}$/.test(tree) &&
    c.currentHead === revision && c.currentTree === tree && typeof c.branch === "string",
    "Owner identity is not the exact build source revision");
  gate(/^[A-Za-z0-9][A-Za-z0-9_-]{0,127}$/.test(c.branch), "Owner branch must be a supported simple branch");
  const root = physical(c.checkout), build = physical(buildRoot);
  gate(disjoint(root, build), "Owner canonical source and isolated build checkout must be disjoint");
  gate(physical(git(root,"rev-parse","--show-toplevel")) === root &&
    git(root,"rev-parse","HEAD") === revision && git(root,"rev-parse","HEAD^{tree}") === tree &&
    git(root,"symbolic-ref","--short","HEAD") === c.branch &&
    !git(root,"status","--porcelain=v1","--untracked-files=all") && !git(root,"remote"),
    "Owner canonical source differs, is dirty, or has an unexpected remote");
  const line = (relativeName, expected, max) => {
    const p = physical(join(root, relativeName));
    const m = lstatSync(p);
    gate(m.isFile() && m.size <= max, "Owner revision metadata unsupported");
    const b = readFileSync(p);
    gate(b.length <= max && [expected, expected + "\n", expected + "\r\n"].some(x => b.equals(Buffer.from(x))),
      "Owner revision metadata differs; loose branch required");
  };
  line(".git/HEAD", "ref: refs/heads/" + c.branch, 256);
  line(".git/refs/heads/" + c.branch, revision, 64);
  return { root, revision, tree, branch: c.branch, identitySha256: sha(bytes) };
}
