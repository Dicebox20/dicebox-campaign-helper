// Project every verified native receipt, not merely the legacy final tool receipt.
// Citation projection has no tool execution or approval authority.
import type { CampaignDirectorCitation } from "../../../packages/dicebox-director/src/conversation";
import { verifyWorkspaceChatReceipt, type WorkspaceChatReceipt, type WorkspaceChatContext } from "./workspace-chat";
import { fixedBuildCitationLabel } from "./fixed-build-status";
import { foundryStatusCitationLabel } from "./workspace-foundry-status";

type Tool = NonNullable<WorkspaceChatReceipt["toolReceipt"]>;
function citationForTool(tool: Tool, citationSequence: string): readonly CampaignDirectorCitation[] {
  const projected: readonly CampaignDirectorCitation[] | null =
    tool.operation === "dicebox.development.runtime-status" ? [{
  citationId: "dbx:citation:native-runtime-" + citationSequence,
  recordId: "dch:runtime:" + tool.pid,
  sourceId: "native-tauri-process",
  label: "Verified DCH runtime (PID " + tool.pid + ")",
}] : (tool.operation === "dicebox.foundry.bridge-status" ||
      tool.operation === "dicebox.foundry.harness-status" ||
      tool.operation === "dicebox.foundry.helper-readiness") ? [{
  citationId: "dbx:citation:foundry-status-" + citationSequence,
  recordId: "dch:foundry:status:" + citationSequence,
  sourceId: tool.source,
  label: foundryStatusCitationLabel(tool),
}] : tool.operation === "dicebox.development.fixed-build-status-read" ? [{
  citationId: "dbx:citation:fixed-build-status-" + citationSequence,
  recordId: "dch:selfdev:fixed-build-status:" + citationSequence,
  sourceId: "native-owner-pinned-fixed-build-receipt",
  label: fixedBuildCitationLabel(tool),
}] : tool.operation === "dicebox.development.bridge-project-context" ? [{
  citationId: "dbx:citation:bridge-project-context-" + citationSequence,
  recordId: "dch:selfdev:bridge-project-context:" + citationSequence,
  sourceId: "native-owner-enrolled-loopback-bridge-context",
  label: "Scoped Bridge project task metadata (recorded claims only; no execution authority)",
}] : tool.operation === "dicebox.development.bridge-status-read" ? [{
  citationId: "dbx:citation:local-bridge-status-" + citationSequence,
  recordId: "dch:selfdev:local-bridge-status:" + citationSequence,
  sourceId: "native-owner-enrolled-loopback-bridge-status",
  label: tool.safeOperation
    ? "Authenticated local Bridge status (journal intact; caller and delivery unverified)"
    : "Authenticated local Bridge status (unsafe journal; do not dispatch)",
}] : tool.operation === "dicebox.development.git-status-read" ? [{
  citationId: "dbx:citation:git-status-" + citationSequence,
  recordId: "dch:selfdev:git-status:" + citationSequence,
  sourceId: tool.status === "PASS" ? "native-pinned-git-read-only" : "native-git-status-unavailable",
  label: tool.status === "PASS"
    ? "Verified DCH tracked Git status (no filenames; read-only)"
    : "Native DCH Git status unavailable (" + tool.reason + ")",
}] : tool.operation === "dicebox.development.foreman-inbox" ? [{
  citationId: "dbx:citation:foreman-inbox-" + citationSequence,
  recordId: "dch:foreman:" + tool.messageId,
  sourceId: "debug-local-hmac-mailbox",
  label: "Verified Foreman relay (" + tool.messageId.slice(0, 8) + ")",
}] : tool.operation === "dicebox.workspace.snapshot" ? [{
  citationId: "dbx:citation:workspace-" + citationSequence,
  recordId: "dch:workspace:" + citationSequence,
  sourceId: "ui-supplied-workspace-context",
  label: "DCH workspace snapshot (UI-supplied; not a live scene reread)",
}] : tool.operation === "dicebox.project.brief" ? [{
  citationId: "dbx:citation:roadmap-" + citationSequence,
  recordId: "dch:roadmap:" + citationSequence,
  sourceId: "fixed-foundation-roadmap-reference",
  label: "DCH project brief (local reference; current state unverified)",
}] : tool.operation === "dicebox.project.saved-catalog" ? [{
  citationId: "dbx:citation:saved-projects-" + citationSequence,
  recordId: "dch:saved-project-catalog:" + citationSequence,
  sourceId: "native-dch-persisted-project-store",
  label: "Saved DCH project catalog (native store; not live Foundry)",
}] : tool.operation === "dicebox.development.workspace-file-read" ? [{
  citationId: "dbx:citation:selfdev-read-" + citationSequence,
  recordId: "dch:selfdev:read:" + citationSequence,
  sourceId: "native-debug-workspace-file",
  label: "Verified DCH source file read (isolated debug workspace)",
}] : tool.operation === "dicebox.development.build-preview" ? [{
  citationId: "dbx:citation:build-preview-" + citationSequence,
  recordId: "dch:selfdev:build-preview:" + citationSequence,
  sourceId: "native-owner-enrolled-source-inventory",
  label: "DCH disposable build preview ONLY (not executed or approved)",
}] : tool.operation === "dicebox.development.build-source-inventory" ? [{
  citationId: "dbx:citation:build-inventory-" + citationSequence,
  recordId: "dch:selfdev:build-inventory:" + citationSequence,
  sourceId: "native-owner-enrolled-checkout",
  label: "DCH build source sample (not a build or promotion receipt)",
}] : tool.operation === "dicebox.development.workspace-file-read-range" ? [{
  citationId: "dbx:citation:selfdev-range-" + citationSequence,
  recordId: "dch:selfdev:range:" + citationSequence,
  sourceId: "native-owner-enrolled-workspace-range",
  label: "Verified DCH source range (owner-enrolled workspace)",
}] : tool.operation === "dicebox.development.test-run-preview" ? [{
  citationId: "dbx:citation:test-run-preview-" + citationSequence,
  recordId: "dch:selfdev:test-preview:" + citationSequence,
  sourceId: "native-debug-test-allowlist",
  label: "DCH test preview ONLY (not executed; approval required)",
}] : tool.operation === "dicebox.development.workspace-edit-preview" ? [{
  citationId: "dbx:citation:selfdev-preview-" + citationSequence,
  recordId: "dch:selfdev:preview:" + citationSequence,
  sourceId: tool.source,
  label: "DCH source edit preview ONLY (not applied; approval required)",
}] : tool.operation === "dicebox.scene.saved-summary" ? [{
  citationId: "dbx:citation:saved-scene-" + citationSequence,
  recordId: "dch:saved-scene:" + citationSequence,
  sourceId: "native-dch-persisted-project-store",
  label: "Saved DCH scene summary (native store; unsaved UI edits excluded)",
}] : null;
  if (!projected) throw new Error("No advisory citation mapping for this verified native tool.");
  return projected;
}
export function workspaceChatCitations(value: unknown, sequence: number, context?: WorkspaceChatContext): readonly CampaignDirectorCitation[] {
  if (!Number.isSafeInteger(sequence) || sequence < 0) throw new Error("Invalid native chat citation sequence.");
  const verified=verifyWorkspaceChatReceipt(value,context);
  if (!verified.toolsUsed || !verified.toolReceipt) return [];
  const receipts=verified.toolReceipts ?? [verified.toolReceipt];
  return receipts.flatMap((item,index)=>{
    // Reuse the existing strict verifier; do not cast model-provided array elements.
    const tool=verifyWorkspaceChatReceipt({...verified,toolReceipts:undefined,toolReceipt:item},context).toolReceipt;
    if (!tool) throw new Error("Missing verified native tool receipt.");
    const id=receipts.length===1?String(sequence):String(sequence)+"-"+String(index+1);
    return citationForTool(tool,id);
  });
}
