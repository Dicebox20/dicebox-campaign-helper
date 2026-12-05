import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { createHash } from "node:crypto";
import { verifyWorkspaceChatReceipt } from "../apps/campaign-helper-desktop/src/workspace-chat";
const root=process.cwd();
const relativePath="apps/campaign-helper-desktop/src/App.tsx";
const bytes=readFileSync(resolve(root,relativePath));
const hash=(v:string|Buffer)=>createHash("sha256").update(v).digest("hex");
const sha256=hash(bytes);
const envelope=(toolReceipt:unknown)=>({operation:"dicebox.workspace.chat-answer",status:"PASS",
 answer:"Native fixture receipt",noWrite:true,toolsUsed:true,toolReceipt,approvalRequiredForChanges:true,provider:"chatgpt-subscription"});
const accept=(r:unknown)=>verifyWorkspaceChatReceipt(envelope(r)).toolReceipt;
const page=(startByte:number,endByte:number)=>({operation:"dicebox.development.workspace-file-read-range",status:"PASS",
 source:"native-owner-enrolled-workspace-range",relativePath,sha256,startByte,endByte,totalBytes:bytes.length,
 nextByte:endByte<bytes.length?endByte:null,excerpt:bytes.subarray(startByte,endByte).toString("utf8"),
 truncated:endByte<bytes.length,noWrite:true,liveFoundryVerified:false});
const a=page(0,128),b=page(128,256);
const inputs=["apps/campaign-helper-desktop/src-tauri/Cargo.toml","apps/campaign-helper-desktop/src-tauri/src/lib.rs",
 "apps/campaign-helper-desktop/src-tauri/src/siwc_test_runner.rs","apps/campaign-helper-desktop/src-tauri/src/siwc_workspace_edits.rs",
 relativePath,"apps/campaign-helper-desktop/src/ChatPanel.tsx","apps/campaign-helper-desktop/src/DevelopmentReviewBubble.tsx","package.json"];
const digest=createHash("sha256");
const files=inputs.map(relativePath=>{const content=readFileSync(resolve(root,relativePath));const sha256=hash(content);
 const prefix=Buffer.alloc(8);prefix.writeBigUInt64BE(BigInt(Buffer.byteLength(relativePath)));digest.update(prefix);digest.update(relativePath);
 const size=Buffer.alloc(8);size.writeBigUInt64BE(BigInt(content.length));digest.update(size);digest.update(sha256);
 return {relativePath,sha256,bytes:content.length};});
const sampleDigest=digest.digest("hex");
const inventory={operation:"dicebox.development.build-source-inventory",status:"SOURCE_INVENTORY_ONLY",
 source:"native-owner-enrolled-checkout",noWrite:true,buildExecuted:false,ownerBuildApprovalRequired:true,promotionEligible:false,
 candidateDigest:null,sourceGitHead:null,sourceGitTree:null,dirtyState:"NOT_VERIFIED",scope:"fixed-allowlisted-files-not-whole-checkout",
 sampleDigest,files,foundryWritesVerified:false};
const preview={operation:"dicebox.development.build-preview",status:"PASS",previewStatus:"NO_WRITE_ONLY",source:"native-owner-enrolled-source-inventory",
 schemaVersion:"dch.build-preview.v1",suiteId:"selfdev-contracts",buildProfile:"disposable-debug",
 requestSha256:hash(JSON.stringify({buildProfile:"disposable-debug",schemaVersion:"dch.build-preview.v1",suiteId:"selfdev-contracts"})),
 sourceSampleSha256:sampleDigest,sourceGitHead:null,sourceGitTree:null,dirtyState:"NOT_VERIFIED",writerLease:"NOT_VERIFIED",
 noWrite:true,noFoundryWrite:true,buildExecuted:false,ownerApproved:false,requiresOwnerApproval:true,promotionEligible:false,foundryWritesVerified:false};
const oldText=a.excerpt.slice(0,8);
const edit={operation:"dicebox.development.workspace-edit-preview",status:"PASS",source:"native-owner-enrolled-workspace-range",
 relativePath,proposalId:"b".repeat(32),beforeSha256:sha256,afterSha256:"c".repeat(64),oldText,newText:"// preview only",noWrite:true,
 requiresOwnerApproval:true,liveFoundryVerified:false};
describe("Combined development receipt chain (isolated fixtures, not live execution)",()=>{
 it("accepts successive actual-source byte ranges",()=>{expect(bytes.length).toBeGreaterThan(65536);expect(accept(a)).toEqual(a);expect(accept(b)).toEqual(b);
 expect(a.sha256).toBe(b.sha256);expect(a.nextByte).toBe(b.startByte);expect(a.excerpt+b.excerpt).toBe(bytes.subarray(0,256).toString("utf8"));});
 it.each([["scope",{relativePath:"database/private.json"}],["traversal",{relativePath:"apps/campaign-helper-desktop/src/../package.json"}],
 ["wrong excerpt length",{excerpt:"bad"}],["wrong next page",{nextByte:129}],["false completeness",{truncated:false}],["false noWrite",{noWrite:false}],
 ["forged Foundry verification",{liveFoundryVerified:true}],["bad digest",{sha256:"bad"}],["extra field",{extra:true}]])("rejects range %s",(_,patch)=>expect(()=>accept({...a,...patch})).toThrow());
 it("accepts the exact source inventory as inspection only",()=>expect(accept(inventory)).toEqual(inventory));
 it.each([["build executed",{buildExecuted:true}],["promotion",{promotionEligible:true}],["Git head",{sourceGitHead:"a".repeat(40)}],
 ["missing file",{files:files.slice(0,7)}],["wrong path",{files:files.map((f,i)=>i===0?{...f,relativePath:"other"}:f)}]])("rejects inventory %s",(_,patch)=>expect(()=>accept({...inventory,...patch})).toThrow());
 it("accepts a fixed no-write build preview bound to the source sample",()=>{expect(accept(preview)).toEqual(preview);expect(preview.sourceSampleSha256).toBe(inventory.sampleDigest);});
 it.each([["owner approved",{ownerApproved:true}],["build executed",{buildExecuted:true}],["promotion",{promotionEligible:true}],
 ["writer verified",{writerLease:"VERIFIED"}],["wrong profile",{buildProfile:"production"}],["bad digest",{sourceSampleSha256:"unknown"}],
 ["no owner approval",{requiresOwnerApproval:false}],["extra field",{command:"cargo build"}]])("rejects preview %s",(_,patch)=>expect(()=>accept({...preview,...patch})).toThrow());
 it("accepts an exact large-source edit preview with separate owner approval",()=>expect(accept(edit)).toEqual(edit));
 it.each([["write claim",{noWrite:false}],["approval bypass",{requiresOwnerApproval:false}],["path escape",{relativePath:"database/private.json"}],
 ["invalid proposal",{proposalId:"x"}],["same replacement",{newText:oldText}],["bad source",{source:"model"}]])("rejects edit %s",(_,patch)=>expect(()=>accept({...edit,...patch})).toThrow());
});