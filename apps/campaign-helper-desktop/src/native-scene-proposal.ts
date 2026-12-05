import { reviewCampaignDirectorFunctionCall, type DirectorReviewReceipt } from "@dicebox/director";
import { serializeSceneDocument, type SceneDocument } from "@dicebox/scene";
import type { WorkspaceChatRequest, WorkspaceSceneProposalReceipt } from "./workspace-chat";

/**
 * Normalize a native, persisted-store-checked MODEL SUGGESTION into the existing
 * deterministic preview/approval path. This is intentionally not an attested
 * model identity or approval. The DCH engine remains the sole scene writer.
 */
export function normalizeNativeSceneProposalForReview(input: Readonly<{
  receipt: WorkspaceSceneProposalReceipt;
  request: WorkspaceChatRequest;
  document: SceneDocument;
  activeProjectId: string;
}>): Extract<DirectorReviewReceipt, {status: "PASS"}> {
  const { receipt, request, document } = input;
  if (receipt.projectId !== input.activeProjectId ||
      receipt.projectId !== request.context.projectId ||
      receipt.sceneId !== request.context.sceneId ||
      receipt.sceneId !== document.id ||
      receipt.savedSceneRevision !== request.context.sceneRevision ||
      receipt.commandCandidate.baseRevision !== document.revision ||
      receipt.ownerApprovalGranted !== false ||
      receipt.executionPerformed !== false ||
      receipt.provenance.authorshipVerified !== false ||
      receipt.provenance.executableSceneCommandOriginSupplied !== false) {
    throw new Error("Native Scene proposal is not bound to the exact active saved Scene base.");
  }
  const candidate = receipt.commandCandidate;
  const typed = reviewCampaignDirectorFunctionCall(document, {
    id: receipt.callId,
    type: "function_call",
    name: "propose_scene_command",
    arguments: JSON.stringify({
      commandId: candidate.commandId,
      baseRevision: candidate.baseRevision,
      entityId: candidate.entityId,
      deltaX: candidate.deltaX,
      deltaY: candidate.deltaY,
      reason: receipt.provenance.modelReasonUntrusted,
    }),
  });
  if (typed.status !== "PASS") {
    throw new Error("Native Scene proposal failed deterministic DCH Scene validation: " + typed.code);
  }
  return {
    ...typed,
    command: {
      ...typed.command,
      origin: {
        kind: "ai-suggestion",
        principalId: "siwc-model-origin-unverified",
        reason: "Model-suggested, authorship not attested: " + receipt.provenance.modelReasonUntrusted,
      },
    },
  };
}

/** Also prevent API-key model answers from being mislabeled local AI fixtures. */
export function normalizeExternalDirectorReviewOrigin(
  review: DirectorReviewReceipt, provider: "api-key",
): DirectorReviewReceipt {
  if (review.status !== "PASS") return review;
  return {
    ...review,
    command: {
      ...review.command,
      origin: {
        kind: "ai-suggestion",
        principalId: provider + "-model-origin-unverified",
        reason: "Model-suggested, authorship not attested: " + review.command.origin.reason,
      },
    },
  };
}

/** Second, independent native persisted-store reread after model completion. */
export function verifyNativeSceneProposalSavedReread(input: Readonly<{
  receipt: WorkspaceSceneProposalReceipt;
  activeProjectId: string;
  activeSceneId: string;
  currentDocument: SceneDocument;
  savedProject: Readonly<{ projectId: string; generation: number; contentSha256: string }>;
  savedScenes: readonly SceneDocument[];
}>): void {
  const { receipt, activeProjectId, activeSceneId, currentDocument, savedProject, savedScenes } = input;
  const exactScene = savedScenes.filter((scene) => scene.id === receipt.sceneId);
  if (savedProject.projectId !== activeProjectId ||
      receipt.projectId !== activeProjectId ||
      receipt.sceneId !== activeSceneId ||
      receipt.sceneId !== currentDocument.id ||
      savedProject.generation !== receipt.projectGeneration ||
      savedProject.contentSha256.toLowerCase() !== receipt.savedProjectContentSha256.toLowerCase() ||
      exactScene.length !== 1 ||
      receipt.savedSceneRevision !== currentDocument.revision ||
      serializeSceneDocument(exactScene[0]!) !== serializeSceneDocument(currentDocument)) {
    throw new Error("Native Scene proposal no longer matches the independently reread saved project and Scene.");
  }
}
