import { describe, expect, it } from "vitest";
import { verifyWorkspaceChatReceipt } from "../apps/campaign-helper-desktop/src/workspace-chat";
import { workspaceChatCitations } from "../apps/campaign-helper-desktop/src/workspace-chat-citations";

const operations = ["dicebox.foundry.bridge-status", "dicebox.foundry.harness-status", "dicebox.foundry.helper-readiness"] as const;
const receipt = (operation: typeof operations[number], reachable = false, responded = false) => ({
  operation, status: "PASS", source: "native-dch-fixed-readonly-bridge",
  foundryState: responded ? "PEER_RESPONDED_UNVERIFIED" : "UNVERIFIED",
  bridgeListenerReachable: reachable, authenticatedReadCompleted: responded, pairedClientResponseObserved: responded,
  foundryPeerVerified: false, selectedWorldVerified: false, electedGmVerified: false, moduleSignatureVerified: false,
  capability: "bounded-read-only-status", noWrite: true, noFoundryWrite: true,
});
const envelope = (toolReceipt: unknown) => ({
  operation: "dicebox.workspace.chat-answer", status: "PASS", answer: "Synthetic native receipt fixture",
  noWrite: true, toolsUsed: true, toolReceipt, approvalRequiredForChanges: true, provider: "chatgpt-subscription",
});

describe("Foundry native status presentation contract", () => {
  for (const operation of operations) {
    it.each([[false, false], [true, false], [true, true]])(
      operation + " accepts reachable=%s responded=%s without promoting Foundry readiness",
      (reachable, responded) => {
        const native = receipt(operation, reachable, responded);
        const result = verifyWorkspaceChatReceipt(envelope(native));
        expect(result.toolReceipt).toEqual(native);
        const [citation] = workspaceChatCitations(result, 7);
        expect(citation?.sourceId).toBe(native.source);
        expect(citation?.label).toContain("unverified");
        expect(citation?.label).not.toContain("Foundry ready");
      });
  }
  it.each([
    ["wrong status", {status:"READY"}],
    ["wrong source", {source:"model"}],
    ["wrong capability", {capability:"write"}],
    ["unknown state", {foundryState:"READY"}],
    ["unsupported peer proof", {foundryPeerVerified:true}],
    ["unsupported world proof", {selectedWorldVerified:true}],
    ["unsupported GM proof", {electedGmVerified:true}],
    ["unsupported module proof", {moduleSignatureVerified:true}],
    ["write", {noWrite:false}],
    ["Foundry write", {noFoundryWrite:false}],
    ["response without listener", {authenticatedReadCompleted:true, pairedClientResponseObserved:true, foundryState:"PEER_RESPONDED_UNVERIFIED"}],
    ["inconsistent response booleans", {bridgeListenerReachable:true, authenticatedReadCompleted:true}],
    ["inconsistent response state", {bridgeListenerReachable:true, authenticatedReadCompleted:true, pairedClientResponseObserved:true}],
    ["invented response state", {foundryState:"PEER_RESPONDED_UNVERIFIED"}],
    ["string listener", {bridgeListenerReachable:"true"}],
    ["extra field", {worldName:"synthetic"}],
  ])("rejects %s", (_, patch) => {
    expect(() => verifyWorkspaceChatReceipt(envelope({...receipt(operations[0]),...patch}))).toThrow();
  });
  it("rejects missing exact receipt fields", () => {
    const {moduleSignatureVerified: _, ...missing} = receipt(operations[0]);
    expect(() => verifyWorkspaceChatReceipt(envelope(missing))).toThrow();
  });
  it("rejects a Foundry status receipt on an unauthorized provider", () => {
    expect(() => verifyWorkspaceChatReceipt({...envelope(receipt(operations[0])),provider:"api-key"})).toThrow();
  });
  it("does not implicitly authorize Foundry tools in the restricted development inspection sequence", () => {
    const native = receipt(operations[0]);
    expect(() => verifyWorkspaceChatReceipt({...envelope(native), toolReceipts:[native]})).toThrow();
  });
});
