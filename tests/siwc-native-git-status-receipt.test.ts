import { describe, expect, it } from "vitest";
import { verifyWorkspaceChatReceipt, verifyWorkspaceGitStatusReceipt } from "../apps/campaign-helper-desktop/src/workspace-chat";
const common={
  operation:"dicebox.development.git-status-read",
  scope:"compile-time-bound-DCH-source-checkout",
  untrackedFilesIncluded:false,noWrite:true,noShell:true
};
const pass={...common,status:"PASS",source:"native-pinned-git-read-only",noFileNamesOrContents:true,
  trackedChangeEntries:29,stagedEntries:0,unstagedEntries:29,conflictedEntries:0};
const envelope=(toolReceipt:unknown)=>({operation:"dicebox.workspace.chat-answer",status:"PASS",
  answer:"Native Git status receipt",noWrite:true,toolsUsed:true,toolReceipt,approvalRequiredForChanges:true,
  provider:"chatgpt-subscription"});
const unavailable={...common,status:"UNAVAILABLE",reason:"DCH_GIT_SOURCE_NOT_OWNER_ENROLLED"};
describe("Native Git status receipt (T112 live frontend regression)",()=>{
  it("accepts exact native tracked counts through the real chat receipt validator",()=>{
    const result=verifyWorkspaceChatReceipt(envelope(pass)).toolReceipt;
    expect(result?.operation).toBe("dicebox.development.git-status-read");
    expect(result).toEqual(pass);
  });
  it("accepts a clean checkout",()=>expect(verifyWorkspaceGitStatusReceipt({...pass,trackedChangeEntries:0,unstagedEntries:0}).status).toBe("PASS"));
  it("accepts a two-sided conflict",()=>expect(verifyWorkspaceGitStatusReceipt({...pass,trackedChangeEntries:1,stagedEntries:1,unstagedEntries:1,conflictedEntries:1}).status).toBe("PASS"));
  it.each([
    ["wrong source",{source:"model"}],["write",{noWrite:false}],["shell",{noShell:false}],
    ["untracked",{untrackedFilesIncluded:true}],["filenames",{noFileNamesOrContents:false}],
    ["extra field",{path:"private"}],["scope",{scope:"other"}],["status",{status:"APPLIED"}],
    ["negative",{trackedChangeEntries:-1}],["fraction",{trackedChangeEntries:29.5}],
    ["numeric string",{trackedChangeEntries:"29"}],["cap",{trackedChangeEntries:49153}],
    ["staged overflow",{stagedEntries:30}],["unstaged overflow",{unstagedEntries:30}],
    ["conflict overflow",{conflictedEntries:30}],["unaccounted",{unstagedEntries:28}],
    ["conflict without staging",{conflictedEntries:1}]
  ])("rejects %s",(_,change)=>expect(()=>verifyWorkspaceChatReceipt(envelope({...pass,...change}))).toThrow(/Git-status receipt failed/));
  it.each([
    "DCH_GIT_BINARY_PIN_MISMATCH","DCH_GIT_BINARY_READ_DENIED","DCH_GIT_BINARY_UNAVAILABLE",
    "DCH_GIT_PLATFORM_NOT_ENROLLED","DCH_GIT_SOURCE_NOT_OWNER_ENROLLED",
    "DCH_GIT_STATUS_EXIT_DENIED","DCH_GIT_STATUS_OUTPUT_LIMIT","DCH_GIT_STATUS_PIPE_DENIED",
    "DCH_GIT_STATUS_PORCELAIN_INVALID","DCH_GIT_STATUS_READ_FAILED","DCH_GIT_STATUS_SPAWN_DENIED",
    "DCH_GIT_STATUS_TIME_LIMIT","DCH_GIT_STATUS_UNTRACKED_UNEXPECTED"
  ])("accepts native unavailability reason %s",reason=>{
    expect(verifyWorkspaceChatReceipt(envelope({...unavailable,reason})).toolReceipt).toEqual({...unavailable,reason});
  });
  it.each([
    ["unknown reason",{reason:"unknown"}],["fake counts",{trackedChangeEntries:0}],
    ["extra source",{source:"native-pinned-git-read-only"}],["write",{noWrite:false}],["shell",{noShell:false}]
  ])("rejects forged unavailable %s",(_,change)=>expect(()=>verifyWorkspaceGitStatusReceipt({...unavailable,...change})).toThrow());
  it("rejects wrong provider",()=>expect(()=>verifyWorkspaceChatReceipt({...envelope(pass),provider:"api-key"})).toThrow());
  it("rejects receipt without tool use",()=>expect(()=>verifyWorkspaceChatReceipt({...envelope(pass),toolsUsed:false})).toThrow());
  it("does not loosen unknown-operation rejection",()=>expect(()=>verifyWorkspaceChatReceipt(envelope({...pass,operation:"dicebox.other"}))).toThrow());
  it("preserves existing native runtime receipt",()=>expect(verifyWorkspaceChatReceipt(envelope({
    operation:"dicebox.development.runtime-status",status:"PASS",source:"native-tauri-process",
    noWrite:true,pid:22108,version:"0.1.0",identifier:"com.dicebox.campaign-helper",mainWindowRegistered:true,capability:"read-only-app-runtime-status"
  })).toolReceipt?.operation).toBe("dicebox.development.runtime-status"));
});