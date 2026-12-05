/** Source-aligned descriptions of implemented, explicit native status probes.
 * This catalog is not a live provider advertisement or a permission grant.
 * The native backend selects and authorizes the actual function call. */
export const DCH_READ_ONLY_TOOLS = [
  { name: "dch.runtime_status", operation: "dicebox.development.runtime-status", purpose: "Native application identity and version" },
  { name: "dch.workspace_snapshot", operation: "dicebox.workspace.snapshot", purpose: "Current editor context, supplied by the UI" },
  { name: "dch.project_brief", operation: "dicebox.project.brief", purpose: "Fixed local roadmap excerpt; not a live campaign read" },
  { name: "dch.saved_project_catalog", operation: "dicebox.project.saved-catalog", purpose: "Saved campaigns in the native store" },
  { name: "dch.saved_scene_summary", operation: "dicebox.scene.saved-summary", purpose: "Metadata for the selected saved scene" },
] as const;
export const DCH_FOUNDRY_STATUS_TOOLS = [
  { name: "dch_foundry.dbx_foundry_bridge_status", operation: "dicebox.foundry.bridge-status", purpose: "Bounded read of local bridge status" },
  { name: "dch_foundry.dbx_foundry_harness_status", operation: "dicebox.foundry.harness-status", purpose: "Bounded read of local harness status" },
  { name: "dch_foundry.dbx_foundry_helper_readiness", operation: "dicebox.foundry.helper-readiness", purpose: "Bounded read of helper status; not a readiness attestation" },
] as const;
export const DCH_OWNER_ENROLLED_STATUS_TOOLS = [
  { name: "dch.git_status_read", operation: "dicebox.development.git-status-read", purpose: "Tracked change counts from the enrolled source checkout" },
  { name: "dch.bridge_status_read", operation: "dicebox.development.bridge-status-read", purpose: "Redacted status of the enrolled Bridge peer" },
  { name: "dch.bridge_project_context", operation: "dicebox.development.bridge-project-context", purpose: "Explicitly granted task metadata; not execution authority" },
  { name: "dch.fixed_build_status_read", operation: "dicebox.development.fixed-build-status-read", purpose: "Exact pinned compiler receipt; not build execution" },
] as const;

const runtimeChecks = new Set(["tools check","tool check","check tools","check available tools",
  "what tools are available","what tools do you have","which tools are available",
  "do you have access to dch tools","check dch tool availability"]);
const normalized = (intent: string) => intent.trim().replaceAll("`","").toLowerCase();

/** Match the exact documented single-call commands and native runtime/Foundry
 * probe phrases. Do not interpret arbitrary conversation or inspection chains. */
export function expectedNativeStatusOperation(intent: string): string | null {
  const prompt = normalized(intent);
  if (runtimeChecks.has(prompt.replace(/[?!.]+$/, "").trim()) ||
      /^(call|invoke) dch\.runtime_status(?:\s|$)/.test(prompt))
    return DCH_READ_ONLY_TOOLS[0].operation;
  for (const tool of DCH_FOUNDRY_STATUS_TOOLS) {
    for (const verb of ["call", "check", "read", "invoke"]) {
      const prefix = verb + " " + tool.name;
      if (prompt === prefix || (prompt.startsWith(prefix) && /^\s/.test(prompt.slice(prefix.length))))
        return tool.operation;
    }
  }
  for (const tool of [...DCH_READ_ONLY_TOOLS, ...DCH_OWNER_ENROLLED_STATUS_TOOLS]) {
    if (intent.trim().toLowerCase() === "call " + tool.name) return tool.operation;
  }
  return null;
}

export function requireRequestedNativeStatus(intent: string, receipt: Readonly<{
  toolsUsed: boolean; toolReceipt?: Readonly<{ operation: string }> | null; toolReceipts?: readonly unknown[];
}>): void {
  const expected = expectedNativeStatusOperation(intent);
  if (expected === null) return;
  if (!receipt.toolsUsed || receipt.toolReceipt?.operation !== expected ||
      receipt.toolReceipts !== undefined) {
    throw new Error("SIWC_EXPECTED_NATIVE_STATUS_RECEIPT_MISMATCH");
  }
}
