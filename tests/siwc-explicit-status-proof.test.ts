import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { requestSiwcWorkspaceChat, type WorkspaceChatRequest } from "../apps/campaign-helper-desktop/src/workspace-chat";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const context = { projectId: "dbx:project:fixture", sceneId: "dbx:scene:fixture", sceneRevision: 1, sceneCount: 1, entityCount: 0 };
const request = (userIntent: string): WorkspaceChatRequest => ({ userIntent, context, history: [] });
const runtime = {
  operation:"dicebox.development.runtime-status", status:"PASS", source:"native-tauri-process",
  pid:42, version:"0.1.0", identifier:"com.dicebox.campaign-helper.debug-harness",
  mainWindowRegistered:true, noWrite:true, capability:"read-only-app-runtime-status",
};
const foundry = {
  operation:"dicebox.foundry.bridge-status",status:"PASS",source:"native-dch-fixed-readonly-bridge",
  foundryState:"UNVERIFIED",bridgeListenerReachable:false,authenticatedReadCompleted:false,pairedClientResponseObserved:false,
  foundryPeerVerified:false,selectedWorldVerified:false,electedGmVerified:false,moduleSignatureVerified:false,
  capability:"bounded-read-only-status",noWrite:true,noFoundryWrite:true,
};
const envelope = (toolReceipt: unknown = null) => ({
  operation:"dicebox.workspace.chat-answer",status:"PASS",answer:"Synthetic native response",noWrite:true,
  toolsUsed:toolReceipt!==null,toolReceipt,approvalRequiredForChanges:true,provider:"chatgpt-subscription",
});

beforeEach(() => { vi.stubGlobal("window",{__TAURI_INTERNALS__:{}}); vi.mocked(invoke).mockReset(); });
afterEach(() => { vi.unstubAllGlobals(); });
describe("explicit native tool proof uses the requested operation", () => {
  it("rejects a plausible text-only reply for a required runtime status probe", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(envelope());
    await expect(requestSiwcWorkspaceChat(request("Call dch.runtime_status"))).rejects.toThrow();
  });
  it("rejects text-only ordinary tools checks", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(envelope());
    await expect(requestSiwcWorkspaceChat(request("What tools do you have?"))).rejects.toThrow();
  });
  it("rejects a valid but unrelated runtime receipt for an explicit Foundry probe", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(envelope(runtime));
    await expect(requestSiwcWorkspaceChat(request("Call dch_foundry.dbx_foundry_bridge_status"))).rejects.toThrow();
  });
  it("rejects the wrong Foundry operation", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(envelope({...foundry,operation:"dicebox.foundry.harness-status"}));
    await expect(requestSiwcWorkspaceChat(request("Call dch_foundry.dbx_foundry_bridge_status"))).rejects.toThrow();
  });
  it("accepts exact runtime evidence through the native request wrapper", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(envelope(runtime));
    const input = request("Call dch.runtime_status and report the verified result.");
    expect((await requestSiwcWorkspaceChat(input)).toolReceipt).toEqual(runtime);
    expect(invoke).toHaveBeenCalledExactlyOnceWith("request_workspace_siwc_chat_answer",{request:input});
  });
  it("accepts exact Foundry read evidence without requiring a verified peer", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(envelope(foundry));
    expect((await requestSiwcWorkspaceChat(request("Call dch_foundry.dbx_foundry_bridge_status"))).toolReceipt).toEqual(foundry);
  });
  it("allows ordinary text chat without making an unrelated tool mandatory", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(envelope());
    expect((await requestSiwcWorkspaceChat(request("Explain what runtime status means"))).toolsUsed).toBe(false);
  });
  it("does not interpret quoted tool names in ordinary text as a command", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(envelope());
    expect((await requestSiwcWorkspaceChat(request("Discuss the phrase Call dch.runtime_status"))).toolsUsed).toBe(false);
  });
});
