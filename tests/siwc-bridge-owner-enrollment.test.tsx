import {describe,expect,it,vi} from "vitest";
import {readFileSync} from "node:fs";
import {resolve} from "node:path";
import {verifyOwnerPreparationReceipt,prepareOwnerBridgeEnrollment} from "../apps/campaign-helper-desktop/src/OwnerBridgeEnrollment";
import type {invoke} from "@tauri-apps/api/core";
const schemaVersion="dch.context-enrollment-preparation.v1";
const request={projectKey:"synthetic-project",expectedVersion:2,operationId:"issue-once",grantId:"synthetic-grant",
 principal:{platform:"other",projectId:"synthetic-project",conversationId:"dch-install-"+"a".repeat(32),actorId:"dch-context-reader"},
 taskIds:["task-a","task-b"],ttlSeconds:120,authorityReference:"Synthetic owner review",tokenSha256:"b".repeat(64)};
const prepared={schemaVersion,status:"PREPARED_NOT_GRANTED",intentSha256:"a".repeat(64),credentialStoredInOsVault:true,
 rawCredentialReturned:false,grantRecorded:false,foremanAuthorityGranted:false,noMessageSent:true,grantRequest:request};
const cancelled={schemaVersion,status:"CANCELLED_NO_WRITE",noWrite:true,grantRecorded:false,noMessageSent:true};
describe("owner-only Bridge enrollment preparation",()=>{
 it("accepts only digest-only prepared request",()=>expect(verifyOwnerPreparationReceipt(prepared)).toEqual({status:"PREPARED_NOT_GRANTED",request}));
 it("accepts exact cancellation with no write",()=>expect(verifyOwnerPreparationReceipt(cancelled)).toEqual({status:"CANCELLED_NO_WRITE"}));
 it.each([
 ["grant already recorded",{grantRecorded:true}],["raw credential",{rawCredentialReturned:true}],["foreman authority",{foremanAuthorityGranted:true}],
 ["message sent",{noMessageSent:false}],["credential not stored",{credentialStoredInOsVault:false}],["intent pin malformed",{intentSha256:"not-a-digest"}],
 ["unexpected extra",{rawCredential:"hidden"}],["false success",{status:"PASS"}],["wrong schema",{schemaVersion:"other"}],
 ["missing exact scope",{grantRequest:null}],["raw credential in request",{grantRequest:{...request,token:"hidden"}}],
 ["wrong digest",{grantRequest:{...request,tokenSha256:"dchctx_"+"a".repeat(64)}}],["invalid task",{grantRequest:{...request,taskIds:["task with space"]}}],
 ["unsorted tasks",{grantRequest:{...request,taskIds:["task-b","task-a"]}}],["duplicate tasks",{grantRequest:{...request,taskIds:["task-a","task-a"]}}],
 ["empty scope",{grantRequest:{...request,taskIds:[]}}],["excess tasks",{grantRequest:{...request,taskIds:Array.from({length:17},(_,i)=>"t"+i)}}],
 ["wrong project",{grantRequest:{...request,principal:{...request.principal,projectId:"other"}}}],
 ["native identity impersonation",{grantRequest:{...request,principal:{...request.principal,platform:"chatgpt"}}}],
 ["bad actor",{grantRequest:{...request,principal:{...request.principal,actorId:"foreman"}}}],
 ["bad installation",{grantRequest:{...request,principal:{...request.principal,conversationId:"other"}}}],
 ["unbounded ttl",{grantRequest:{...request,ttlSeconds:86401}}],["bad version",{grantRequest:{...request,expectedVersion:0}}],
 ["invisible authority",{grantRequest:{...request,authorityReference:"Synthetic\nApprove"}}],
 ["oversized authority",{grantRequest:{...request,authorityReference:"a".repeat(181)}}]
 ])("denies %s",(_,patch)=>expect(()=>verifyOwnerPreparationReceipt({...prepared,...patch})).toThrow());
 it("rejects false cancellation",()=>expect(()=>verifyOwnerPreparationReceipt({...cancelled,noWrite:false})).toThrow());
 it("UI sends only a zero-argument native preparation request, no grant inputs",async()=>{
  const native=vi.fn(async()=>prepared) as unknown as typeof invoke;
  const result=await prepareOwnerBridgeEnrollment(native);
  expect(native).toHaveBeenCalledExactlyOnceWith("prepare_siwc_bridge_owner_enrollment");
  expect(result.status).toBe("PREPARED_NOT_GRANTED");
 });
 it("uses existing collapsed connection details, no model callable tool or generic IPC grant",()=>{
  const root=resolve(process.cwd(),"apps/campaign-helper-desktop");
  const read=(p:string)=>readFileSync(resolve(root,p),"utf8");
  const app=read("src/App.tsx"),ui=read("src/OwnerBridgeEnrollment.tsx"),native=read("src-tauri/src/siwc_bridge_owner_action.rs"),lib=read("src-tauri/src/lib.rs");
  const tools=read("src-tauri/src/siwc_app_tools.rs"),direct=read("src-tauri/src/siwc_direct_chat.rs"),chat=read("src/workspace-chat.ts");
  const section=app.slice(app.indexOf("<summary>Connection details</summary>"),app.indexOf("account={<SiwcConnectionPanel"));
  expect(section).toContain("<OwnerBridgeEnrollment nativeAvailable={nativeCampaignDirectorAvailable} disabled={directorBusy} />");
  expect(ui).toContain("if(!available)return null");
  expect(ui).toContain("readOnly rows={7}");
  expect(ui).not.toContain("navigator.clipboard");
  expect(native).toContain('std::env::var("DCH_BRIDGE_CONTEXT_PREPARATION")');
  expect(native).toContain('std::env::var("DCH_BRIDGE_CONTEXT_INTENT_SHA256")');
  expect(native).toContain('app_local_data_dir()');
  expect(native).toContain('0x0000_0100');
  expect(native).toContain('prepare_after_review(first');
  expect(lib).toContain("siwc_bridge_owner_action::prepare_siwc_bridge_owner_enrollment");
  for(const text of [tools,direct,chat]){expect(text).not.toContain("prepare_siwc_bridge_owner_enrollment");expect(text).not.toContain("bridge_dch_context_grant_issue");}
 });
});
