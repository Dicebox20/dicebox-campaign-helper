import { describe, expect, it } from "vitest";
import { verifyWorkspaceChatReceipt } from "../apps/campaign-helper-desktop/src/workspace-chat";

const native = {
  operation: "dicebox.development.runtime-status", status: "PASS",
  source: "native-tauri-process", pid: 12345, version: "0.1.0",
  identifier: "com.dicebox.campaign-helper.debug-harness", mainWindowRegistered: true,
  noWrite: true, capability: "read-only-app-runtime-status",
};
const envelope = (toolReceipt: unknown) => ({
  operation: "dicebox.workspace.chat-answer", status: "PASS", answer: "Native status",
  noWrite: true, toolsUsed: true, toolReceipt, approvalRequiredForChanges: true, provider: "chatgpt-subscription",
});

describe("exact native runtime status contract", () => {
  it("accepts the complete native status shape, including truthful absent window status", () => {
    expect(verifyWorkspaceChatReceipt(envelope(native)).toolReceipt).toEqual(native);
    expect(verifyWorkspaceChatReceipt(envelope({...native, mainWindowRegistered: false})).toolReceipt).toEqual({...native, mainWindowRegistered: false});
  });
  it("rejects missing capability", () => {
    const {capability: _, ...missing} = native;
    expect(() => verifyWorkspaceChatReceipt(envelope(missing))).toThrow();
  });
  it.each([
    ["wrong capability", {capability: "write"}],
    ["unexpected data", {privateData: "synthetic"}],
    ["false write marker", {noWrite: false}],
    ["out-of-range pid", {pid: 4294967296}],
    ["zero pid", {pid: 0}],
    ["fractional pid", {pid: 1.5}],
    ["string pid", {pid: "123"}],
    ["empty version", {version: " "}],
    ["control character in version", {version: "0.1.0\n"}],
    ["wrong identifier", {identifier: "other"}],
    ["nonboolean window", {mainWindowRegistered: "true"}],
  ])("rejects %s", (_, patch) => {
    expect(() => verifyWorkspaceChatReceipt(envelope({...native, ...patch}))).toThrow();
  });
  it("validates intermediate inspection receipts, not only the final result", () => {
    const valid = {...envelope(native), toolReceipts: [native, native]};
    expect(verifyWorkspaceChatReceipt(valid).toolReceipts).toHaveLength(2);
    expect(() => verifyWorkspaceChatReceipt({...valid, toolReceipts: [{...native, capability:"wrong"}, native]})).toThrow();
  });
});
