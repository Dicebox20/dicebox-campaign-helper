import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { fileURLToPath, URL } from "node:url";

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

const appRoot = fileURLToPath(new URL(".", import.meta.url));
const packageVersion: string = JSON.parse(readFileSync(new URL("./package.json", import.meta.url), "utf8")).version;
function sourceIdentity() {
  try {
    const git = (args: string[]) => execFileSync("git", ["-C", appRoot, ...args], {
      encoding: "utf8", timeout: 5000, stdio: ["ignore", "pipe", "ignore"],
      env: { ...process.env, GIT_OPTIONAL_LOCKS: "0" },
    }).trim();
    const revision = git(["rev-parse", "--verify", "HEAD"]);
    if (!/^[0-9a-f]{40}$|^[0-9a-f]{64}$/.test(revision)) throw new Error("Invalid revision");
    const status = git(["status", "--porcelain=v1", "--untracked-files=normal"]);
    return { sourceRevision: revision, checkoutState: status ? "modified" : "clean" };
  } catch {
    return { sourceRevision: null, checkoutState: "unknown" };
  }
}
const host = process.env.TAURI_DEV_HOST;

export default defineConfig(({ command }) => ({
  define: { __DCH_BUILD_IDENTITY__: JSON.stringify({ packageVersion, ...sourceIdentity(), frontendMode: command }) },
  plugins: [react()],
  resolve: {
    alias: {
      "@dicebox/scene": fileURLToPath(new URL("../../packages/dicebox-scene/src/index.ts", import.meta.url)),
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || "127.0.0.1",
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_*"],
  build: {
    target: "chrome105",
    minify: process.env.TAURI_ENV_DEBUG ? false : "esbuild",
    sourcemap: Boolean(process.env.TAURI_ENV_DEBUG),
  },
}));
