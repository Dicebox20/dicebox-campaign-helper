/** Advisory status from the fixed native loopback helper. This validator checks
 * shape and consistency only; no Foundry peer, GM, world or module attestation. */
export type FoundryStatusOperation =
  | "dicebox.foundry.bridge-status"
  | "dicebox.foundry.harness-status"
  | "dicebox.foundry.helper-readiness";
export type WorkspaceFoundryStatusReceipt = Readonly<{
  operation: FoundryStatusOperation;
  status: "PASS";
  source: "native-dch-fixed-readonly-bridge";
  foundryState: "UNVERIFIED" | "PEER_RESPONDED_UNVERIFIED";
  bridgeListenerReachable: boolean;
  authenticatedReadCompleted: boolean;
  pairedClientResponseObserved: boolean;
  foundryPeerVerified: false;
  selectedWorldVerified: false;
  electedGmVerified: false;
  moduleSignatureVerified: false;
  capability: "bounded-read-only-status";
  noWrite: true;
  noFoundryWrite: true;
}>;

export function verifyWorkspaceFoundryStatusReceipt(value: unknown): WorkspaceFoundryStatusReceipt {
  const keys = ["operation","status","source","foundryState","bridgeListenerReachable",
    "authenticatedReadCompleted","pairedClientResponseObserved","foundryPeerVerified",
    "selectedWorldVerified","electedGmVerified","moduleSignatureVerified","capability","noWrite","noFoundryWrite"];
  if (!value || typeof value !== "object" || Array.isArray(value))
    throw new Error("Foundry status receipt failed native read-only provenance validation.");
  const r = value as Record<string, unknown>;
  if (Object.keys(r).length !== keys.length || Object.keys(r).some(key => !keys.includes(key)) ||
      (r.operation !== "dicebox.foundry.bridge-status" && r.operation !== "dicebox.foundry.harness-status" &&
       r.operation !== "dicebox.foundry.helper-readiness") ||
      r.status !== "PASS" || r.source !== "native-dch-fixed-readonly-bridge" ||
      typeof r.bridgeListenerReachable !== "boolean" || typeof r.authenticatedReadCompleted !== "boolean" ||
      typeof r.pairedClientResponseObserved !== "boolean" ||
      r.pairedClientResponseObserved !== r.authenticatedReadCompleted ||
      (r.authenticatedReadCompleted && !r.bridgeListenerReachable) ||
      r.foundryState !== (r.authenticatedReadCompleted ? "PEER_RESPONDED_UNVERIFIED" : "UNVERIFIED") ||
      r.foundryPeerVerified !== false || r.selectedWorldVerified !== false ||
      r.electedGmVerified !== false || r.moduleSignatureVerified !== false ||
      r.capability !== "bounded-read-only-status" || r.noWrite !== true || r.noFoundryWrite !== true)
    throw new Error("Foundry status receipt failed native read-only provenance validation.");
  return value as WorkspaceFoundryStatusReceipt;
}

export function foundryStatusCitationLabel(receipt: WorkspaceFoundryStatusReceipt): string {
  const name = receipt.operation === "dicebox.foundry.bridge-status" ? "Foundry bridge status"
    : receipt.operation === "dicebox.foundry.harness-status" ? "Foundry harness status" : "Foundry helper status";
  const outcome = receipt.authenticatedReadCompleted ? "authenticated helper response observed"
    : receipt.bridgeListenerReachable ? "listener reachable; authenticated read not completed"
    : "authenticated helper response not observed";
  return name + " (" + outcome + "; peer, world, GM and module unverified; no write)";
}
