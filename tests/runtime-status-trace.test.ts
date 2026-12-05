import { describe, expect, it } from "vitest";
import { DEBUG_RUNTIME_IDENTIFIER, RELAY_RUNTIME_IDENTIFIER, MAX_RUNTIME_TRACE_LOG_BYTES, verifyCapturedRuntimeStatusTrace } from "../tools/runtime-status-trace";

const expected = {pid:12345,version:"0.1.0",binarySha256:"a".repeat(64)};
const native = {
  operation:"dicebox.development.runtime-status",status:"PASS",source:"native-tauri-process",
  pid:expected.pid,version:expected.version,identifier:"com.dicebox.campaign-helper.debug-harness",
  mainWindowRegistered:true,noWrite:true,capability:"read-only-app-runtime-status",
};
const trace = {
  schemaVersion:"0.1.0",operation:"dicebox.workspace.chat-answer",status:"PASS",provider:"chatgpt-subscription",
  toolsUsed:true,noWrite:true,approvalRequiredForChanges:true,continuationCompleted:true,
  callIdSha256:"b".repeat(64),toolReceipt:native,
};
const encode = (s:string) => new TextEncoder().encode(s);
const marker = (r:unknown) => "DBX_RUNTIME_TOOL_RECEIPT "+JSON.stringify(r);
const log = (r:unknown=trace) => encode("Synthetic startup log\r\n"+marker(r)+"\r\n");
describe("offline disposable native runtime trace checker", () => {
  it("returns only bounded shape evidence, never live attestation or launch authority", () => {
    const proof = verifyCapturedRuntimeStatusTrace(log(),expected);
    expect(proof).toMatchObject({classification:"TRACE_SHAPE_MATCHED_NOT_LIVE_ATTESTATION",
      pid:expected.pid,version:expected.version,expectedBinarySha256:expected.binarySha256,
      callIdSha256:trace.callIdSha256,liveModelVerified:false,launchAuthorized:false,noWrite:true});
    expect(proof.traceSha256).toMatch(/^[a-f0-9]{64}$/);
    expect(proof).toEqual(verifyCapturedRuntimeStatusTrace(log(),expected));
  });
  it.each([
    ["missing continuation",{continuationCompleted:false}],
    ["wrong provider",{provider:"api-key"}],
    ["no tool use",{toolsUsed:false}],
    ["bad call hash",{callIdSha256:"raw-id"}],
    ["extra raw data",{account:"synthetic-private"}],
    ["wrong source",{toolReceipt:{...native,source:"model"}}],
    ["wrong pid",{toolReceipt:{...native,pid:999}}],
    ["wrong version",{toolReceipt:{...native,version:"0.2.0"}}],
    ["wrong identifier",{toolReceipt:{...native,identifier:"com.dicebox.campaign-helper"}}],
    ["window missing",{toolReceipt:{...native,mainWindowRegistered:false}}],
    ["write marker",{toolReceipt:{...native,noWrite:false}}],
    ["extra receipt field",{toolReceipt:{...native,raw:"private"}}],
  ])("rejects %s",(_,patch)=>expect(()=>verifyCapturedRuntimeStatusTrace(log({...trace,...patch}),expected)).toThrow());
  it("requires explicit exact relay identity and rejects cross-profile evidence", () => {
    const relayLog = log({...trace,toolReceipt:{...native,identifier:RELAY_RUNTIME_IDENTIFIER}});
    const relayExpected = {...expected,identifier:RELAY_RUNTIME_IDENTIFIER};
    expect(verifyCapturedRuntimeStatusTrace(relayLog,relayExpected)).toMatchObject({
      identifier:RELAY_RUNTIME_IDENTIFIER,liveModelVerified:false,launchAuthorized:false
    });
    expect(()=>verifyCapturedRuntimeStatusTrace(relayLog,expected)).toThrow();
    expect(()=>verifyCapturedRuntimeStatusTrace(log(),relayExpected)).toThrow();
    expect(verifyCapturedRuntimeStatusTrace(log(),{...expected,identifier:DEBUG_RUNTIME_IDENTIFIER}).identifier).toBe(DEBUG_RUNTIME_IDENTIFIER);
  });
  it.each(["com.dicebox.campaign-helper","unrecognized-debug",""])("rejects unsupported expected identity %s",identifier=>{
    expect(()=>verifyCapturedRuntimeStatusTrace(log({...trace,toolReceipt:{...native,identifier}}),{...expected,identifier})).toThrow();
  });
  it("rejects missing, duplicate, prefixed and truncated traces", () => {
    for (const data of ["startup only\n",marker(trace),marker(trace)+"\n"+marker(trace)+"\n",
      "untrusted prefix "+marker(trace)+"\n","DBX_RUNTIME_TOOL_RECEIPT {\n"])
      expect(()=>verifyCapturedRuntimeStatusTrace(encode(data),expected)).toThrow();
  });
  it("rejects invalid UTF-8 and oversized logs before parsing", () => {
    expect(()=>verifyCapturedRuntimeStatusTrace(new Uint8Array([0xff]),expected)).toThrow();
    expect(()=>verifyCapturedRuntimeStatusTrace(new Uint8Array(MAX_RUNTIME_TRACE_LOG_BYTES+1),expected)).toThrow();
  });
  it("requires a valid externally supplied identity, without claiming binary verification", () => {
    for (const identity of [{...expected,pid:0},{...expected,binarySha256:"bad"},{...expected,version:""}])
      expect(()=>verifyCapturedRuntimeStatusTrace(log(),identity)).toThrow();
  });
  it("rejects duplicate envelope keys instead of silently overwriting them", () => {
    const forged = marker(trace).replace('"status":"PASS"','"status":"DENIED","status":"PASS"');
    expect(()=>verifyCapturedRuntimeStatusTrace(encode(forged+"\n"),expected)).toThrow();
  });
});
