import {describe,expect,it} from "vitest";
import {readFileSync} from "node:fs";
import {resolve} from "node:path";
import {verifyWorkspaceChatReceipt,verifyWorkspaceLocalBridgeStatusReceipt} from "../apps/campaign-helper-desktop/src/workspace-chat";
const proof={operation:"dicebox.development.bridge-status-read",status:"PASS",
 source:"native-owner-enrolled-loopback-bridge-status",authenticatedReadCompleted:true,pinnedLocalPeer:true,
 journalIntegrityOk:true,safeOperation:true,responseSha256:"a".repeat(64),dchCallerEnrolled:false,
 foremanAuthorityGranted:false,partnerDeliveryVerified:false,noWrite:true,noShell:true,noSend:true};
const envelope=(toolReceipt:unknown)=>({operation:"dicebox.workspace.chat-answer",status:"PASS",
 answer:"Native local Bridge status",provider:"chatgpt-subscription",noWrite:true,toolsUsed:true,
 toolReceipt,approvalRequiredForChanges:true});
describe("Owner-enrolled native Bridge status receipt",()=>{
 it("accepts redacted authenticated status through the real chat validator",()=>expect(verifyWorkspaceChatReceipt(envelope(proof)).toolReceipt).toEqual(proof));
 it("accepts truthful unsafe journal and grants no authority",()=>expect(verifyWorkspaceLocalBridgeStatusReceipt({...proof,journalIntegrityOk:false,safeOperation:false}).foremanAuthorityGranted).toBe(false));
 it.each([
 ["wrong source",{source:"model"}],["unauthenticated",{authenticatedReadCompleted:false}],["unpinned",{pinnedLocalPeer:false}],
 ["journal type",{journalIntegrityOk:"true"}],["inconsistent safe",{safeOperation:false}],["bad digest",{responseSha256:"invalid"}],
 ["caller authority",{dchCallerEnrolled:true}],["foreman authority",{foremanAuthorityGranted:true}],["delivery",{partnerDeliveryVerified:true}],
 ["write",{noWrite:false}],["shell",{noShell:false}],["send",{noSend:false}],["raw secret",{token:"private"}],["raw journal",{messages:[]}],
 ["wrong operation",{operation:"dicebox.other"}],["wrong status",{status:"APPLIED"}]
 ])("rejects %s",(_,patch)=>expect(()=>verifyWorkspaceChatReceipt(envelope({...proof,...patch}))).toThrow());
 it("rejects missing fields",()=>{const {noSend,...missing}=proof;expect(()=>verifyWorkspaceLocalBridgeStatusReceipt(missing)).toThrow();});
 it("rejects provider mismatch and receipt with no tool use",()=>{expect(()=>verifyWorkspaceChatReceipt({...envelope(proof),provider:"api-key"})).toThrow();
 expect(()=>verifyWorkspaceChatReceipt({...envelope(proof),toolsUsed:false})).toThrow();});
 it("uses the supported native function registry, not hosted MCP",()=>{
  const root=resolve(process.cwd(),"apps/campaign-helper-desktop");
  const direct=readFileSync(resolve(root,"src-tauri/src/siwc_direct_chat.rs"),"utf8");
  const tools=readFileSync(resolve(root,"src-tauri/src/siwc_app_tools.rs"),"utf8");
  const native=readFileSync(resolve(root,"src-tauri/src/siwc_bridge_local_status.rs"),"utf8");
  expect(direct).toContain("validate_bridge_status_call(call)");
  expect(direct).toContain("spawn_blocking(crate::siwc_bridge_local_status::inspect)");
  expect(direct).not.toContain("siwc_bridge_mcp_probe");
  expect(direct.indexOf("siwc_bridge_local_status::check_enrollment()")).toBeLessThan(direct.indexOf("let token = selected_token().await"));
  expect(tools).toContain('question.trim().eq_ignore_ascii_case("Call dch.bridge_status_read")');
  expect(tools).toContain('Some("dicebox.development.bridge-status-read")=>BRIDGE_STATUS_TOOL');
  expect(native.indexOf("peer::connected_owner(local.port()")).toBeLessThan(native.indexOf("let mut token=credential()?"));
  expect(native).toContain("LocalRoute::Status=>(\"/v1/status\"");
  expect(native).not.toContain("POST /v1/");
 });
});