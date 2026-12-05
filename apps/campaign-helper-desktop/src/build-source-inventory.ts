import { invoke } from "@tauri-apps/api/core";

/** Fixed native inventory sample: not a Git-clean snapshot, build preview or promotion receipt. */
export const BUILD_SOURCE_INVENTORY_PATHS = [
  "apps/campaign-helper-desktop/src-tauri/Cargo.toml",
  "apps/campaign-helper-desktop/src-tauri/src/lib.rs",
  "apps/campaign-helper-desktop/src-tauri/src/siwc_test_runner.rs",
  "apps/campaign-helper-desktop/src-tauri/src/siwc_workspace_edits.rs",
  "apps/campaign-helper-desktop/src/App.tsx",
  "apps/campaign-helper-desktop/src/ChatPanel.tsx",
  "apps/campaign-helper-desktop/src/DevelopmentReviewBubble.tsx",
  "package.json",
] as const;

export type DchBuildSourceInventory = Readonly<{
  operation: "dicebox.development.build-source-inventory";
  status: "SOURCE_INVENTORY_ONLY";
  source: "native-owner-enrolled-checkout";
  noWrite: true;
  buildExecuted: false;
  ownerBuildApprovalRequired: true;
  promotionEligible: false;
  candidateDigest: null;
  sourceGitHead: null;
  sourceGitTree: null;
  dirtyState: "NOT_VERIFIED";
  scope: "fixed-allowlisted-files-not-whole-checkout";
  sampleDigest: string;
  files: readonly Readonly<{relativePath: string; sha256: string; bytes: number}>[];
  foundryWritesVerified: false;
}>;

const fields = [
  "operation", "status", "source", "noWrite", "buildExecuted",
  "ownerBuildApprovalRequired", "promotionEligible", "candidateDigest",
  "sourceGitHead", "sourceGitTree", "dirtyState", "scope",
  "sampleDigest", "files", "foundryWritesVerified",
] as const;
const fileFields = ["relativePath", "sha256", "bytes"] as const;
const digest = /^[a-f0-9]{64}$/;
const record = (v: unknown): Record<string, unknown> | null =>
  typeof v === "object" && v !== null && !Array.isArray(v)
    ? v as Record<string, unknown> : null;
const exact = (obj: Record<string, unknown>, keys: readonly string[]) =>
  Object.keys(obj).length === keys.length &&
  Object.keys(obj).every(k => keys.includes(k));

/** All claims in this receipt must be checked before rendering as native evidence. */
export function verifyDchBuildSourceInventory(raw: unknown): DchBuildSourceInventory {
  const receipt = record(raw);
  if (!receipt || !exact(receipt, fields) ||
      receipt.operation !== "dicebox.development.build-source-inventory" ||
      receipt.status !== "SOURCE_INVENTORY_ONLY" ||
      receipt.source !== "native-owner-enrolled-checkout" ||
      receipt.noWrite !== true || receipt.buildExecuted !== false ||
      receipt.ownerBuildApprovalRequired !== true ||
      receipt.promotionEligible !== false || receipt.candidateDigest !== null ||
      receipt.sourceGitHead !== null || receipt.sourceGitTree !== null ||
      receipt.dirtyState !== "NOT_VERIFIED" ||
      receipt.scope !== "fixed-allowlisted-files-not-whole-checkout" ||
      receipt.foundryWritesVerified !== false ||
      typeof receipt.sampleDigest !== "string" || !digest.test(receipt.sampleDigest) ||
      !Array.isArray(receipt.files) ||
      receipt.files.length !== BUILD_SOURCE_INVENTORY_PATHS.length) {
    throw new Error("Build source inventory is not an exact read-only native receipt.");
  }
  for (let i = 0; i < BUILD_SOURCE_INVENTORY_PATHS.length; i++) {
    const entry = record(receipt.files[i]);
    if (!entry || !exact(entry, fileFields) ||
        entry.relativePath !== BUILD_SOURCE_INVENTORY_PATHS[i] ||
        typeof entry.sha256 !== "string" || !digest.test(entry.sha256) ||
        !Number.isSafeInteger(entry.bytes) || Number(entry.bytes) > 2_000_000 ||
        Number(entry.bytes) < 0) {
      throw new Error("Native inventory returned an unknown or invalid source file.");
    }
  }
  return receipt as DchBuildSourceInventory;
}

/** Explicit owner-facing read action only. Does not confer AI build or shell authority. */
export async function inspectDchBuildSourceInventory(): Promise<DchBuildSourceInventory> {
  if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
    throw new Error("Build inventory requires the installed DCH desktop application.");
  }
  return verifyDchBuildSourceInventory(await invoke("inspect_siwc_build_inputs"));
}
