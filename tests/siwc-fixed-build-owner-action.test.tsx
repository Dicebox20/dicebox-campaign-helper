import {describe,it,expect,vi} from "vitest";
import {readFileSync} from "node:fs";
import {resolve} from "node:path";
import {verifyFixedBuildReceipt,requestFixedBuild} from "../apps/campaign-helper-desktop/src/OwnerFixedBuild";
import type {invoke} from "@tauri-apps/api/core";
const actual=JSON.parse(readFileSync(resolve(process.cwd(),"tests/fixtures/t118-fixed-build-receipt.json"),"utf8"));
describe("fixed isolated compiler owner action",()=>{
 it("validates actual native compiler receipt and cross-language canonical digest",async()=>{
  const r=await verifyFixedBuildReceipt(actual);
  expect(r).toMatchObject({status:"PASS",sourceFiles:952,emittedFiles:177,emittedBytes:2682144,diagnostics:0,artifactTreeSha256:"6725406fa5be33c6213da6686e5decee255b2699c89529b6756ff41b82c3fe3c"});
 });
 it("accepts exact no-write cancellation and absent lookup",async()=>{
  expect(await verifyFixedBuildReceipt({schemaVersion:"dch.fixed-build-cancelled.v1",status:"CANCELLED_NO_WRITE",noWrite:true})).toEqual({status:"CANCELLED_NO_WRITE"});
  expect(await verifyFixedBuildReceipt({schemaVersion:"dch.fixed-build-lookup.v1",status:"ABSENT",noWrite:true})).toEqual({status:"ABSENT"});
 });
 it.each([
  ["promotion",{productionPromotion:true}],["runnable bundle",{runnableBundle:true}],["fake sandbox",{executionIsolation:"os-sandboxed"}],
  ["no approval",{ownerApproved:false}],["approval unconsumed",{approvalConsumed:false}],["wrong scope",{scope:"shell"}],
  ["wrong exit code",{exitCode:1}],["bad compiler pin",{compilerTreeSha256:"a".repeat(64)}],["extra command",{command:"cmd.exe"}],
  ["missing artifacts",{artifacts:[]}],["bad operation",{operationId:"bad"}],["wrong result counts",{compilerResult:{...actual.record.compilerResult,emittedFiles:999}}],
  ["modified otherwise-valid duration",{durationMs:123}],["missing source digest",{sourceTreeSha256:null}],
  ["bad artifact path",{artifacts:[{path:"../../unapproved.js",bytes:1,sha256:"b".repeat(64)}]}]
 ])("denies %s",async(_,patch)=>expect(verifyFixedBuildReceipt({...actual,record:{...actual.record,...patch}})).rejects.toThrow());
 it("rejects wrong receipt digest",async()=>expect(verifyFixedBuildReceipt({...actual,recordSha256:"0".repeat(64)})).rejects.toThrow());
 it("does not send a model-derived command, operation, path or approval to native",async()=>{
  const f=vi.fn(async()=>actual) as unknown as typeof invoke;
  expect((await requestFixedBuild("execute",f)).status).toBe("PASS");
  expect((await requestFixedBuild("lookup",f)).status).toBe("PASS");
  expect(f).toHaveBeenNthCalledWith(1,"execute_siwc_fixed_build");
  expect(f).toHaveBeenNthCalledWith(2,"lookup_siwc_fixed_build");
 });
 it("is hidden unless pinned native setup and is not a model-callable execution tool",()=>{
  const root=resolve(process.cwd(),"apps/campaign-helper-desktop");
  const read=(p:string)=>readFileSync(resolve(root,p),"utf8");
  expect(read("src/App.tsx")).toContain("<OwnerFixedBuild nativeAvailable={nativeCampaignDirectorAvailable} disabled={directorBusy} />");
  expect(read("src/OwnerFixedBuild.tsx")).toContain("if(!available)return null");
  const native=read("src-tauri/src/siwc_fixed_build_owner_action.rs");
  expect(native).toContain('std::env::var("DCH_FIXED_BUILD_EXECUTION")');
  expect(native).toContain('std::env::var("DCH_FIXED_BUILD_INTENT_SHA256")');
  expect(native).toContain("0x4|0x30|0x100");
  expect(native).toContain("workspace_root()");
  expect(native).toContain("spawn_blocking");
  for(const p of ["src-tauri/src/siwc_app_tools.rs","src-tauri/src/siwc_direct_chat.rs","src/workspace-chat.ts"]){
   expect(read(p)).not.toContain("execute_siwc_fixed_build");
   expect(read(p)).not.toContain("lookup_siwc_fixed_build");
  }
  expect(read("src-tauri/src/siwc_build_preview.rs")).toContain('"buildExecuted":false');
  expect(read("src-tauri/src/dev_sandbox.rs")).toContain("#[cfg(all(test, debug_assertions))]");
 });
});
