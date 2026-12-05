import { createHash } from "node:crypto";
import { verifyWorkspaceChatReceipt } from "../apps/campaign-helper-desktop/src/workspace-chat";

// A file can be fabricated. This checker is intentionally a shape/identity
// consistency check, never a live provider receipt or launch admission decision.
export const MAX_RUNTIME_TRACE_LOG_BYTES = 256 * 1024;
const prefix = "DBX_RUNTIME_TOOL_RECEIPT ";
const keys = ["schemaVersion","operation","status","provider","toolsUsed","noWrite",
  "approvalRequiredForChanges","continuationCompleted","callIdSha256","toolReceipt"];
const hex64 = /^[a-f0-9]{64}$/;
export const DEBUG_RUNTIME_IDENTIFIER = "com.dicebox.campaign-helper.debug-harness";
export const RELAY_RUNTIME_IDENTIFIER = "com.dicebox.campaign-helper.debug-relay-v1";
type ExpectedRuntimeIdentity = Readonly<{ pid: number; version: string; binarySha256: string; identifier?: string }>;

export function verifyCapturedRuntimeStatusTrace(bytes: Uint8Array, expected: ExpectedRuntimeIdentity) {
  // Default preserves existing debug-harness callers; relay must be selected explicitly.
  const identifier = expected.identifier === undefined ? DEBUG_RUNTIME_IDENTIFIER : expected.identifier;
  if ((identifier !== DEBUG_RUNTIME_IDENTIFIER && identifier !== RELAY_RUNTIME_IDENTIFIER) ||
      !Number.isInteger(expected.pid) || expected.pid <= 0 || expected.pid > 0xffffffff ||
      typeof expected.version !== "string" || !expected.version.trim() || expected.version.length > 100 ||
      !hex64.test(expected.binarySha256))
    throw new Error("Invalid expected disposable runtime identity.");
  if (!bytes.byteLength || bytes.byteLength > MAX_RUNTIME_TRACE_LOG_BYTES)
    throw new Error("Runtime trace log length outside the approved bound.");
  let text: string;
  try { text = new TextDecoder("utf-8", { fatal: true }).decode(bytes); }
  catch { throw new Error("Runtime trace log is not valid UTF-8."); }
  // Only complete lines may establish shape evidence. Do not accept a
  // truncated last line, prefixed lookalike, or multiple candidate receipts.
  const lines = text.split("\n");
  const matches = lines.flatMap((line, index) => line.includes(prefix) ? [{line,index}] : []);
  const match = matches[0];
  if (matches.length !== 1 || !match || match.index === lines.length-1 ||
      !match.line.startsWith(prefix) || match.line.length > 8192)
    throw new Error("Exactly one complete bounded native runtime trace is required.");
  const line = match.line.replace(/\r$/, "");
  let value: unknown;
  const rawJson = line.slice(prefix.length);
  try { value = JSON.parse(rawJson); }
  catch { throw new Error("Runtime trace is not a complete JSON receipt."); }
  if (!value || typeof value !== "object" || Array.isArray(value))
    throw new Error("Runtime trace envelope is invalid.");
  // The native emitter writes compact JSON. Reject duplicate keys, padding
  // or alternate encodings that would be silently normalized by JSON.parse.
  if (JSON.stringify(value) !== rawJson) throw new Error("Runtime trace JSON is not the exact compact representation.");
  const r = value as Record<string, unknown>;
  if (Object.keys(r).length !== keys.length || Object.keys(r).some(key => !keys.includes(key)) ||
      r.schemaVersion !== "0.1.0" || r.continuationCompleted !== true ||
      typeof r.callIdSha256 !== "string" || !hex64.test(r.callIdSha256))
    throw new Error("Runtime trace envelope is invalid.");
  // Reuse the exact runtime receipt shape verifier from the app. The supplied
  // placeholder is NOT a captured model answer; this trace format omits it.
  const receipt = verifyWorkspaceChatReceipt({...r, answer:"Offline trace shape check only"}).toolReceipt;
  if (r.provider !== "chatgpt-subscription" || r.toolsUsed !== true ||
      receipt?.operation !== "dicebox.development.runtime-status" ||
      receipt.pid !== expected.pid || receipt.version !== expected.version ||
      receipt.identifier !== identifier ||
      receipt.mainWindowRegistered !== true)
    throw new Error("Runtime trace does not match the expected disposable app identity.");
  return {
    classification:"TRACE_SHAPE_MATCHED_NOT_LIVE_ATTESTATION" as const,
    pid:receipt.pid,version:receipt.version,identifier:receipt.identifier,
    expectedBinarySha256:expected.binarySha256,
    traceSha256:createHash("sha256").update(line).digest("hex"),
    callIdSha256:r.callIdSha256,
    liveModelVerified:false as const, launchAuthorized:false as const,
    noWrite:true as const,
  };
}
