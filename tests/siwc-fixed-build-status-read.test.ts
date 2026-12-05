import {describe,it,expect} from "vitest";
import {readFileSync} from "node:fs";
import {resolve} from "node:path";
import {verifyWorkspaceFixedBuildStatusReceipt,fixedBuildCitationLabel} from "../apps/campaign-helper-desktop/src/fixed-build-status";
import {verifyWorkspaceChatReceipt} from "../apps/campaign-helper-desktop/src/workspace-chat";
const fixture=(n:string)=>JSON.parse(readFileSync(resolve(process.cwd(),"tests/fixtures/t119-"+n+".json"),"utf8"));
const pass=fixture("pass"),fail=fixture("fail"),unknown=fixture("unknown"),absent=fixture("absent"),disabled=fixture("disabled");
const chat=(r:unknown)=>({operation:"dicebox.workspace.chat-answer",status:"PASS",answer:"Native read outcome",provider:"chatgpt-subscription",noWrite:true,toolsUsed:true,toolReceipt:r,approvalRequiredForChanges:true});
describe("fixed build receipt read from native only",()=>{
 it.each([["pass",pass,"TERMINAL","PASS"],["fail",fail,"TERMINAL","FAIL"],["unknown",unknown,"RECONCILIATION_REQUIRED",null],["absent",absent,"ABSENT",null],["disabled",disabled,"UNAVAILABLE",null]])("accepts actual %s native summary",(_,v,l,s)=>{
  const r=verifyWorkspaceFixedBuildStatusReceipt(v);
  expect(r.lookupStatus).toBe(l);expect(r.result?.buildStatus??null).toBe(s);
  expect(verifyWorkspaceChatReceipt(chat(v)).toolReceipt).toEqual(v);
 });
 it("does not equate successful lookup with successful compiler outcome",()=>{
  const r=verifyWorkspaceFixedBuildStatusReceipt(fail);
  expect(r.status).toBe("PASS");expect(r.result?.buildStatus).toBe("FAIL");
  expect(r.result?.exitCode).toBe(2);expect(r.result?.emittedFiles).toBe(0);
  expect(r.result?.diagnostics[0]).toMatchObject({code:2322,line:1,path:"apps/campaign-helper-desktop/src/index.ts"});
  expect(fixedBuildCitationLabel(r)).toContain("FAIL");
  expect(fixedBuildCitationLabel(verifyWorkspaceFixedBuildStatusReceipt(absent))).not.toContain("PASS");
  expect(fixedBuildCitationLabel(verifyWorkspaceFixedBuildStatusReceipt(unknown))).toContain("reconciliation");
  expect(fixedBuildCitationLabel(verifyWorkspaceFixedBuildStatusReceipt(disabled))).toContain("unavailable");
 });
 it("uses actual full artifact receipt hashes and counts",()=>{
  const r=verifyWorkspaceFixedBuildStatusReceipt(pass);
  expect(r.result).toMatchObject({buildStatus:"PASS",sourceFiles:952,emittedFiles:177,emittedBytes:2682144,artifactTreeSha256:"6725406fa5be33c6213da6686e5decee255b2699c89529b6756ff41b82c3fe3c"});
 });
 it.each([
  ["approval",{executionAuthorized:true}],["promotion",{productionPromotion:true}],["bundle",{runnableBundle:true}],["send",{noSend:false}],
  ["extra content",{contents:"secret"}],["scope",{scope:"full-native-build"}],["source",{source:"model"}],["receipt flag",{receiptVerified:false}],
  ["status mismatch",{status:"UNAVAILABLE"}],["bad reason",{reason:"unknown"}],["missing result",{result:null}]
 ])("denies envelope %s",(_,patch)=>expect(()=>verifyWorkspaceChatReceipt(chat({...pass,...patch}))).toThrow());
 it.each([
  ["operation",{operationId:"bad"}],["compiler",{compilerTreeSha256:"a".repeat(64)}],["node",{nodeSha256:"a".repeat(64)}],["runner",{runnerSha256:"a".repeat(64)}],
  ["digest",{recordSha256:"bad"}],["exit",{exitCode:1}],["files",{emittedFiles:0}],["byte count",{emittedBytes:25*1024*1024}],
  ["approval",{ownerApprovedRecordedOperation:false}],["consumed",{approvalConsumed:false}],["extra command",{command:"cmd.exe"}],["diagnostic count",{diagnosticCount:1}],
  ["truncated",{diagnosticsTruncated:true}],["duration",{durationMs:-1}]
 ])("denies terminal %s",(_,patch)=>expect(()=>verifyWorkspaceFixedBuildStatusReceipt({...pass,result:{...pass.result,...patch}})).toThrow());
 it.each(["C:/Users/private.txt","../private.ts","apps/campaign-helper-desktop/src/.env.ts","node_modules/a/a.d.ts","apps/campaign-helper-desktop/src/credentials.ts","apps/campaign-helper-desktop/src/COM1.ts"])("denies unsafe diagnostic path %s",path=>{
  expect(()=>verifyWorkspaceFixedBuildStatusReceipt({...fail,result:{...fail.result,diagnostics:[{code:2322,category:1,path,line:1}]}})).toThrow();
 });
 it("rejects PASS with compiler error diagnostics",()=>{
  const r={...pass,result:{...pass.result,diagnosticCount:1,diagnostics:[{code:2322,category:1,path:null,line:null}]}};
  expect(()=>verifyWorkspaceFixedBuildStatusReceipt(r)).toThrow();
 });
 it("uses a separate read-only opt-in and never routes the owner action",()=>{
  const native=readFileSync(resolve(process.cwd(),"apps/campaign-helper-desktop/src-tauri/src/siwc_direct_chat.rs"),"utf8");
  const start=native.indexOf("} else if inspection_requested == Some(siwc_app_tools::FIXED_BUILD_STATUS_TOOL)");
  const end=native.indexOf("} else if inspection_requested == Some(siwc_app_tools::BRIDGE_CONTEXT_TOOL)",start);
  expect(start).toBeGreaterThan(0);expect(end).toBeGreaterThan(start);
  const branch=native.slice(start,end);
  expect(branch).toContain("DCH_FIXED_BUILD_STATUS_READ");expect(branch).toContain("DCH_FIXED_BUILD_STATUS_INTENT_SHA256");
  expect(branch).not.toContain("DCH_FIXED_BUILD_EXECUTION");expect(branch).not.toContain("execute_after_review");
  expect(native).toContain("siwc_fixed_build_status::display(&native_result)");
 });
 it("requires line redaction with path redaction",()=>{
  expect(()=>verifyWorkspaceFixedBuildStatusReceipt({...fail,result:{...fail.result,diagnostics:[{code:2322,category:1,path:null,line:1}]}})).toThrow();
  expect(verifyWorkspaceFixedBuildStatusReceipt({...fail,result:{...fail.result,diagnostics:[{code:2322,category:1,path:null,line:null}]}}).result?.diagnosticCount).toBe(1);
 });
 it("denies false terminal evidence in unavailable, absent or interrupted summaries",()=>{
  for(const r of [disabled,absent,unknown])expect(()=>verifyWorkspaceFixedBuildStatusReceipt({...r,receiptVerified:true,result:pass.result})).toThrow();
 });
 it.each([["START_DENIED",null],["TIMED_OUT",null],["LIMIT_EXCEEDED",null],["PROCESS_FAILED",17]])("recognizes terminal noncompiler outcome %s",(buildStatus,exitCode)=>{
  const r={...pass,result:{...pass.result,buildStatus,exitCode,sourceFiles:null,emittedFiles:null,emittedBytes:null,diagnosticCount:0,diagnostics:[],diagnosticsTruncated:false}};
  expect(verifyWorkspaceFixedBuildStatusReceipt(r).result?.buildStatus).toBe(buildStatus);
  expect(()=>verifyWorkspaceFixedBuildStatusReceipt({...r,result:{...r.result,sourceFiles:1}})).toThrow();
 });
});
