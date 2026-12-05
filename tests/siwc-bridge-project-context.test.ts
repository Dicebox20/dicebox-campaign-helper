import {describe,expect,it} from "vitest";
import {readFileSync} from "node:fs";
import {resolve} from "node:path";
import { workspaceChatCitations } from "../apps/campaign-helper-desktop/src/workspace-chat-citations";
import {verifyWorkspaceChatReceipt,verifyWorkspaceBridgeProjectContextReceipt} from "../apps/campaign-helper-desktop/src/workspace-chat";
const tasks=[{taskId:"task-a",title:"Allowed task",status:"in_progress",hasBlocker:false,evidenceCount:1},{taskId:"task-b",title:"Blocked task",status:"blocked",hasBlocker:true,evidenceCount:0}];
const proof={schemaVersion:"dch.bridge-context.v1",operation:"dicebox.development.bridge-project-context",status:"PASS",
 source:"scoped-local-bridge-project-registry",nativeSource:"native-owner-enrolled-loopback-bridge-context",
 grantId:"synthetic-grant",projectKey:"synthetic-project",projectVersion:2,snapshotSequence:2,access:"reader",tasks,
 recordedClaimsOnly:true,untrustedText:true,noMessageBodies:true,noWrite:true,noShell:true,noSend:true,
 foremanAuthorityGranted:false,partnerDeliveryVerified:false,contextSha256:"a".repeat(64),pinnedLocalPeer:true,authenticatedReadCompleted:true};
const envelope=(toolReceipt:unknown)=>({operation:"dicebox.workspace.chat-answer",status:"PASS",
 answer:"Scoped project context",provider:"chatgpt-subscription",noWrite:true,toolsUsed:true,toolReceipt,approvalRequiredForChanges:true});
describe("Scoped native Bridge project context",()=>{
 it("accepts a bounded native reader receipt",()=>expect(verifyWorkspaceChatReceipt(envelope(proof)).toolReceipt).toEqual(proof));
 it.each([
 ["schema",{schemaVersion:"other"}],["source",{source:"model"}],["native source",{nativeSource:"model"}],
 ["peer",{pinnedLocalPeer:false}],["authenticated",{authenticatedReadCompleted:false}],["access",{access:"writer"}],
 ["grant",{grantId:"invalid grant"}],["project",{projectKey:""}],["version",{projectVersion:0}],["sequence",{snapshotSequence:1.5}],
 ["digest",{contextSha256:"invalid"}],["untrusted",{untrustedText:false}],["claims",{recordedClaimsOnly:false}],
 ["messages",{noMessageBodies:false}],["write",{noWrite:false}],["shell",{noShell:false}],["send",{noSend:false}],
 ["authority",{foremanAuthorityGranted:true}],["delivery",{partnerDeliveryVerified:true}],["extra",{privateMessage:"hidden"}],
 ["empty tasks",{tasks:[]}],["duplicate tasks",{tasks:[tasks[0],tasks[0]]}],["unsorted tasks",{tasks:[tasks[1],tasks[0]]}],
 ["invalid status",{tasks:[{...tasks[0],status:"applied"}]}],["oversized title",{tasks:[{...tasks[0],title:"x".repeat(241)}]}],
 ["task extra",{tasks:[{...tasks[0],resourcePath:"private"}]}],["bad evidence count",{tasks:[{...tasks[0],evidenceCount:51}]}]
 ])("rejects %s",(_,patch)=>expect(()=>verifyWorkspaceChatReceipt(envelope({...proof,...patch}))).toThrow());
 it("rejects missing flags and invalid provider",()=>{const {noSend,...missing}=proof;expect(()=>verifyWorkspaceBridgeProjectContextReceipt(missing)).toThrow();
 expect(()=>verifyWorkspaceChatReceipt({...envelope(proof),provider:"api-key"})).toThrow();});
 it("uses dedicated OS slot, fixed native route and strict zero-argument dispatch",()=>{
  const root=resolve(process.cwd(),"apps/campaign-helper-desktop");
  const read=(p:string)=>readFileSync(resolve(root,p),"utf8");
  const direct=read("src-tauri/src/siwc_direct_chat.rs"),tools=read("src-tauri/src/siwc_app_tools.rs"),native=read("src-tauri/src/siwc_bridge_project_context.rs"),transport=read("src-tauri/src/siwc_bridge_local_status.rs");
  expect(direct).toContain("validate_bridge_context_call(call)");
  expect(direct).toContain("spawn_blocking(crate::siwc_bridge_project_context::inspect)");
  expect(direct.indexOf("siwc_bridge_project_context::check_enrollment()")).toBeLessThan(direct.indexOf("let token = selected_token().await"));
  expect(tools).toContain('question.trim().eq_ignore_ascii_case("Call dch.bridge_project_context")');
  expect(tools).toContain('Some("dicebox.development.bridge-project-context")=>BRIDGE_CONTEXT_TOOL');
  expect(tools).toContain("recorded task titles are lower-trust");
  expect(native).toContain('CREDENTIAL_SERVICE:&str="com.dicebox.campaign-helper.bridge-context"');
  expect(native).toContain("keyring::v1::Entry::new(CREDENTIAL_SERVICE,grant)");
  expect(native).toContain("authenticated_get(LocalRoute::ProjectContext");
  expect(native).not.toContain("access-token");
  expect(transport).toContain('LocalRoute::ProjectContext=>("/v1/dch/project-context"');
  expect(transport).toContain("get_inner(PORT,route,pid,created,credential)");
  expect(transport.indexOf("peer::connected_owner(local.port()")).toBeLessThan(transport.indexOf("let mut token=credential()?"));
  // T187 moved citation projection out of App.tsx. Keep both the UI wiring
  // assertion and the actual projected, non-authoritative citation contract.
  expect(read("src/App.tsx")).toContain('from "./workspace-chat-citations"');
  expect(read("src/App.tsx")).toContain("workspaceChatCitations(receipt, sequence, request.context)");
  expect(workspaceChatCitations(envelope(proof),12)).toEqual([{
   citationId:"dbx:citation:bridge-project-context-12",
   recordId:"dch:selfdev:bridge-project-context:12",
   sourceId:"native-owner-enrolled-loopback-bridge-context",
   label:"Scoped Bridge project task metadata (recorded claims only; no execution authority)"
  }]);
 });
});
