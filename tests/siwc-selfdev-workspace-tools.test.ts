import { describe, expect, it } from "vitest";
import {
  verifyWorkspaceChatReceipt, verifyWorkspaceSelfDevApplyReceipt, verifyWorkspaceSelfDevRollbackReceipt,
  type WorkspaceSelfDevEditPreview,
} from "../apps/campaign-helper-desktop/src/workspace-chat";

const shaA="a".repeat(64), shaB="b".repeat(64);
const preview:WorkspaceSelfDevEditPreview={
  operation:"dicebox.development.workspace-edit-preview",
  status:"PASS",source:"native-debug-workspace-file",
  relativePath:"apps/campaign-helper-desktop/src/ChatPanel.tsx",
  proposalId:"a".repeat(32),beforeSha256:shaA,afterSha256:shaB,
  oldText:"const old = true;",newText:"const old = false;",
  noWrite:true,requiresOwnerApproval:true,liveFoundryVerified:false
};
const read={
  operation:"dicebox.development.workspace-file-read",status:"PASS",
  source:"native-debug-workspace-file",relativePath:"docs/AGENTS.md",
  sha256:shaA,excerpt:"One source excerpt",truncated:false,
  noWrite:true,liveFoundryVerified:false
};
function envelope(toolReceipt:unknown){
  return {
    operation:"dicebox.workspace.chat-answer",status:"PASS",
    answer:"Native tool receipt recorded",noWrite:true,toolsUsed:true,
    toolReceipt,approvalRequiredForChanges:true,provider:"chatgpt-subscription"
  };
}
describe("DCH self-development source tools – frontend trust boundary",()=>{
  it("accepts a bounded native file read but not a write claim",()=>{
    expect(verifyWorkspaceChatReceipt(envelope(read)).toolReceipt?.operation)
      .toBe("dicebox.development.workspace-file-read");
  });
  it("accepts a verified no-write patch proposal only as a pending preview",()=>{
    const r=verifyWorkspaceChatReceipt(envelope(preview));
    expect(r.toolReceipt?.operation).toBe("dicebox.development.workspace-edit-preview");
    expect(r.noWrite).toBe(true);
  });
  it.each([
    ["wrong namespace/source",{source:"ui-supplied-workspace-context"}],
    ["claimed write",{noWrite:false}],
    ["forged application",{status:"APPLIED"}],
    ["no separate approval",{requiresOwnerApproval:false}],
    ["claimed live Foundry",{liveFoundryVerified:true}],
    ["missing nonce",{proposalId:"bad"}],
    ["path traversal",{relativePath:"../secrets.md"}],
    ["Windows path",{relativePath:"C:/Users/rujie/secret.md"}],
    ["wrong before hash",{beforeSha256:"short"}],
    ["same old/new",{newText:"const old = true;"}],
    ["extra credential",{accessToken:"credential!"}],
  ])("rejects %s",(_,change)=>{
    expect(()=>verifyWorkspaceChatReceipt(envelope({...preview,...change}))).toThrow();
  });
  it.each([
    ["unknown source",{source:"other"}],
    ["claimed changed",{noWrite:false}],
    ["added response credentials",{apiKey:"redacted"}],
    ["bad sha",{sha256:"not64"}],
    ["bad path",{relativePath:"../../.env"}],
    ["oversize excerpt",{excerpt:"x".repeat(8001)}],
  ])("rejects forged native read: %s",(_,change)=>{
    expect(()=>verifyWorkspaceChatReceipt(envelope({...read,...change}))).toThrow();
  });
  it("accepts only native apply receipts correlated to the exact pending preview",()=>{
    const result={
      operation:"dicebox.development.workspace-edit-apply",
      status:"APPLIED",source:"native-debug-workspace-file",
      relativePath:preview.relativePath,beforeSha256:shaA,afterSha256:shaB,
      ownerApproved:true,noFoundryWrite:true,backupRemoved:true,
      rollbackId:"b".repeat(32),rollbackAvailable:true
    };
    expect(verifyWorkspaceSelfDevApplyReceipt(result,preview).status).toBe("APPLIED");
    for(const bad of [
      {...result,status:"PASS"},
      {...result,relativePath:"docs/other.md"},
      {...result,afterSha256:shaA},
      {...result,ownerApproved:false},
      {...result,noFoundryWrite:false},
      {...result,backupRemoved:"yes"},
      {...result,unknownField:"credential"},
      {...result,rollbackId:"not-a-token"},
      {...result,rollbackId:"0".repeat(31)},
      {...result,rollbackId:"z".repeat(32)},
      {...result,rollbackAvailable:false},
    ])expect(()=>verifyWorkspaceSelfDevApplyReceipt(bad,preview)).toThrow();
  });
  it("accepts a one-use native rollback receipt only if hashes reverse the approved edit",()=>{
    const applied={
      operation:"dicebox.development.workspace-edit-apply" as const,
      status:"APPLIED" as const,source:"native-debug-workspace-file" as const,
      relativePath:preview.relativePath,beforeSha256:shaA,afterSha256:shaB,
      ownerApproved:true as const,noFoundryWrite:true as const,backupRemoved:true,
      rollbackId:"a".repeat(32),rollbackAvailable:true as const
    };
    const restored={
      operation:"dicebox.development.workspace-edit-rollback",
      status:"REVERTED",source:"native-debug-workspace-file",
      relativePath:preview.relativePath,beforeSha256:shaB,afterSha256:shaA,
      ownerApproved:true,noFoundryWrite:true,backupRemoved:true,rollbackConsumed:true
    };
    expect(verifyWorkspaceSelfDevRollbackReceipt(restored,applied).status).toBe("REVERTED");
    for(const bad of [
      {...restored,operation:"dicebox.development.workspace-edit-apply"},
      {...restored,status:"APPLIED"},
      {...restored,source:"chat-model-claimed"},
      {...restored,relativePath:"docs/other.md"},
      {...restored,beforeSha256:shaA},
      {...restored,afterSha256:shaB},
      {...restored,ownerApproved:false},
      {...restored,noFoundryWrite:false},
      {...restored,backupRemoved:"true"},
      {...restored,rollbackConsumed:false},
      {...restored,accessToken:"not-allowed"},
    ]) expect(()=>verifyWorkspaceSelfDevRollbackReceipt(bad,applied)).toThrow();
  });
});