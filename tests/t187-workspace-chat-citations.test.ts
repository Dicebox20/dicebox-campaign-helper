import { describe, expect, it } from "vitest";
import { workspaceChatCitations } from "../apps/campaign-helper-desktop/src/workspace-chat-citations";

const path="apps/campaign-helper-desktop/src/fixture.ts";
const digest="a".repeat(64);
const runtime={operation:"dicebox.development.runtime-status",status:"PASS",source:"native-tauri-process",pid:123,version:"0.1.0",identifier:"com.dicebox.campaign-helper.debug-relay-v1",mainWindowRegistered:true,noWrite:true,capability:"read-only-app-runtime-status"};
const range={operation:"dicebox.development.workspace-file-read-range",status:"PASS",source:"native-owner-enrolled-workspace-range",relativePath:path,sha256:digest,startByte:0,endByte:6,totalBytes:6,nextByte:null,excerpt:"BEFORE",truncated:false,noWrite:true,liveFoundryVerified:false};
const preview={operation:"dicebox.development.workspace-edit-preview",status:"PASS",source:range.source,relativePath:path,proposalId:"b".repeat(32),beforeSha256:digest,afterSha256:"c".repeat(64),oldText:"BEFORE",newText:"AFTER",noWrite:true,requiresOwnerApproval:true,liveFoundryVerified:false};
const envelope=(items:unknown[])=>({operation:"dicebox.workspace.chat-answer",status:"PASS",answer:"Native receipt evidence",noWrite:true,toolsUsed:items.length>0,toolReceipt:items.at(-1)??null,toolReceipts:items,approvalRequiredForChanges:true,provider:"chatgpt-subscription"});
describe("T187 native receipt citations",()=>{
  it("keeps the legacy single citation ID and label",()=>{
    const c=workspaceChatCitations({...envelope([runtime]),toolReceipts:undefined},5);
    expect(c).toEqual([{citationId:"dbx:citation:native-runtime-5",recordId:"dch:runtime:123",sourceId:"native-tauri-process",label:"Verified DCH runtime (PID 123)"}]);
  });
  it("shows ordered citations for every native read",()=>{
    const c=workspaceChatCitations(envelope([runtime,range]),7);
    expect(c.map(x=>x.sourceId)).toEqual([runtime.source,range.source]);
    expect(c.map(x=>x.citationId)).toEqual(["dbx:citation:native-runtime-7-1","dbx:citation:selfdev-range-7-2"]);
  });
  it("uses distinct citation IDs for repeated reads",()=>{
    const c=workspaceChatCitations(envelope([range,range]),8);
    expect(new Set(c.map(x=>x.citationId)).size).toBe(2);
  });
  it("shows both the range read and terminal no-write preview",()=>{
    const c=workspaceChatCitations(envelope([range,preview]),9);
    expect(c).toHaveLength(2);
    const [readCitation,previewCitation]=c;
    if(!readCitation||!previewCitation)throw new Error("Expected both native receipt citations.");
    expect(readCitation.label).toContain("Verified DCH source range");
    expect(previewCitation.label).toBe("DCH source edit preview ONLY (not applied; approval required)");
  });
  it("rejects a forged earlier receipt, even with a valid final receipt",()=>{
    expect(()=>workspaceChatCitations(envelope([{...runtime,noWrite:false},range]),10)).toThrow();
  });
  it("rejects a terminal proposal lacking matching preceding evidence",()=>{
    expect(()=>workspaceChatCitations(envelope([runtime,preview]),11)).toThrow();
  });
  it("rejects a mismatched legacy final receipt",()=>{
    expect(()=>workspaceChatCitations({...envelope([runtime,range]),toolReceipt:runtime},12)).toThrow();
  });
  it("does not add citations for ordinary chat",()=>{
    expect(workspaceChatCitations(envelope([]),13)).toEqual([]);
  });
  it("rejects more than four tool receipts",()=>{
    expect(()=>workspaceChatCitations(envelope([runtime,range,range,range,range]),14)).toThrow();
  });
});
