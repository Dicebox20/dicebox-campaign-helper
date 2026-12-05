import { invoke } from "@tauri-apps/api/core";
import { requireRequestedNativeStatus } from "./workspace-native-tool-catalog";
import { verifyWorkspaceFoundryStatusReceipt, type WorkspaceFoundryStatusReceipt } from "./workspace-foundry-status";
import { verifyWorkspaceFixedBuildStatusReceipt, type WorkspaceFixedBuildStatusReceipt } from "./fixed-build-status";
import { verifyDchBuildSourceInventory, type DchBuildSourceInventory } from "./build-source-inventory";
export type DchBuildPreviewReceipt = Readonly<{
  operation:"dicebox.development.build-preview";status:"PASS";previewStatus:"NO_WRITE_ONLY";
  source:"native-owner-enrolled-source-inventory";schemaVersion:"dch.build-preview.v1";
  suiteId:"selfdev-contracts"|"usability-shell";buildProfile:"disposable-debug";
  requestSha256:string;sourceSampleSha256:string;sourceGitHead:null;sourceGitTree:null;
  dirtyState:"NOT_VERIFIED";writerLease:"NOT_VERIFIED";noWrite:true;noFoundryWrite:true;
  buildExecuted:false;ownerApproved:false;requiresOwnerApproval:true;promotionEligible:false;foundryWritesVerified:false;
}>;

/** Recovery status is a native journal advisory, not a model tool or authorization. */
export type WorkspaceRecoveryStatusReceipt = Readonly<{
  operation:"dicebox.development.workspace-recovery-status";
  status:"UNAVAILABLE"|"HOLD"|"CLEAR";
  reasonCode:"JOURNAL_NOT_CONFIGURED"|"JOURNAL_UNVERIFIED"|"RECOVERY_REQUIRED"|"NO_PENDING_TRANSACTION";
  noWrite:true; automaticRecoveryAuthorized:false; ownerApprovalRequired:true;
}>;
/** Require precisely the native six-field no-write status, including status/reason correspondence. */
export function verifyWorkspaceRecoveryStatusReceipt(value:unknown):WorkspaceRecoveryStatusReceipt {
  const bad=()=>new Error("Workspace recovery status native advisory was not verified; status unknown.");
  if(typeof value!=="object"||value===null||Array.isArray(value))throw bad();
  const r=value as Record<string,unknown>;
  const keys=["operation","status","reasonCode","noWrite","automaticRecoveryAuthorized","ownerApprovalRequired"];
  const actual=Reflect.ownKeys(r);
  if(actual.length!==keys.length || !keys.every(k=>Object.prototype.hasOwnProperty.call(r,k)) ||
      actual.some(k=>typeof k!=="string"||!keys.includes(k)) ||
      r.operation!=="dicebox.development.workspace-recovery-status" ||
      r.noWrite!==true || r.automaticRecoveryAuthorized!==false || r.ownerApprovalRequired!==true ||
      !((r.status==="UNAVAILABLE" && r.reasonCode==="JOURNAL_NOT_CONFIGURED") ||
        (r.status==="HOLD" && (r.reasonCode==="JOURNAL_UNVERIFIED" || r.reasonCode==="RECOVERY_REQUIRED")) ||
        (r.status==="CLEAR" && r.reasonCode==="NO_PENDING_TRANSACTION")))throw bad();
  return Object.freeze({
    operation:"dicebox.development.workspace-recovery-status",
    status:r.status,reasonCode:r.reasonCode,noWrite:true,
    automaticRecoveryAuthorized:false,ownerApprovalRequired:true
  }) as WorkspaceRecoveryStatusReceipt;
}
/** Explicit owner-trigger only; never poll or attach to a chat/model tool or unrelated button. */
export async function inspectWorkspaceRecoveryStatus():Promise<WorkspaceRecoveryStatusReceipt> {
  if(typeof window==="undefined" || !("__TAURI_INTERNALS__" in window))
    throw new Error("Recovery status inspection requires an owner-enrolled DCH desktop native context.");
  const response:unknown=await invoke("inspect_siwc_workspace_recovery_status");
  return verifyWorkspaceRecoveryStatusReceipt(response);
}
/** Fixed copy suitable ONLY for existing workspace status text after an explicit refresh. */
export function formatWorkspaceRecoveryStatusAdvisory(value:unknown):string {
  const r=verifyWorkspaceRecoveryStatusReceipt(value);
  switch(r.status){
    case "UNAVAILABLE":
      return "Recovery status UNAVAILABLE (JOURNAL_NOT_CONFIGURED): journal not configured. Read-only advisory; no recovery or edit authority.";
    case "HOLD":
      return r.reasonCode==="JOURNAL_UNVERIFIED"
        ? "Recovery status HOLD (JOURNAL_UNVERIFIED): journal unverified. Manual review required; automatic recovery prohibited."
        : "Recovery status HOLD (RECOVERY_REQUIRED): manual recovery assessment required. No automatic recovery or edit authority.";
    case "CLEAR":
      return "Recovery status CLEAR (NO_PENDING_TRANSACTION): no pending transaction reported. This does not prove recovery, source integrity, writer authority, or permission to edit.";
  }
}

/** Present native write failures without upgrading a denial to a no-write proof.
 * Only exact audited pre-swap native error codes are recognizable as *reported*
 * denials. They are still not authenticated source rereads or proof the file
 * remains unchanged: an independent writer or uncertain transport may exist.
 */
export type WorkspaceWriteFailurePresentation=Readonly<{
  operation:"apply"|"rollback";
  outcome:"NATIVE_DENIAL_REPORTED"|"OUTCOME_UNKNOWN";
  nativeDenialCode:string|null;
  noWriteProof:"NOT_ESTABLISHED";
  sourceUnchanged:"NOT_VERIFIED";
  statusText:string;
}>;
const workspaceApplyDenialCodes=new Set([
  "DCH_SELFDEV_APPROVAL_INVALID","DCH_SELFDEV_NO_PENDING_PROPOSAL",
  "DCH_SELFDEV_ROOT_CHANGED","DCH_SELFDEV_CONCURRENT_EDIT_DENIED"
]);
const workspaceRollbackDenialCodes=new Set([
  "DCH_SELFDEV_ROLLBACK_INVALID","DCH_SELFDEV_NO_ROLLBACK_AVAILABLE",
  "DCH_SELFDEV_ROOT_CHANGED","DCH_SELFDEV_ROLLBACK_CONCURRENT_EDIT_DENIED",
  "DCH_SELFDEV_ROLLBACK_SOURCE_INTEGRITY_FAILED"
]);
/** Unknown or non-exact errors NEVER prove that a write did not occur.
 * Includes failed native replies, transport timeouts and receipt-verifier errors.
 */
export function describeWorkspaceWriteFailure(
  operation:"apply"|"rollback", error:unknown,
):WorkspaceWriteFailurePresentation {
  const raw=typeof error==="string" ? error :
    error instanceof Error ? error.message : "";
  const candidates=operation==="apply" ? workspaceApplyDenialCodes : workspaceRollbackDenialCodes;
  const nativeDenialCode=candidates.has(raw) ? raw : null;
  const outcome=nativeDenialCode===null ? "OUTCOME_UNKNOWN" : "NATIVE_DENIAL_REPORTED";
  const part=nativeDenialCode===null
    ? "OUTCOME UNKNOWN: no verified native completion or source-byte evidence."
    : "NATIVE DENIAL REPORTED ("+nativeDenialCode+"): a rejection code was returned, not independently verified source state.";
  const label=operation==="apply"?"Workspace edit":"Undo";
  return Object.freeze({
    operation,outcome,nativeDenialCode,
    noWriteProof:"NOT_ESTABLISHED" as const,
    sourceUnchanged:"NOT_VERIFIED" as const,
    statusText:label+" "+part+
      " NO-WRITE PROOF NOT ESTABLISHED; source unchanged NOT VERIFIED."+
      " Check exact native source bytes/SHA and recovery state; do not retry this one-use token."
  });
}

/** App-owned chat contract: only one explicitly routed native read-only status tool, never shell or filesystem authority. */
export type WorkspaceChatMessage = Readonly<{ role: "user" | "assistant"; content: string }>;
export type WorkspaceChatContext = Readonly<{
  projectId: string;
  sceneId: string;
  sceneRevision: number;
  sceneCount: number;
  entityCount: number;
}>;
type WorkspaceSelfDevSource = "native-debug-workspace-file" | "native-owner-enrolled-workspace-range";
export type WorkspaceBridgeProjectContextReceipt = Readonly<{
  schemaVersion:"dch.bridge-context.v1";operation:"dicebox.development.bridge-project-context";status:"PASS";
  source:"scoped-local-bridge-project-registry";nativeSource:"native-owner-enrolled-loopback-bridge-context";
  grantId:string;projectKey:string;projectVersion:number;snapshotSequence:number;access:"reader";
  tasks:readonly Readonly<{taskId:string;title:string;status:"planned"|"in_progress"|"blocked"|"implemented"|"verified"|"completed";hasBlocker:boolean;evidenceCount:number}>[];
  recordedClaimsOnly:true;untrustedText:true;noMessageBodies:true;noWrite:true;noShell:true;noSend:true;
  foremanAuthorityGranted:false;partnerDeliveryVerified:false;contextSha256:string;pinnedLocalPeer:true;authenticatedReadCompleted:true;
}>;
export function verifyWorkspaceBridgeProjectContextReceipt(value:unknown):WorkspaceBridgeProjectContextReceipt {
  const bad=()=>new Error("Scoped Bridge project context receipt failed strict native provenance validation.");
  if(typeof value!=="object"||value===null||Array.isArray(value))throw bad();
  const r=value as Record<string,unknown>;
  const keys=["schemaVersion","operation","status","source","nativeSource","grantId","projectKey","projectVersion","snapshotSequence","access","tasks","recordedClaimsOnly","untrustedText","noMessageBodies","noWrite","noShell","noSend","foremanAuthorityGranted","partnerDeliveryVerified","contextSha256","pinnedLocalPeer","authenticatedReadCompleted"];
  const id=(v:unknown)=>typeof v==="string"&&/^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$/.test(v);
  const integer=(v:unknown,min:number,max:number)=>typeof v==="number"&&Number.isSafeInteger(v)&&v>=min&&v<=max;
  if(Object.keys(r).length!==keys.length||!keys.every(k=>Object.prototype.hasOwnProperty.call(r,k))||
    r.schemaVersion!=="dch.bridge-context.v1"||r.operation!=="dicebox.development.bridge-project-context"||r.status!=="PASS"||
    r.source!=="scoped-local-bridge-project-registry"||r.nativeSource!=="native-owner-enrolled-loopback-bridge-context"||
    !id(r.grantId)||!id(r.projectKey)||!integer(r.projectVersion,1,Number.MAX_SAFE_INTEGER)||!integer(r.snapshotSequence,1,Number.MAX_SAFE_INTEGER)||
    r.access!=="reader"||!Array.isArray(r.tasks)||r.tasks.length<1||r.tasks.length>16||
    !["recordedClaimsOnly","untrustedText","noMessageBodies","noWrite","noShell","noSend","pinnedLocalPeer","authenticatedReadCompleted"].every(k=>r[k]===true)||
    r.foremanAuthorityGranted!==false||r.partnerDeliveryVerified!==false||typeof r.contextSha256!=="string"||!/^[a-f0-9]{64}$/.test(r.contextSha256))throw bad();
  let last="";
  for(const task of r.tasks){
    if(typeof task!=="object"||task===null||Array.isArray(task))throw bad();
    const t=task as Record<string,unknown>;
    const tk=["taskId","title","status","hasBlocker","evidenceCount"];
    if(Object.keys(t).length!==tk.length||!tk.every(k=>Object.prototype.hasOwnProperty.call(t,k))||
      !id(t.taskId)||String(t.taskId)<=last||typeof t.title!=="string"||Array.from(t.title).length<1||Array.from(t.title).length>240||
      !["planned","in_progress","blocked","implemented","verified","completed"].includes(String(t.status))||typeof t.status!=="string"||
      typeof t.hasBlocker!=="boolean"||!integer(t.evidenceCount,0,50))throw bad();
    last=String(t.taskId);
  }
  return r as WorkspaceBridgeProjectContextReceipt;
}
export type WorkspaceLocalBridgeStatusReceipt = Readonly<{
  operation:"dicebox.development.bridge-status-read";status:"PASS";source:"native-owner-enrolled-loopback-bridge-status";
  authenticatedReadCompleted:true;pinnedLocalPeer:true;journalIntegrityOk:boolean;safeOperation:boolean;
  responseSha256:string;dchCallerEnrolled:false;foremanAuthorityGranted:false;partnerDeliveryVerified:false;
  noWrite:true;noShell:true;noSend:true;
}>;
export function verifyWorkspaceLocalBridgeStatusReceipt(value:unknown):WorkspaceLocalBridgeStatusReceipt {
  const bad=()=>new Error("Local Bridge status receipt failed strict native provenance validation.");
  if(typeof value!=="object"||value===null||Array.isArray(value))throw bad();
  const r=value as Record<string,unknown>;
  const keys=["operation","status","source","authenticatedReadCompleted","pinnedLocalPeer","journalIntegrityOk","safeOperation",
    "responseSha256","dchCallerEnrolled","foremanAuthorityGranted","partnerDeliveryVerified","noWrite","noShell","noSend"];
  if(Object.keys(r).length!==keys.length||!keys.every(k=>Object.prototype.hasOwnProperty.call(r,k))||
    r.operation!=="dicebox.development.bridge-status-read"||r.status!=="PASS"||
    r.source!=="native-owner-enrolled-loopback-bridge-status"||r.authenticatedReadCompleted!==true||r.pinnedLocalPeer!==true||
    typeof r.journalIntegrityOk!=="boolean"||r.safeOperation!==r.journalIntegrityOk||
    typeof r.responseSha256!=="string"||!/^[a-f0-9]{64}$/.test(r.responseSha256)||
    r.dchCallerEnrolled!==false||r.foremanAuthorityGranted!==false||r.partnerDeliveryVerified!==false||
    r.noWrite!==true||r.noShell!==true||r.noSend!==true)throw bad();
  return r as WorkspaceLocalBridgeStatusReceipt;
}
export type WorkspaceGitStatusReceipt = Readonly<{
  operation:"dicebox.development.git-status-read";
  scope:"compile-time-bound-DCH-source-checkout";
  untrackedFilesIncluded:false; noWrite:true; noShell:true;
} & ({
  status:"PASS"; source:"native-pinned-git-read-only"; noFileNamesOrContents:true;
  trackedChangeEntries:number; stagedEntries:number; unstagedEntries:number; conflictedEntries:number;
} | {
  status:"UNAVAILABLE"; reason:string;
})>;
const GIT_UNAVAILABLE_REASONS = new Set([
  "DCH_GIT_BINARY_PIN_MISMATCH", "DCH_GIT_BINARY_READ_DENIED", "DCH_GIT_BINARY_UNAVAILABLE",
  "DCH_GIT_PLATFORM_NOT_ENROLLED", "DCH_GIT_SOURCE_NOT_OWNER_ENROLLED",
  "DCH_GIT_STATUS_EXIT_DENIED", "DCH_GIT_STATUS_OUTPUT_LIMIT", "DCH_GIT_STATUS_PIPE_DENIED",
  "DCH_GIT_STATUS_PORCELAIN_INVALID", "DCH_GIT_STATUS_READ_FAILED", "DCH_GIT_STATUS_SPAWN_DENIED",
  "DCH_GIT_STATUS_TIME_LIMIT", "DCH_GIT_STATUS_UNTRACKED_UNEXPECTED",
]);
export function verifyWorkspaceGitStatusReceipt(value:unknown):WorkspaceGitStatusReceipt {
  const bad=()=>new Error("DCH Git-status receipt failed native read-only provenance validation.");
  if (typeof value!=="object" || value===null || Array.isArray(value)) throw bad();
  const r=value as Record<string,unknown>;
  const keys=(allowed:readonly string[])=>Object.keys(r).length===allowed.length &&
    allowed.every(k=>Object.prototype.hasOwnProperty.call(r,k));
  const common=["operation","status","scope","untrackedFilesIncluded","noWrite","noShell"];
  if (r.operation!=="dicebox.development.git-status-read" ||
      r.scope!=="compile-time-bound-DCH-source-checkout" ||
      r.untrackedFilesIncluded!==false || r.noWrite!==true || r.noShell!==true) throw bad();
  if (r.status==="UNAVAILABLE") {
    if (!keys([...common,"reason"]) || typeof r.reason!=="string" ||
        !GIT_UNAVAILABLE_REASONS.has(r.reason)) throw bad();
    return r as WorkspaceGitStatusReceipt;
  }
  if (r.status!=="PASS" || !keys([...common,"source","noFileNamesOrContents","trackedChangeEntries",
      "stagedEntries","unstagedEntries","conflictedEntries"]) ||
      r.source!=="native-pinned-git-read-only" || r.noFileNamesOrContents!==true) throw bad();
  const countFields=["trackedChangeEntries","stagedEntries","unstagedEntries","conflictedEntries"];
  // Native 196608-byte output cap; each parsed nonempty record is at least four bytes.
  if (countFields.some(k=>!Number.isSafeInteger(r[k]) || Number(r[k])<0 || Number(r[k])>49152)) throw bad();
  const tracked=Number(r.trackedChangeEntries), staged=Number(r.stagedEntries),
    unstaged=Number(r.unstagedEntries), conflicted=Number(r.conflictedEntries);
  if (staged>tracked || unstaged>tracked || conflicted>tracked ||
      staged+unstaged<tracked || conflicted>Math.min(staged,unstaged)) throw bad();
  return r as WorkspaceGitStatusReceipt;
}

export type WorkspaceSelfDevEditPreview = Readonly<{
  operation:"dicebox.development.workspace-edit-preview"; status:"PASS";
  source:WorkspaceSelfDevSource; relativePath:string; proposalId:string;
  beforeSha256:string; afterSha256:string; oldText:string; newText:string;
  noWrite:true; requiresOwnerApproval:true; liveFoundryVerified:false;
}>;
export type WorkspaceSelfDevEditDismissReceipt = Readonly<{
  operation:"dicebox.development.workspace-edit-dismiss"; status:"DISMISSED";
  proposalId:string; approvalConsumed:true; editExecutionAuthorized:false;
}>;
export type WorkspaceTestPreview = Readonly<{
 operation:"dicebox.development.test-run-preview";status:"PASS";
 source:"native-debug-test-allowlist";
 suiteId:"selfdev-contracts"|"usability-shell";testFile:string;testSha256:string;
 proposalId:string;noWrite:true;requiresOwnerApproval:true;maxSeconds:75;
 executionIsolation:"allowlisted-debug-test-not-os-sandboxed";
}>;
export type WorkspaceApprovedTestReceipt = Readonly<{
 operation:"dicebox.development.test-run"; status:"PASS"|"FAIL"|"TIMED_OUT";
 source:"native-debug-test-allowlist";suiteId:"selfdev-contracts"|"usability-shell";
 testFile:string;testSha256:string;ownerApproved:true;approvalConsumed:true;
 timedOut:boolean;outputLimitExceeded:boolean;exitCode:number|null;durationMs:number;
 outputExcerpt:string;executionIsolation:"allowlisted-debug-test-not-os-sandboxed";
 foundryWritesVerified:false;
}>;export type WorkspaceSelfDevApplyReceipt = Readonly<{
  operation:"dicebox.development.workspace-edit-apply"; status:"APPLIED";
  source:WorkspaceSelfDevSource; relativePath:string;
  beforeSha256:string; afterSha256:string; ownerApproved:true;
  rollbackId:string; rollbackAvailable:true;
  noFoundryWrite:true; backupRemoved:boolean;
}>;
export type WorkspaceSelfDevRollbackReceipt = Readonly<{
  operation:"dicebox.development.workspace-edit-rollback"; status:"REVERTED";
  source:WorkspaceSelfDevSource; relativePath:string;
  beforeSha256:string; afterSha256:string; ownerApproved:true;
  noFoundryWrite:true; backupRemoved:boolean; rollbackConsumed:true;
}>;
export type WorkspaceChatRequest = Readonly<{
  userIntent: string;
  history: readonly WorkspaceChatMessage[];
  context: WorkspaceChatContext;
}>;
export type WorkspaceSceneProposalReceipt = Readonly<{
  operation: "dicebox.scene.command-proposal";
  status: "PASS";
  toolName: "propose_scene_command";
  callId: string;
  projectId: string;
  sceneId: string;
  savedSceneRevision: number;
  projectGeneration: number;
  savedProjectContentSha256: string;
  commandCandidate: Readonly<{
    schemaVersion: "0.1.0"; kind: "translate-entity";
    commandId: string; baseRevision: number; entityId: string; deltaX: number; deltaY: number;
  }>;
  provenance: Readonly<{
    source: "siwc-selected-account-model-suggestion";
    nativeSavedStoreRead: true;
    authorshipVerified: false;
    executableSceneCommandOriginSupplied: false;
    modelReasonUntrusted: string;
  }>;
  approvalRequired: true;
  ownerApprovalGranted: false;
  executionPerformed: false;
  runtimeAuthority: false;
  liveFoundryVerified: false;
  noWrite: true;
  noFoundryWrite: true;
}>;

/** Exact native persisted-store proposal; this is never a trusted executable SceneCommand. */
export function verifyNativeSceneProposalReceipt(
  value: unknown, context: WorkspaceChatContext,
): WorkspaceSceneProposalReceipt {
  const exact = (o: Record<string, unknown>, expected: readonly string[]) =>
    Object.keys(o).length === expected.length && Object.keys(o).every((key) => expected.includes(key));
  const record = (v: unknown): Record<string, unknown> | null =>
    typeof v === "object" && v !== null && !Array.isArray(v) ? v as Record<string, unknown> : null;
  const r = record(value);
  const fields = ["operation","status","toolName","callId","projectId","sceneId",
    "savedSceneRevision","projectGeneration","savedProjectContentSha256",
    "commandCandidate","provenance","approvalRequired","ownerApprovalGranted",
    "executionPerformed","runtimeAuthority","liveFoundryVerified","noWrite","noFoundryWrite"];
  const c = record(r?.commandCandidate);
  const p = record(r?.provenance);
  const safeInt = (v: unknown): v is number => Number.isSafeInteger(v) && (v as number) >= 0;
  const validDelta = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v) && Math.abs(v) <= 100000;
  if (!r || !exact(r, fields) || r.operation !== "dicebox.scene.command-proposal" ||
      r.status !== "PASS" || r.toolName !== "propose_scene_command" ||
      typeof r.callId !== "string" || !/^[A-Za-z0-9_-]{1,128}$/.test(r.callId) ||
      r.projectId !== context.projectId || r.sceneId !== context.sceneId ||
      typeof r.projectId !== "string" || !/^dbx:project:[A-Za-z0-9_.-]{1,130}$/.test(r.projectId) ||
      typeof r.sceneId !== "string" || !/^dbx:scene:[A-Za-z0-9_.-]{1,130}$/.test(r.sceneId) ||
      !safeInt(r.savedSceneRevision) || r.savedSceneRevision !== context.sceneRevision ||
      !safeInt(r.projectGeneration) ||
      typeof r.savedProjectContentSha256 !== "string" ||
      !/^[a-f0-9]{64}$/i.test(r.savedProjectContentSha256) ||
      r.approvalRequired !== true || r.ownerApprovalGranted !== false ||
      r.executionPerformed !== false || r.runtimeAuthority !== false ||
      r.liveFoundryVerified !== false || r.noWrite !== true || r.noFoundryWrite !== true ||
      !c || !exact(c,["schemaVersion","kind","commandId","baseRevision","entityId","deltaX","deltaY"]) ||
      c.schemaVersion !== "0.1.0" || c.kind !== "translate-entity" ||
      typeof c.commandId !== "string" || !/^[A-Za-z0-9_.-]{1,120}$/.test(c.commandId) ||
      typeof c.entityId !== "string" || c.entityId.length > 160 || !/^dbx:[A-Za-z0-9_.:-]+$/.test(c.entityId) ||
      !safeInt(c.baseRevision) || c.baseRevision !== r.savedSceneRevision ||
      !validDelta(c.deltaX) || !validDelta(c.deltaY) || (c.deltaX === 0 && c.deltaY === 0) ||
      !p || !exact(p,["source","nativeSavedStoreRead","authorshipVerified",
        "executableSceneCommandOriginSupplied","modelReasonUntrusted"]) ||
      p.source !== "siwc-selected-account-model-suggestion" ||
      p.nativeSavedStoreRead !== true || p.authorshipVerified !== false ||
      p.executableSceneCommandOriginSupplied !== false ||
      typeof p.modelReasonUntrusted !== "string" ||
      p.modelReasonUntrusted.trim().length === 0 ||
      Array.from(p.modelReasonUntrusted).length > 500 ||
      /[\u0000-\u001f\u007f]/.test(p.modelReasonUntrusted)) {
    throw new Error("Native Scene proposal failed exact saved-base and unverified-origin validation.");
  }
  return value as WorkspaceSceneProposalReceipt;
}


export type WorkspaceChatReceipt = Readonly<{
  operation: "dicebox.workspace.chat-answer";
  status: "PASS";
  answer: string;
  noWrite: true;
  toolsUsed: boolean;
  toolReceipts?: readonly unknown[];
  toolReceipt?: Readonly<{
    operation: "dicebox.development.runtime-status";
    status: "PASS";
    source: "native-tauri-process";
    pid: number;
    version: string;
    identifier: string;
    mainWindowRegistered: boolean;
    capability: "read-only-app-runtime-status";
    noWrite: true;
  }> | Readonly<{
    operation: "dicebox.development.foreman-inbox";
    status: "PASS";
    source: "debug-local-hmac-mailbox";
    messageId: string;
    session: string;
    nonce: string;
    body: string;
    replyExists: boolean;
    noWrite: true;
  }> | Readonly<{
    operation: "dicebox.workspace.snapshot";
    status: "PASS";
    source: "ui-supplied-workspace-context";
    verifiedLiveScene: false;
    projectId: string;
    sceneId: string;
    sceneRevision: number;
    sceneCount: number;
    entityCount: number;
    noWrite: true;
  }> | Readonly<{
    operation: "dicebox.project.brief";
    status: "PASS";
    source: "fixed-foundation-roadmap-reference";
    verifiedCurrentState: false;
    brief: string;
    truncated: boolean;
    noWrite: true;
  }> | Readonly<{
    operation: "dicebox.project.saved-catalog";
    status: "PASS";
    source: "native-dch-persisted-project-store";
    liveFoundryVerified: false;
    savedProjectCount: number;
    entries: readonly Readonly<{
      projectId: string; displayName: string; sceneCount: number; assetCount: number;
      generation: number; activeSceneId: string;
    }>[];
    noWrite: true; noFoundryWrite: true;
  }> | Readonly<{
    operation: "dicebox.scene.saved-summary";
    status: "PASS";
    source: "native-dch-persisted-project-store";
    liveFoundryVerified: false;
    projectId: string; sceneId: string; sceneName: string;
    projectGeneration: number; savedSceneRevision: number; sceneCount: number;
    entityCount: number; width: number; height: number;
    entityKinds: Readonly<{ room:number; door:number; region:number; apparatus:number }>;
    contentSha256: string; noWrite: true; noFoundryWrite: true;
  }> | Readonly<{
    operation:"dicebox.development.workspace-file-read"; status:"PASS";
    source:"native-debug-workspace-file"; relativePath:string;
    sha256:string; excerpt:string; truncated:boolean;
    noWrite:true; liveFoundryVerified:false;
  }> | Readonly<{
    operation:"dicebox.development.workspace-file-read-range"; status:"PASS";
    source:"native-owner-enrolled-workspace-range"; relativePath:string;
    sha256:string; startByte:number; endByte:number; totalBytes:number; nextByte:number|null;
    excerpt:string; truncated:boolean; noWrite:true; liveFoundryVerified:false;
  }> | WorkspaceFixedBuildStatusReceipt | WorkspaceBridgeProjectContextReceipt | WorkspaceLocalBridgeStatusReceipt | WorkspaceGitStatusReceipt | DchBuildSourceInventory | DchBuildPreviewReceipt | WorkspaceSelfDevEditPreview | WorkspaceTestPreview | WorkspaceSceneProposalReceipt | WorkspaceFoundryStatusReceipt | null;
  approvalRequiredForChanges: true;
  provider?: "chatgpt-subscription";
}>;

/** Presentation-only gate. Native invoke is the sole enrollment point;
 *  these checks cannot cryptographically authenticate the native backend. */
const nativeDevelopmentChatReceipts = new WeakSet<object>();
const boundDevelopmentPresentations = new WeakSet<object>();
export type WorkspaceDevelopmentPresentation =
  | Readonly<{kind:"range-read"; relativePath:string; sha256:string;
      startByte:number; endByte:number; totalBytes:number; nextByte:number|null}>
  | Readonly<{kind:"edit-preview"; relativePath:string; source:string; proposalId:string;
      beforeSha256:string; afterSha256:string; preview:WorkspaceSelfDevEditPreview}>;

/** Reject shaped or model-supplied read/edit claims not enrolled from native invoke. */
export function verifyWorkspaceDevelopmentPresentation(receipt:WorkspaceChatReceipt):
  WorkspaceDevelopmentPresentation|null {
  const proof=receipt.toolReceipt;
  if (!receipt.toolsUsed || !proof ||
      (proof.operation!=="dicebox.development.workspace-file-read-range" &&
       proof.operation!=="dicebox.development.workspace-edit-preview")) return null;
  if (!nativeDevelopmentChatReceipts.has(receipt))
    throw new Error("BLOCKED: read/edit receipt has no native transport provenance.");
  let presentation:WorkspaceDevelopmentPresentation;
  if (proof.operation==="dicebox.development.workspace-file-read-range") {
    presentation=Object.freeze({kind:"range-read",relativePath:proof.relativePath,
      sha256:proof.sha256,startByte:proof.startByte,endByte:proof.endByte,
      totalBytes:proof.totalBytes,nextByte:proof.nextByte});
  } else {
    presentation=Object.freeze({kind:"edit-preview",relativePath:proof.relativePath,
      source:proof.source,proposalId:proof.proposalId,beforeSha256:proof.beforeSha256,
      afterSha256:proof.afterSha256,preview:proof});
  }
  boundDevelopmentPresentations.add(presentation);
  return presentation;
}

/** Fail before displaying owner approval unless pending preview and native-bound
 *  presentation refer to the identical receipt object and exact file/digests. */
export function assertWorkspaceEditPresentationMatch(preview:WorkspaceSelfDevEditPreview,
  presentation:WorkspaceDevelopmentPresentation|null):void {
  if (!presentation || !boundDevelopmentPresentations.has(presentation) ||
      presentation.kind!=="edit-preview" || presentation.preview!==preview ||
      presentation.proposalId!==preview.proposalId ||
      presentation.source!==preview.source ||
      presentation.relativePath!==preview.relativePath ||
      presentation.beforeSha256!==preview.beforeSha256 ||
      presentation.afterSha256!==preview.afterSha256 ||
      preview.noWrite!==true || preview.requiresOwnerApproval!==true ||
      preview.liveFoundryVerified!==false)
    throw new Error("BLOCKED: edit approval does not match an exact native-bound preview.");
}

// A native dismissal consumes only the exact preview that originated the call.
// A later preview, even if its proposalId repeats, remains visible and approvable
// only under its own existing native-bound presentation proof.
export function retainPendingWorkspaceEditAfterDismiss(
  current:WorkspaceSelfDevEditPreview|null,
  dismissed:WorkspaceSelfDevEditPreview,
):WorkspaceSelfDevEditPreview|null {
  return current===dismissed && current?.proposalId===dismissed.proposalId ? null : current;
}
export function retainPendingWorkspaceEditPresentationAfterDismiss(
  current:WorkspaceDevelopmentPresentation|null,
  dismissed:WorkspaceSelfDevEditPreview,
):WorkspaceDevelopmentPresentation|null {
  return current?.kind==="edit-preview" && current.preview===dismissed &&
    current.proposalId===dismissed.proposalId ? null : current;
}

const MAX_HISTORY = 12;
const MAX_PROMPT = 1200;
const MAX_CONTENT = 1500;

export function buildWorkspaceChatRequest(
  userIntent: string,
  messages: readonly WorkspaceChatMessage[],
  context: WorkspaceChatContext,
): WorkspaceChatRequest {
  const prompt = userIntent.trim();
  if (!prompt || prompt.length > MAX_PROMPT) throw new Error("Message must contain 1â€“1200 characters.");
  if (!Number.isSafeInteger(context.sceneRevision) || context.sceneRevision < 0 ||
      !Number.isSafeInteger(context.sceneCount) || context.sceneCount < 0 ||
      !Number.isSafeInteger(context.entityCount) || context.entityCount < 0 ||
      context.projectId.length > 160 || context.sceneId.length > 160) {
    throw new Error("Current project context is invalid.");
  }
  const history = messages.slice(-MAX_HISTORY).map((message) => {
    if ((message.role !== "user" && message.role !== "assistant") ||
        typeof message.content !== "string") throw new Error("Invalid conversation history.");
    return { role: message.role, content: message.content.slice(0, MAX_CONTENT) };
  });
  return { userIntent: prompt, history, context: { ...context } };
}

export function verifyWorkspaceChatReceipt(value: unknown, context?: WorkspaceChatContext): WorkspaceChatReceipt {
  if (typeof value !== "object" || value === null) throw new Error("ChatGPT returned no answer receipt.");
  const receipt = value as Record<string, unknown>;
  if (receipt.operation !== "dicebox.workspace.chat-answer" || receipt.status !== "PASS" ||
      typeof receipt.answer !== "string" || !receipt.answer.trim() ||
      receipt.answer.length > 16000 || receipt.noWrite !== true ||
      typeof receipt.toolsUsed !== "boolean" || receipt.approvalRequiredForChanges !== true) {
    throw new Error("ChatGPT answer failed its read-only safety contract.");
  }
  if (receipt.toolsUsed === true) {
    const proof = receipt.toolReceipt;
    if (receipt.provider !== "chatgpt-subscription" || typeof proof !== "object" || proof === null) {
      throw new Error("ChatGPT tool execution has no verified native receipt.");
    }
    const native = proof as Record<string, unknown>;
    const stableProject = (value:unknown) => typeof value === "string"
      && /^dbx:project:[A-Za-z0-9_.-]{1,130}$/.test(value);
    const stableScene = (value:unknown) => typeof value === "string"
      && /^dbx:scene:[A-Za-z0-9_.-]{1,130}$/.test(value);
    const nonnegative = (value:unknown) => Number.isSafeInteger(value) && (value as number) >= 0;
    const exactKeys = (obj:Record<string,unknown>, allowed:readonly string[]) =>
      Object.keys(obj).length===allowed.length && Object.keys(obj).every(key=>allowed.includes(key));
    if (native.operation === "dicebox.scene.command-proposal") {
      if (!context) throw new Error("Native Scene proposal requires exact originating request context.");
      verifyNativeSceneProposalReceipt(native, context);
    } else if (native.operation==="dicebox.development.workspace-file-read") {
      const keys=["operation","status","source","relativePath","sha256","excerpt","truncated","noWrite","liveFoundryVerified"];
      if (!exactKeys(native,keys) || native.status!=="PASS" || native.source!=="native-debug-workspace-file" ||
          typeof native.relativePath!=="string" || native.relativePath.length>180 ||
          !/^[A-Za-z0-9_./-]+$/.test(native.relativePath) || native.relativePath.includes("..") ||
          typeof native.sha256!=="string" || !/^[a-f0-9]{64}$/.test(native.sha256) ||
          typeof native.excerpt!=="string" || Array.from(native.excerpt).length>8000 ||
          typeof native.truncated!=="boolean" || native.noWrite!==true || native.liveFoundryVerified!==false)
        throw new Error("Workspace file read failed strict debug-source provenance validation.");
    } else if (native.operation==="dicebox.development.fixed-build-status-read") {
      verifyWorkspaceFixedBuildStatusReceipt(native);
    } else if (native.operation==="dicebox.development.bridge-project-context") {
      verifyWorkspaceBridgeProjectContextReceipt(native);
    } else if (native.operation==="dicebox.development.bridge-status-read") {
      verifyWorkspaceLocalBridgeStatusReceipt(native);
    } else if (native.operation==="dicebox.development.git-status-read") {
      verifyWorkspaceGitStatusReceipt(native);
    } else if (native.operation==="dicebox.development.build-preview") {
      const keys=["operation","status","previewStatus","source","schemaVersion","suiteId","buildProfile",
        "requestSha256","sourceSampleSha256","sourceGitHead","sourceGitTree","dirtyState","writerLease",
        "noWrite","noFoundryWrite","buildExecuted","ownerApproved","requiresOwnerApproval","promotionEligible","foundryWritesVerified"];
      if(!exactKeys(native,keys)||native.status!=="PASS"||native.previewStatus!=="NO_WRITE_ONLY"||
        native.source!=="native-owner-enrolled-source-inventory"||native.schemaVersion!=="dch.build-preview.v1"||
        (native.suiteId!=="selfdev-contracts"&&native.suiteId!=="usability-shell")||native.buildProfile!=="disposable-debug"||
        typeof native.requestSha256!=="string"||!/^[a-f0-9]{64}$/.test(native.requestSha256)||
        typeof native.sourceSampleSha256!=="string"||!/^[a-f0-9]{64}$/.test(native.sourceSampleSha256)||
        native.sourceGitHead!==null||native.sourceGitTree!==null||native.dirtyState!=="NOT_VERIFIED"||
        native.writerLease!=="NOT_VERIFIED"||native.noWrite!==true||native.noFoundryWrite!==true||
        native.buildExecuted!==false||native.ownerApproved!==false||native.requiresOwnerApproval!==true||
        native.promotionEligible!==false||native.foundryWritesVerified!==false)
        throw new Error("DCH build preview is not a no-write native preview receipt.");
    } else if (native.operation==="dicebox.development.build-source-inventory") {
      verifyDchBuildSourceInventory(native);
    } else if (native.operation==="dicebox.development.workspace-file-read-range") {
      const keys=["operation","status","source","relativePath","sha256","startByte","endByte",
        "totalBytes","nextByte","excerpt","truncated","noWrite","liveFoundryVerified"];
      const start=native.startByte as number, end=native.endByte as number, total=native.totalBytes as number;
      const path=native.relativePath;
      if (!exactKeys(native,keys) || native.status!=="PASS" || native.source!=="native-owner-enrolled-workspace-range" ||
          typeof path!=="string" || path.length>180 || !/^[A-Za-z0-9_./-]+$/.test(path) || path.includes("..") ||
          !(path.startsWith("apps/campaign-helper-desktop/src/") || path.startsWith("apps/campaign-helper-desktop/src-tauri/src/")) ||
          !/\.(rs|ts|tsx|css)$/.test(path) ||
          typeof native.sha256!=="string" || !/^[a-f0-9]{64}$/.test(native.sha256) ||
          ![start,end,total].every(nonnegative) || start>end || end>total || total>1048576 || end-start>8000 ||
          (end<total && start===end) || typeof native.excerpt!=="string" || native.excerpt.includes("\0") ||
          new TextEncoder().encode(native.excerpt).length!==end-start ||
          native.nextByte!==(end<total ? end : null) || native.truncated!==(end<total) ||
          native.noWrite!==true || native.liveFoundryVerified!==false)
        throw new Error("Workspace source range failed strict native receipt validation.");
    } else if (native.operation==="dicebox.development.workspace-edit-preview") {
      const keys=["operation","status","source","relativePath","proposalId","beforeSha256","afterSha256",
        "oldText","newText","noWrite","requiresOwnerApproval","liveFoundryVerified"];
      if (!exactKeys(native,keys) || native.status!=="PASS" ||
          (native.source!=="native-debug-workspace-file" && native.source!=="native-owner-enrolled-workspace-range") ||
          typeof native.relativePath!=="string" || native.relativePath.length>180 ||
          !/^[A-Za-z0-9_./-]+$/.test(native.relativePath) || native.relativePath.includes("..") ||
          (native.source==="native-owner-enrolled-workspace-range" &&
            (!(native.relativePath.startsWith("apps/campaign-helper-desktop/src/") ||
              native.relativePath.startsWith("apps/campaign-helper-desktop/src-tauri/src/")) || !/\.(rs|ts|tsx|css)$/.test(native.relativePath))) ||
          typeof native.proposalId!=="string" || !/^[a-f0-9]{32}$/.test(native.proposalId) ||
          !["beforeSha256","afterSha256"].every(key=>typeof native[key]==="string" && /^[a-f0-9]{64}$/.test(native[key] as string)) ||
          typeof native.oldText!=="string" || !native.oldText.length || native.oldText.length>6000 ||
          typeof native.newText!=="string" || native.newText.length>8000 ||
          native.oldText===native.newText || native.noWrite!==true ||
          native.requiresOwnerApproval!==true || native.liveFoundryVerified!==false)
        throw new Error("Workspace edit preview failed owner-approval and source provenance validation.");
    } else if (native.operation==="dicebox.development.test-run-preview") {
      const keys=["operation","status","source","suiteId","testFile","testSha256",
        "proposalId","noWrite","requiresOwnerApproval","maxSeconds","executionIsolation"];
      const allowedPaths={
        "selfdev-contracts":"tests/siwc-selfdev-workspace-tools.test.ts",
        "usability-shell":"tests/dch-usability-shell-20261117.test.ts",
      } as const;
      const suite=native.suiteId;
      if (!exactKeys(native,keys) || native.status!=="PASS" ||
          native.source!=="native-debug-test-allowlist" ||
          (suite!=="selfdev-contracts" && suite!=="usability-shell") ||
          native.testFile!==allowedPaths[suite] ||
          typeof native.testSha256!=="string" || !/^[a-f0-9]{64}$/.test(native.testSha256) ||
          typeof native.proposalId!=="string" || !/^[a-f0-9]{32}$/.test(native.proposalId) ||
          native.noWrite!==true || native.requiresOwnerApproval!==true ||
          native.maxSeconds!==75 ||
          native.executionIsolation!=="allowlisted-debug-test-not-os-sandboxed")
        throw new Error("Test preview failed native allowlist and owner-approval validation.");    } else if (native.operation === "dicebox.project.saved-catalog") {
      const keys=["operation","status","source","liveFoundryVerified","savedProjectCount","entries","noWrite","noFoundryWrite"];
      const entries=native.entries;
      if (!exactKeys(native,keys) || native.status!=="PASS" ||
          native.source!=="native-dch-persisted-project-store" || native.liveFoundryVerified!==false ||
          native.noWrite!==true || native.noFoundryWrite!==true ||
          !Array.isArray(entries) || entries.length>32 || native.savedProjectCount!==entries.length ||
          entries.some((entry:unknown)=>{
            if (typeof entry!=="object" || entry===null || Array.isArray(entry)) return true;
            const e=entry as Record<string,unknown>;
            return !exactKeys(e,["projectId","displayName","sceneCount","assetCount","generation","activeSceneId"])
              || !stableProject(e.projectId) || !stableScene(e.activeSceneId)
              || typeof e.displayName!=="string" || Array.from(e.displayName).length>120
              || !nonnegative(e.sceneCount) || (e.sceneCount as number)>256
              || !nonnegative(e.assetCount) || (e.assetCount as number)>10000
              || !nonnegative(e.generation);
          })) {
        throw new Error("Saved DCH project catalog failed native-store provenance validation.");
      }
    } else if (native.operation === "dicebox.scene.saved-summary") {
      const keys=["operation","status","source","liveFoundryVerified","projectId","sceneId",
        "sceneName","projectGeneration","savedSceneRevision","sceneCount","entityCount","width",
        "height","entityKinds","contentSha256","noWrite","noFoundryWrite"];
      const kinds=native.entityKinds;
      const kindData=typeof kinds==="object" && kinds!==null && !Array.isArray(kinds)
        ? kinds as Record<string,unknown> : null;
      if (!exactKeys(native,keys) || native.status!=="PASS" ||
          native.source!=="native-dch-persisted-project-store" || native.liveFoundryVerified!==false ||
          native.noWrite!==true || native.noFoundryWrite!==true ||
          !stableProject(native.projectId) || !stableScene(native.sceneId) ||
          typeof native.sceneName!=="string" || !native.sceneName.trim() ||
          Array.from(native.sceneName).length>120 ||
          !nonnegative(native.projectGeneration) || !nonnegative(native.savedSceneRevision) ||
          !nonnegative(native.sceneCount) || (native.sceneCount as number)<1 ||
          (native.sceneCount as number)>256 || !nonnegative(native.entityCount) ||
          (native.entityCount as number)>10000 ||
          !nonnegative(native.width) || (native.width as number)<1 || (native.width as number)>100000 ||
          !nonnegative(native.height) || (native.height as number)<1 || (native.height as number)>100000 ||
          !kindData || !exactKeys(kindData,["room","door","region","apparatus"]) ||
          !Object.values(kindData).every(nonnegative) ||
          Object.values(kindData).reduce<number>((sum,v)=>sum+(v as number),0)!==native.entityCount ||
          typeof native.contentSha256!=="string" || !/^[a-f0-9]{64}$/i.test(native.contentSha256)) {
        throw new Error("Saved DCH scene summary failed native-store provenance validation.");
      }
    } else if (native.operation === "dicebox.workspace.snapshot") {
      const allowed = ["operation", "status", "source", "verifiedLiveScene",
        "projectId", "sceneId", "sceneRevision", "sceneCount", "entityCount", "noWrite"];
      if (Object.keys(native).length !== allowed.length || Object.keys(native).some(key => !allowed.includes(key)) ||
          native.status !== "PASS" || native.source !== "ui-supplied-workspace-context" ||
          native.verifiedLiveScene !== false || native.noWrite !== true ||
          typeof native.projectId !== "string" || native.projectId.length > 160 ||
          typeof native.sceneId !== "string" || native.sceneId.length > 160 ||
          [native.sceneRevision, native.sceneCount, native.entityCount].some(x =>
            !Number.isSafeInteger(x) || (x as number) < 0)) {
        throw new Error("Workspace snapshot failed UI-context provenance validation.");
      }
    } else if (native.operation === "dicebox.project.brief") {
      const allowed = ["operation", "status", "source", "verifiedCurrentState", "brief", "truncated", "noWrite"];
      if (Object.keys(native).length !== allowed.length || Object.keys(native).some(key => !allowed.includes(key)) ||
          native.status !== "PASS" || native.source !== "fixed-foundation-roadmap-reference" ||
          native.verifiedCurrentState !== false || native.noWrite !== true ||
          typeof native.brief !== "string" || !native.brief.trim() ||
          Array.from(native.brief).length > 3000 || typeof native.truncated !== "boolean") {
        throw new Error("Project brief failed fixed-reference provenance validation.");
      }
    } else if (native.operation === "dicebox.foundry.bridge-status" ||
               native.operation === "dicebox.foundry.harness-status" ||
               native.operation === "dicebox.foundry.helper-readiness") {
      verifyWorkspaceFoundryStatusReceipt(native);
    } else if (native.operation === "dicebox.development.foreman-inbox") {
      const isHexId = (v: unknown) => typeof v === "string" && /^[0-9a-f]{32}$/.test(v);
      if (native.status !== "PASS" || native.source !== "debug-local-hmac-mailbox" || native.noWrite !== true ||
          !isHexId(native.messageId) || !isHexId(native.session) || !isHexId(native.nonce) ||
          typeof native.body !== "string" || native.body.length < 1 || new TextEncoder().encode(native.body).length > 3000 ||
          typeof native.replyExists !== "boolean") {
        throw new Error("ChatGPT Foreman inbox receipt failed native HMAC mailbox verification contract.");
      }
    } else if (native.operation !== "dicebox.development.runtime-status" || native.status !== "PASS" ||
        native.source !== "native-tauri-process" || native.noWrite !== true || native.capability !== "read-only-app-runtime-status" || !exactKeys(native, ["operation","status","source","pid","version","identifier","mainWindowRegistered","noWrite","capability"]) ||
        !Number.isSafeInteger(native.pid) || (native.pid as number) <= 0 || (native.pid as number) > 0xffffffff ||
        typeof native.version !== "string" || !native.version.trim() || native.version.length > 100 || /[\u0000-\u001f\u007f]/.test(native.version) ||
        typeof native.identifier !== "string" ||
        (native.identifier !== "com.dicebox.campaign-helper" && native.identifier !== "com.dicebox.campaign-helper.debug-harness" && native.identifier !== "com.dicebox.campaign-helper.debug-relay-v1") ||
        typeof native.mainWindowRegistered !== "boolean") {
      throw new Error("ChatGPT runtime-tool receipt failed native provenance validation.");
    }
  } else if (receipt.toolReceipt !== undefined && receipt.toolReceipt !== null) {
    throw new Error("Unexpected native tool receipt on a no-tool response.");
  }

  // A bounded inspection turn can return multiple independently validated native read receipts.
  // Preserve the existing last-receipt UI contract; only one terminal range-edit proposal may be present.
  if (receipt.toolReceipts !== undefined) {
    const entries = receipt.toolReceipts;
    const allowed = new Set(["dicebox.development.runtime-status","dicebox.development.git-status-read",
      "dicebox.workspace.snapshot","dicebox.project.brief","dicebox.development.workspace-file-read",
      "dicebox.development.workspace-file-read-range","dicebox.development.build-source-inventory"]);
    if (!Array.isArray(entries) || entries.length > 4 || receipt.toolsUsed !== (entries.length > 0) ||
        (entries.length > 0 && JSON.stringify(entries[entries.length-1]) !== JSON.stringify(receipt.toolReceipt))) {
      throw new Error("ChatGPT inspection receipt sequence is invalid.");
    }
    for (const [index,item] of entries.entries()) {
      if (!item || typeof item !== "object") throw new Error("Invalid inspection receipt.");
      const row=item as Record<string,unknown>;
      if (row.operation==="dicebox.development.workspace-edit-preview") {
        if(index!==entries.length-1 || row.source!=="native-owner-enrolled-workspace-range" ||
            typeof row.oldText!=="string" || !row.oldText ||
            !entries.slice(0,index).some(previous=>{
              if(!previous || typeof previous!=="object")return false;
              const range=previous as Record<string,unknown>;
              return range.operation==="dicebox.development.workspace-file-read-range" && range.status==="PASS" &&
                range.source==="native-owner-enrolled-workspace-range" && range.relativePath===row.relativePath &&
                range.sha256===row.beforeSha256 && typeof range.excerpt==="string" &&
                range.excerpt.includes(row.oldText as string);
            })) throw new Error("Terminal proposal has no exact preceding range receipt.");
      } else if (!allowed.has(row.operation as string)) {
        throw new Error("Unexpected operation in development inspection.");
      }
      verifyWorkspaceChatReceipt({...receipt, toolReceipts:undefined, toolReceipt:item},context);
    }
  }
  return receipt as WorkspaceChatReceipt;
}

/** The toolbar must not advertise source-edit tools if the native debug opt-in is absent. */
export async function siwcSelfDevToolsAvailable():Promise<boolean> {
  if (typeof window==="undefined" || !("__TAURI_INTERNALS__" in window)) return false;
  try { return await invoke("siwc_selfdev_capability") === true; }
  catch { return false; }
}
/** Validate an actual owner-approved native test result, not an AI claim. */
export function verifyWorkspaceApprovedTestReceipt(value:unknown, preview:WorkspaceTestPreview):WorkspaceApprovedTestReceipt {
  if (!value || typeof value!=="object" || Array.isArray(value))
    throw new Error("Approved check returned no native result.");
  const r=value as Record<string,unknown>;
  const keys=["operation","status","source","suiteId","testFile","testSha256",
    "ownerApproved","approvalConsumed","timedOut","outputLimitExceeded",
    "exitCode","durationMs","outputExcerpt","executionIsolation","foundryWritesVerified"];
  if (Object.keys(r).length!==keys.length || Object.keys(r).some(k=>!keys.includes(k)) ||
      r.operation!=="dicebox.development.test-run" ||
      !["PASS","FAIL","TIMED_OUT"].includes(String(r.status)) ||
      r.source!=="native-debug-test-allowlist" ||
      r.suiteId!==preview.suiteId || r.testFile!==preview.testFile ||
      r.testSha256!==preview.testSha256 ||
      r.ownerApproved!==true || r.approvalConsumed!==true ||
      typeof r.timedOut!=="boolean" || typeof r.outputLimitExceeded!=="boolean" ||
      !(r.exitCode===null || (Number.isSafeInteger(r.exitCode) && Number(r.exitCode)>=0)) ||
      !Number.isSafeInteger(r.durationMs) || Number(r.durationMs)<0 || Number(r.durationMs)>90000 ||
      typeof r.outputExcerpt!=="string" || r.outputExcerpt.length>3000 ||
      r.executionIsolation!=="allowlisted-debug-test-not-os-sandboxed" ||
      r.foundryWritesVerified!==false ||
      (r.status==="PASS" && (r.exitCode!==0 || r.timedOut || r.outputLimitExceeded)) ||
      (r.status==="TIMED_OUT" && r.timedOut!==true))
    throw new Error("Approved check failed native execution and provenance validation.");
  return r as unknown as WorkspaceApprovedTestReceipt;
}
export async function dismissWorkspaceTestPreview(preview:WorkspaceTestPreview):Promise<void>{
  if (typeof window==="undefined" || !("__TAURI_INTERNALS__" in window))
    throw new Error("Test preview dismissal requires the isolated DCH desktop app.");
  const raw:unknown=await invoke("dismiss_siwc_test_preview",{proposalId:preview.proposalId});
  if(typeof raw!=="object" || raw===null || Array.isArray(raw))throw new Error("Native dismissal receipt missing.");
  const r=raw as Record<string,unknown>;
  const keys=["operation","status","proposalId","approvalConsumed","testExecutionAuthorized"];
  if(Object.keys(r).length!==keys.length || Object.keys(r).some(k=>!keys.includes(k)) ||
    r.operation!=="dicebox.development.test-run-dismiss" || r.status!=="DISMISSED" ||
    r.proposalId!==preview.proposalId || r.approvalConsumed!==true || r.testExecutionAuthorized!==false)
    throw new Error("Native dismissal receipt invalid.");
}
/** Owner-initiated native edit cancellation. Never clear a local preview based
 *  on command acceptance or an unauthenticated/malformed native response. */
export async function dismissWorkspaceSelfDevEditPreview(
  preview:WorkspaceSelfDevEditPreview,
):Promise<WorkspaceSelfDevEditDismissReceipt> {
  if (typeof window==="undefined" || !("__TAURI_INTERNALS__" in window))
    throw new Error("Workspace edit preview dismissal requires the DCH desktop app.");
  if (!preview || preview.operation!=="dicebox.development.workspace-edit-preview" ||
      preview.status!=="PASS" || typeof preview.proposalId!=="string" ||
      !/^[a-f0-9]{32}$/.test(preview.proposalId))
    throw new Error("Workspace edit preview has no valid native proposal ID.");
  const raw:unknown=await invoke("dismiss_siwc_workspace_edit_preview",{proposalId:preview.proposalId});
  if (typeof raw!=="object" || raw===null || Array.isArray(raw))
    throw new Error("Workspace edit dismissal returned no native receipt.");
  const r=raw as Record<string,unknown>;
  const keys=["operation","status","proposalId","approvalConsumed","editExecutionAuthorized"];
  if (Object.keys(r).length!==keys.length || Object.keys(r).some(k=>!keys.includes(k)) ||
      r.operation!=="dicebox.development.workspace-edit-dismiss" ||
      r.status!=="DISMISSED" || r.proposalId!==preview.proposalId ||
      r.approvalConsumed!==true || r.editExecutionAuthorized!==false)
    throw new Error("Workspace edit dismissal receipt not verified; pending preview retained.");
  return r as unknown as WorkspaceSelfDevEditDismissReceipt;
}
export async function runApprovedWorkspaceTest(preview:WorkspaceTestPreview):Promise<WorkspaceApprovedTestReceipt>{
  if (typeof window==="undefined" || !("__TAURI_INTERNALS__" in window))
    throw new Error("Approved tests require the isolated DCH desktop app.");
  const raw=await invoke("run_siwc_approved_test",{proposalId:preview.proposalId});
  return verifyWorkspaceApprovedTestReceipt(raw,preview);
}/** Strict JSON-object shape for an authenticated native completion response:
 * reject symbol/non-enumerable extras and accessor fields, not merely Object.keys.
 * The T137 native apply/rollback receipts deliberately do not contain proposalId
 * or rollbackId: those IDs remain bound to the invoking argument, and every
 * returned path/source/digest is compared against that originating receipt.
 */
function hasExactNativeWriteCompletionKeys(
  record:Record<string,unknown>, keys:readonly string[],
):boolean {
  const actual=Reflect.ownKeys(record);
  return actual.length===keys.length &&
    actual.every(key=>typeof key==="string" && keys.includes(key)) &&
    keys.every(key=>{
      const descriptor=Object.getOwnPropertyDescriptor(record,key);
      return !!descriptor && descriptor.enumerable===true && "value" in descriptor;
    });
}
/** The provider cannot invoke this action; a human approves one exact preview in the UI. */
export function verifyWorkspaceSelfDevApplyReceipt(value:unknown, preview:WorkspaceSelfDevEditPreview):WorkspaceSelfDevApplyReceipt {
  if (typeof value!=="object" || value===null || Array.isArray(value))
    throw new Error("Workspace write returned no native approval receipt.");
  const r=value as Record<string,unknown>;
  const keys=["operation","status","source","relativePath","beforeSha256","afterSha256",
    "ownerApproved","noFoundryWrite","backupRemoved","rollbackId","rollbackAvailable"];
  if (!hasExactNativeWriteCompletionKeys(r,keys) ||
      r.operation!=="dicebox.development.workspace-edit-apply" || r.status!=="APPLIED" ||
      r.source!==preview.source || (r.source!=="native-debug-workspace-file" && r.source!=="native-owner-enrolled-workspace-range") || r.relativePath!==preview.relativePath ||
      r.beforeSha256!==preview.beforeSha256 || r.afterSha256!==preview.afterSha256 ||
      r.ownerApproved!==true || r.noFoundryWrite!==true || typeof r.backupRemoved!=="boolean" ||
      typeof r.rollbackId!=="string" || !/^[a-f0-9]{32}$/.test(r.rollbackId) || r.rollbackAvailable!==true)
    throw new Error("Approved workspace edit failed its native file/hash receipt.");
  return Object.freeze({...r}) as unknown as WorkspaceSelfDevApplyReceipt;
}
export async function applyApprovedWorkspaceSelfDevEdit(preview:WorkspaceSelfDevEditPreview):Promise<WorkspaceSelfDevApplyReceipt> {
  if (typeof window==="undefined" || !("__TAURI_INTERNALS__" in window))
    throw new Error("An approved workspace edit requires the installed DCH desktop app.");
  return verifyWorkspaceSelfDevApplyReceipt(
    await invoke("apply_siwc_workspace_edit",{proposalId:preview.proposalId}),preview);
}
/** The app, not the model, uses this one-use rollback token after a separate owner click. */
export function verifyWorkspaceSelfDevRollbackReceipt(value:unknown, applied:WorkspaceSelfDevApplyReceipt):WorkspaceSelfDevRollbackReceipt {
  if (!value || typeof value!=="object" || Array.isArray(value))
    throw new Error("Rollback returned no native receipt.");
  const r=value as Record<string,unknown>;
  const keys=["operation","status","source","relativePath","beforeSha256","afterSha256",
    "ownerApproved","noFoundryWrite","backupRemoved","rollbackConsumed"];
  if (!hasExactNativeWriteCompletionKeys(r,keys) ||
      r.operation!=="dicebox.development.workspace-edit-rollback" || r.status!=="REVERTED" ||
      r.source!==applied.source || (r.source!=="native-debug-workspace-file" && r.source!=="native-owner-enrolled-workspace-range") || r.relativePath!==applied.relativePath ||
      r.beforeSha256!==applied.afterSha256 || r.afterSha256!==applied.beforeSha256 ||
      r.ownerApproved!==true || r.noFoundryWrite!==true || typeof r.backupRemoved!=="boolean" ||
      r.rollbackConsumed!==true)
    throw new Error("Rollback failed native before/after hash and one-use receipt verification.");
  return Object.freeze({...r}) as unknown as WorkspaceSelfDevRollbackReceipt;
}
export async function rollbackApprovedWorkspaceSelfDevEdit(applied:WorkspaceSelfDevApplyReceipt):Promise<WorkspaceSelfDevRollbackReceipt> {
  if (typeof window==="undefined" || !("__TAURI_INTERNALS__" in window))
    throw new Error("Rollback requires the isolated DCH desktop app.");
  return verifyWorkspaceSelfDevRollbackReceipt(
    await invoke("rollback_siwc_workspace_edit",{rollbackId:applied.rollbackId}),applied);
}/** Only a native Tauri host may contact the credential-backed Responses API. */
export async function requestWorkspaceChat(request: WorkspaceChatRequest): Promise<WorkspaceChatReceipt> {
  if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
    throw new Error("Live ChatGPT requires the installed DCH desktop app.");
  }
  return verifyWorkspaceChatReceipt(await invoke("request_workspace_chat_answer", { request }));
}

/** Show a safe recovery instruction when a specific chat account is required. */
export function siwcDirectChatErrorMessage(error:unknown):string {
  const phase=typeof error==="string" ? error : error instanceof Error ? error.message : "";
  if(phase==="SIWC_EXPECTED_NATIVE_STATUS_RECEIPT_MISMATCH")
    return phase+": The requested native status tool did not return its matching receipt. Tool access has not been verified.";
  if(phase==="SIWC_EXPECTED_NATIVE_TOOL_CALL_MISSING")
    return phase+": ChatGPT did not return the required native DCH tool call. Tool access is not verified. No native tool receipt was produced; do not treat the model's text as a successful tool check. Check the selected ChatGPT provider and DCH version before retrying.";
  if(phase==="DCH_SAVED_SCENE_LOAD_BLOCKED" || phase==="DCH_SAVED_SCENE_NOT_PERSISTED")
    return "No matching saved DCH scene was available. Save your DCH project and selected Scene first, then send a new read-only inspection request. Unsaved UI edits were not treated as saved data.";
  if(phase.startsWith("DCH_SAVED_CATALOG_") || phase.startsWith("DCH_SAVED_SCENE_"))
    return phase+": The saved DCH project-store read was blocked or incomplete. The app did not edit projects or inspect live Foundry.";
  if(phase==="SIWC_MULTIPLE_ACCOUNTS_SELECT_REQUIRED" || phase==="SIWC_CHAT_ACCOUNT_SELECTION_INVALID")
    return phase+": Open Account at the bottom left. Under Account used for DCH chat, choose your plan-granted account and click Use this account for DCH chat. Failed messages are not resent automatically.";
  if(phase==="SIWC_CHAT_ACCOUNT_PLAN_NOT_GRANTED")
    return phase+": Choose a signed-in account with plan permission in the bottom-left Account menu.";
  if(phase==="SIWC_MODELS_HTTP_401")
    return phase+": The selected account's model-catalog request was unauthorized. Keep saved credentials; check account authorization before choosing to sign in again.";
  if(phase==="SIWC_MODELS_HTTP_403")
    return phase+": OpenAI blocked this model-catalog request due to permission or policy. Do not keep retrying or switch to API-key billing.";
  if(phase==="SIWC_MODELS_HTTP_429")
    return phase+": The catalog endpoint rate-limited the request. Do not resend prompts repeatedly.";
  if(phase==="SIWC_MODELS_HTTP_5XX")
    return phase+": The model-catalog service was unavailable. Keep your signed-in account and try again later.";
  if(phase==="SIWC_MODELS_SCHEMA_UNEXPECTED")
    return phase+": The account's catalog response does not match the documented SIWC models format. DCH did not guess an unverified model.";
  if(phase==="SIWC_MODELS_NO_VISIBLE" || phase==="SIWC_MODELS_EMPTY")
    return phase+": No display-visible ChatGPT-plan model was found in the selected account's catalog.";
  if(phase==="SIWC_MODELS_OVERSIZED")
    return phase+": The model catalog exceeded DCH's 2 MiB safety limit; no model was guessed.";
  if(phase==="SIWC_MODELS_JSON_INVALID" || phase==="SIWC_MODELS_EMPTY_BODY")
    return phase+": The model service returned an empty or unparseable catalog; no model was guessed.";
  if(phase==="SIWC_MODELS_REDIRECT" || phase==="SIWC_MODELS_HTTP_404" || phase==="SIWC_MODELS_HTTP_400")
    return phase+": Unexpected model-catalog endpoint response. DCH needs an integration check before trying again.";
  if(phase==="SIWC_MODELS_STREAM_INTERRUPTED" || phase==="SIWC_MODELS_NETWORK")
    return phase+": The model-catalog request could not complete over the network; your saved account was preserved.";  if(phase==="SIWC_REFRESH_LOGIN_REQUIRED")
    return phase+": Your saved ChatGPT session cannot be renewed. Sign in again to the same saved account; other account credentials were not used.";
  if(phase==="SIWC_REFRESH_TOO_EARLY" || phase==="SIWC_REFRESH_IN_PROGRESS")
    return phase+": A secure session renewal is not ready yet. Retry the new message after renewal is allowed; DCH did not sign you out.";
  if(phase==="SIWC_REFRESH_NETWORK" || phase==="SIWC_REFRESH_SERVER_UNAVAILABLE" || phase==="SIWC_REFRESH_RATE_LIMIT")
    return phase+": Automatic renewal was interrupted temporarily. DCH preserved the saved account. Do not repeatedly sign in.";
  if(phase.startsWith("SIWC_REFRESH_"))
    return phase+": DCH could not safely renew your saved sign-in. Your active saved account was not switched.";  if(phase==="SIWC_PLAN_REAUTHORIZE_REQUIRED")
    return phase+": Your selected account needs fresh authorization. Use the bottom-left Account menu to sign in again.";
  return phase || "DCH chat could not finish the response.";
}
/** Native OAuth plan-backed Responses chat, never an API-key billing fallback. */
export async function requestSiwcWorkspaceChat(request: WorkspaceChatRequest): Promise<WorkspaceChatReceipt> {
  if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
    throw new Error("ChatGPT plan inference requires the installed DCH desktop app.");
  }
  const reply = await invoke<WorkspaceChatReceipt>("request_workspace_siwc_chat_answer", { request });
  if (reply?.provider !== "chatgpt-subscription") {
    throw new Error("SIWC direct plan routing was not verified.");
  }
  const verified=verifyWorkspaceChatReceipt(reply, request.context);
  requireRequestedNativeStatus(request.userIntent, verified);
  if (verified.toolsUsed && verified.toolReceipt &&
      (verified.toolReceipt.operation==="dicebox.development.workspace-file-read-range" ||
       verified.toolReceipt.operation==="dicebox.development.workspace-edit-preview")) {
    // Copy and freeze only native-validated receipt data; never trust a model string.
    const pinned=Object.freeze({...verified,
      toolReceipt:Object.freeze({...verified.toolReceipt})}) as WorkspaceChatReceipt;
    nativeDevelopmentChatReceipts.add(pinned);
    return pinned;
  }
  return verified;
}/** Subscription-backed ChatGPT through the fixed Codex App Server adapter; never falls back to API billing. */
export async function requestManagedWorkspaceChat(request: WorkspaceChatRequest): Promise<WorkspaceChatReceipt> {
  if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
    throw new Error("Managed ChatGPT requires the installed DCH desktop app.");
  }
  const response = await invoke<WorkspaceChatReceipt>("request_workspace_managed_chat_answer", { request });
  if (!response || response.provider !== "chatgpt-subscription") {
    throw new Error("Managed ChatGPT provider did not verify subscription routing.");
  }
  return verifyWorkspaceChatReceipt(response);
}
export const WORKSPACE_BOOTSTRAP_STEPS = Object.freeze([
  "Inspect current project and app readiness (read-only)",
  "Prepare one bounded improvement proposal with an acceptance check",
  "Review and explicitly approve the proposed change",
  "Send a scoped work order to the established Codex workflow",
  "Validate tests and reread changed files before any promotion",
] as const);