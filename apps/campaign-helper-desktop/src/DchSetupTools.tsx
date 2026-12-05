import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { createScopedResultGuard } from "./scoped-result-guard";
import {
  verifySiwcReadiness,
  siwcReadinessText,
  type SiwcReadiness,
} from "./SiwcConnectionPanel";

import { DCH_READ_ONLY_TOOLS, DCH_FOUNDRY_STATUS_TOOLS, DCH_OWNER_ENROLLED_STATUS_TOOLS } from "./workspace-native-tool-catalog";

export const DCH_DEBUG_PREVIEW_TOOLS = [
  { name: "dch.workspace_file_read", purpose: "Inspect an allowlisted development file" },
  { name: "dch.workspace_edit_preview", purpose: "Prepare a source edit for separate approval" },
  { name: "dch.test_run_preview", purpose: "Prepare a fixed test for separate approval" },
] as const;

type Provider = "chatgpt-subscription" | "api-key" | "offline";
type ChatProof = "unverified" | "chat-verified" | "tool-verified";
export type ChatToolsSetupProps = Readonly<{
  nativeAvailable: boolean;
  persistenceReady: boolean;
  provider: Provider;
  connectionProof: ChatProof;
  accountRevision: number;
  selfDevToolsEnabled: boolean;
}>;

/** Local capability inventory; never claims the full campaign compiler is installed. */
export function ChatToolsSetup({
  nativeAvailable, persistenceReady, provider, connectionProof, accountRevision, selfDevToolsEnabled,
}: ChatToolsSetupProps) {
  const [readiness, setReadiness] = useState<SiwcReadiness | null>(null);
  const [phase, setPhase] = useState<"idle" | "checking" | "checked" | "unknown">("idle");
  const readinessScope = useRef(createScopedResultGuard());
  const refresh = useCallback(async () => {
    const serial = readinessScope.current.begin();
    if (!nativeAvailable || provider !== "chatgpt-subscription") {
      setReadiness(null);
      setPhase(nativeAvailable ? "idle" : "unknown");
      return;
    }
    setReadiness(null);
    setPhase("checking");
    try {
      const result = verifySiwcReadiness(await invoke<unknown>("siwc_connection_readiness"));
      readinessScope.current.publish(serial, () => {
        setReadiness(result);
        setPhase("checked");
      });
    } catch {
      readinessScope.current.publish(serial, () => {
        setReadiness(null);
        setPhase("unknown");
      });
    }
  }, [nativeAvailable, provider]);
  useEffect(() => {
    const scope = readinessScope.current;
    if (nativeAvailable && provider === "chatgpt-subscription") void refresh();
    else { scope.invalidate(); setReadiness(null); setPhase("idle"); }
    return () => scope.invalidate();
  }, [nativeAvailable, provider, accountRevision, refresh]);

  const toolVerified = provider === "chatgpt-subscription" &&
    nativeAvailable && persistenceReady && connectionProof === "tool-verified";
  return <section className="dch-setup-panel" aria-label="ChatGPT tools and readiness">
    <h3>ChatGPT tools</h3>
    <p>The Campaign Director is intended to create complete campaigns through conversation.
      The native tool connection below is an early, read-only step toward that goal.</p>
    <dl className="dch-setup-summary">
      <div><dt>Connection</dt><dd>{!nativeAvailable ? "Native chat unavailable" :
        provider === "offline" ? "Offline" :
        provider === "api-key" ? "Separate API-key route selected" :
        readiness ? siwcReadinessText(readiness.state) :
        phase === "checking" ? "Checking saved account…" : "Account readiness unknown"}</dd></div>
      <div><dt>Conversation</dt><dd>{persistenceReady ? "Local history available" : "Opening saved history"}</dd></div>
      <div><dt>Native tool call</dt><dd>{toolVerified ?
        "Verified in this session" : "Not verified in this session"}</dd></div>
    </dl>
    <button type="button" onClick={() => void refresh()} disabled={!nativeAvailable || provider !== "chatgpt-subscription" || phase === "checking"}>
      {phase === "checking" ? "Checking account…" : "Check account readiness"}
    </button>
    <p className="dch-setup-note">This check reads nonsecret native account status.
      It does not send a model request, prove plan access, or modify campaign data.</p>
    <details className="dch-setup-disclosure">
      <summary>Implemented read-only status tools ({DCH_READ_ONLY_TOOLS.length})</summary>
      <ul>{DCH_READ_ONLY_TOOLS.map(tool => <li key={tool.name}>
        <code>{tool.name}</code><span>{tool.purpose}</span>
      </li>)}</ul>
      <p>To request one status tool, type Call followed by its exact name in the ChatGPT conversation.
        These descriptions are not live availability evidence. Each request must return the matching native receipt.</p>
    </details>
    <details className="dch-setup-disclosure">
      <summary>Foundry status probes ({DCH_FOUNDRY_STATUS_TOOLS.length})</summary>
      <ul>{DCH_FOUNDRY_STATUS_TOOLS.map(tool => <li key={tool.name}>
        <code>Call {tool.name}</code><span>{tool.purpose}</span>
      </li>)}</ul>
      <p>A native status response does not verify the Foundry peer, selected world, elected GM, or module signature.</p>
    </details>
    <details className="dch-setup-disclosure">
      <summary>Owner-enrolled status probes ({DCH_OWNER_ENROLLED_STATUS_TOOLS.length})</summary>
      <ul>{DCH_OWNER_ENROLLED_STATUS_TOOLS.map(tool => <li key={tool.name}>
        <code>Call {tool.name}</code><span>{tool.purpose}</span>
      </li>)}</ul>
      <p>Configuration and authorization must be verified by the native tool boundary. These probes grant no new access.</p>
    </details>
    <details className="dch-setup-disclosure">
      <summary>Development-only preview tools ({DCH_DEBUG_PREVIEW_TOOLS.length})</summary>
      <p>{selfDevToolsEnabled ?
        "Available in this isolated development configuration; all changes still require review." :
        "Not enabled in this session."}</p>
      <ul>{DCH_DEBUG_PREVIEW_TOOLS.map(tool => <li key={tool.name}>
        <code>{tool.name}</code><span>{tool.purpose}</span>
      </li>)}</ul>
    </details>
    <div className="dch-setup-planned">
      <strong>Not yet installed</strong>
      <p>Automatic generation of complete maps, artwork, Actors, Items, Regions, puzzles,
        and Foundry deployment is the product goal, not a capability of today's read-only chat tools.</p>
    </div>
  </section>;
}

export type LocalDiagnosticsReceipt = Readonly<{
  status: "PASS" | "BLOCKED";
  projectId: string | null;
  documentId: string;
  revision: number;
  projectedEntities: number;
  originParity: boolean;
  validationErrors: readonly string[];
  noWrite: true;
}>;

export type SceneDiagnosticsProps = Readonly<{
  campaignName: string;
  projectId: string | null;
  projectDirty: boolean;
  sceneName: string;
  sceneId: string;
  revision: number;
  entityCount: number;
  validationErrors: readonly string[];
  nativeChatAvailable: boolean;
  conversationReady: boolean;
  chatProof: ChatProof;
  lastCheck: LocalDiagnosticsReceipt | null;
  onRunLocalCheck: () => void;
}>;


export type SafeSceneDiagnosticsSummary = Readonly<{
  projectSaved: boolean;
  projectDirty: boolean;
  sceneRevision: number;
  entityCount: number;
  validationIssueCount: number;
  nativeChatAvailable: boolean;
  conversationReady: boolean;
  chatProof: "unverified" | "chat-verified" | "tool-verified";
  localCheck: "NOT_RUN" | "STALE" | "PASS" | "BLOCKED";
}>;

/** Deliberately omits campaign names, IDs, raw validation text and all credentials. */
export function buildSafeSceneDiagnosticsReport(summary: SafeSceneDiagnosticsSummary): string {
  return JSON.stringify({
    schemaVersion: "dicebox.local-diagnostics.v1",
    scope: "local-only",
    campaignSaved: summary.projectSaved,
    unsavedChanges: summary.projectDirty,
    sceneRevision: summary.sceneRevision,
    entityCount: summary.entityCount,
    validationIssueCount: summary.validationIssueCount,
    nativeChatAvailable: summary.nativeChatAvailable,
    conversationReady: summary.conversationReady,
    toolCallVerified: summary.chatProof === "tool-verified",
    localSceneCheck: summary.localCheck,
    liveFoundryVerified: false,
    automaticRepairVerified: false,
    noFoundryWrite: true,
  }, null, 2);
}

/** Fast read-only health screen. No Foundry session, network check, or repair claim. */
export function SceneDiagnostics({
  campaignName, projectId, projectDirty, sceneName, sceneId, revision, entityCount,
  validationErrors, nativeChatAvailable, conversationReady, chatProof, lastCheck, onRunLocalCheck,
}: SceneDiagnosticsProps) {
  const current = lastCheck?.noWrite === true && lastCheck.projectId === projectId &&
    lastCheck.documentId === sceneId && lastCheck.revision === revision &&
    lastCheck.projectedEntities === entityCount &&
    lastCheck.validationErrors.length === validationErrors.length &&
    lastCheck.validationErrors.every((issue, index) => issue === validationErrors[index]);
  const [copyStatus, setCopyStatus] = useState<"idle" | "copied" | "unavailable">("idle");
  const report = buildSafeSceneDiagnosticsReport({
    projectSaved: projectId !== null, projectDirty, sceneRevision: revision, entityCount,
    validationIssueCount: validationErrors.length, nativeChatAvailable, conversationReady,
    chatProof, localCheck: !lastCheck ? "NOT_RUN" : !current ? "STALE" : lastCheck.status,
  });
  async function copyReport() {
    try { await navigator.clipboard.writeText(report); setCopyStatus("copied"); }
    catch { setCopyStatus("unavailable"); }
  }
  return <section className="dch-setup-panel dch-scene-health" aria-label="Local scene diagnostics">
    <h3>Diagnostics</h3>
    <p>Check this workspace without changing it. Automatic repair and live Foundry checks
      require separate backend workflows.</p>
    <dl className="dch-setup-summary">
      <div><dt>Campaign</dt><dd>{projectId ? campaignName : "Unsaved sample workspace"}</dd></div>
      <div><dt>Scene</dt><dd>{sceneName} · revision {revision}</dd></div>
      <div><dt>Entities</dt><dd>{entityCount}</dd></div>
      <div><dt>Saved changes</dt><dd>{!projectId ? "Not a saved campaign" :
        projectDirty ? "Unsaved edits" : "No pending edits"}</dd></div>
      <div><dt>Scene schema</dt><dd>{validationErrors.length === 0 ?
        "Valid" : validationErrors.length + " validation issue(s)"}</dd></div>
      <div><dt>ChatGPT</dt><dd>{!nativeChatAvailable ? "Native connection unavailable" :
        !conversationReady ? "Conversation not ready" :
        chatProof === "tool-verified" ? "Native tool verified in this session" :
        chatProof === "chat-verified" ? "Reply verified; tool unverified" :
        "Live connection not verified"}</dd></div>
    </dl>
    <button type="button" onClick={onRunLocalCheck}>Run local scene check</button>
    <button type="button" onClick={() => void copyReport()}>Copy safe diagnostics</button>
    <output aria-live="polite">{copyStatus === "copied" ? "Sanitized diagnostics copied." :
      copyStatus === "unavailable" ? "Clipboard unavailable; expand the report below to copy manually." : ""}</output>
    <details className="dch-setup-disclosure"><summary>Preview sanitized diagnostic report</summary>
      <pre style={{whiteSpace:"pre-wrap",overflowWrap:"anywhere"}}>{report}</pre>
    </details>
    <output aria-live="polite">{!lastCheck ? "No check run in this session." :
      !current ? "Previous check is stale; rerun for the current scene." :
      lastCheck.status === "PASS" ? "Local scene check passed. No data changed." :
      "Local scene check found a problem. No data changed."}</output>
    {current && lastCheck && <details className="dch-setup-disclosure">
      <summary>Check details</summary>
      <p>Reference-fixture AI/human command parity: {lastCheck.originParity ? "pass" : "blocked"}.
        Projected entities: {lastCheck.projectedEntities}. Native Foundry was not tested.</p>
    </details>}
    {validationErrors.length > 0 && <details className="dch-setup-disclosure">
      <summary>Validation issues ({validationErrors.length})</summary>
      <ol>{validationErrors.map((error, index) => <li key={index}>{error}</li>)}</ol>
    </details>}
  </section>;
}