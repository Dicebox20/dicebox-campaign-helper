import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export type VerifiedForemanMessage = Readonly<{
  operation: "dicebox.development.foreman-inbox";
  status: "PASS";
  source: "debug-local-hmac-mailbox";
  messageId: string;
  session: string;
  nonce: string;
  body: string;
  replyExists: boolean;
  noWrite: true;
}>;
const idPattern = /^[0-9a-f]{32}$/;
export function verifyForemanMessage(input: unknown): VerifiedForemanMessage {
  if (!input || typeof input !== "object") throw new Error("DCH_FOREMAN_INBOX_UNVERIFIED");
  const v = input as Record<string, unknown>;
  if (v.operation !== "dicebox.development.foreman-inbox"
    || v.status !== "PASS" || v.source !== "debug-local-hmac-mailbox"
    || v.noWrite !== true || typeof v.messageId !== "string" || !idPattern.test(v.messageId)
    || typeof v.session !== "string" || !idPattern.test(v.session)
    || typeof v.nonce !== "string" || !idPattern.test(v.nonce)
    || typeof v.body !== "string" || v.body.length < 1 || new TextEncoder().encode(v.body).length > 3000
    || typeof v.replyExists !== "boolean") {
    throw new Error("DCH_FOREMAN_INBOX_UNVERIFIED");
  }
  return v as VerifiedForemanMessage;
}
export type VerifiedForemanStatus = Readonly<{
  operation: "dicebox.development.foreman-relay-status";
  status: "PASS";
  source: "debug-local-hmac-mailbox";
  nativePid: number;
  session: string;
  mailboxState: "ready" | "awaiting-reply" | "completed" | "expired-unanswered";
  messageVerified: boolean;
  messageId?: string;
  replyVerified?: boolean;
  noModelCalls: true;
  noProjectWrite: true;
  requiresExplicitReplyAction: true;
}>;
export function verifyForemanStatus(input: unknown): VerifiedForemanStatus {
  if (!input || typeof input !== "object") throw new Error("DCH_FOREMAN_STATUS_UNVERIFIED");
  const v=input as Record<string,unknown>;
  if(v.operation!=="dicebox.development.foreman-relay-status" || v.status!=="PASS"
      || v.source!=="debug-local-hmac-mailbox" || v.noModelCalls!==true
      || v.noProjectWrite!==true || v.requiresExplicitReplyAction!==true
      || !Number.isSafeInteger(v.nativePid) || (v.nativePid as number)<=0
      || typeof v.session!=="string" || !idPattern.test(v.session)
      || !["ready","awaiting-reply","completed","expired-unanswered"].includes(String(v.mailboxState))
      || typeof v.messageVerified!=="boolean") {
    throw new Error("DCH_FOREMAN_STATUS_UNVERIFIED");
  }
  const ready=v.mailboxState==="ready";
  if(ready && (v.messageVerified!==false || v.messageId!==undefined)) throw new Error("DCH_FOREMAN_STATUS_UNVERIFIED");
  if(!ready && (v.messageVerified!==true || typeof v.messageId!=="string" || !idPattern.test(v.messageId)))
    throw new Error("DCH_FOREMAN_STATUS_UNVERIFIED");
  if(v.mailboxState==="completed" && v.replyVerified!==true) throw new Error("DCH_FOREMAN_STATUS_UNVERIFIED");
  if((v.mailboxState==="awaiting-reply" || v.mailboxState==="expired-unanswered") && v.replyVerified!==false)
    throw new Error("DCH_FOREMAN_STATUS_UNVERIFIED");
  return v as VerifiedForemanStatus;
}
export function foremanMailboxStatusLabel(status: VerifiedForemanStatus): string {
  switch(status.mailboxState){
    case "ready": return "Signed relay mailbox ready — no message staged.";
    case "awaiting-reply": return "Signed Foreman message verified — awaiting an explicit reply.";
    case "completed": return "Completed signed exchange — Foreman can rotate the mailbox.";
    case "expired-unanswered": return "Signed message expired without a reply — rotation requires explicit recovery.";
  }
}

export function DevForemanRelayPanel() {
  const [pending, setPending] = useState<VerifiedForemanMessage | null>(null);
  const [reply, setReply] = useState("");
  const [message, setMessage] = useState("No message loaded. This is a developer-only, local transport.");
  const [busy, setBusy] = useState(false);
  const [health,setHealth] = useState("Checking native mailbox readiness...");
  const refreshHealth = useCallback(async()=>{
    try {
      const value=await invoke<unknown>("developer_foreman_relay_status");
      setHealth(foremanMailboxStatusLabel(verifyForemanStatus(value)));
    } catch {
      // An older binary may have a static-only diagnostic. Inbox/reply still
      // use their existing independent native verification path.
      setHealth("Live mailbox diagnostics require an updated debug executable.");
    }
  },[]);
  useEffect(()=>{if(import.meta.env.DEV)void refreshHealth();},[refreshHealth]);
  if (!import.meta.env.DEV) return null;
  const check = async () => {
    setBusy(true);
    setPending(null);
    try {
      const data = await invoke<unknown>("developer_foreman_relay_inbox");
      const verified = verifyForemanMessage(data);
      setPending(verified);
      setMessage(verified.replyExists ? "This message already has a reply; further sends are blocked." : "Verified signed message for this debug session.");
    } catch {
      setMessage("No verified Foreman message available (or this debug executable predates the relay).");
    } finally {
      setBusy(false);
    }
  };
  const send = async () => {
    if (!pending || pending.replyExists || reply.trim().length === 0 || new TextEncoder().encode(reply).length > 2000) return;
    setBusy(true);
    try {
      const receipt = await invoke<unknown>("developer_foreman_relay_reply", { messageId: pending.messageId, text: reply });
      if (!receipt || typeof receipt !== "object"
        || (receipt as Record<string, unknown>).status !== "PASS"
        || (receipt as Record<string, unknown>).messageId !== pending.messageId) throw new Error("NO_NATIVE_REPLY_RECEIPT");
      setPending({...pending, replyExists: true});
      setReply("");
      setMessage("Native reply written with matching message ID. Foreman can verify it locally.");
    } catch {
      setMessage("Reply not written. Check the message ID, expiry, or existing reply.");
    } finally {
      setBusy(false);
    }
  };
  return <section id="dch-foreman-relay" aria-label="Foreman developer relay" className="dch-dev-diagnostics">
    <h3>Foreman ↔ DCH developer relay</h3>
    <p>This is a private, debug-only mailbox. Reading a message does not start ChatGPT or execute any requested instructions.</p>
    <p id="dch-foreman-mailbox-health" role="status">{health}</p>
    <button type="button" id="dch-foreman-refresh-health" onClick={()=>void refreshHealth()} disabled={busy}>Refresh mailbox status</button>
    <button type="button" id="dch-foreman-receive" onClick={() => void check()} disabled={busy}>Check signed Foreman message</button>
    <p role="status" id="dch-foreman-relay-status">{message}</p>
    {pending && <>
      <p>Message ID: <code id="dch-foreman-message-id">{pending.messageId}</code></p>
      <pre id="dch-foreman-message-content" className="dch-relay-content">{pending.body}</pre>
      <label htmlFor="dch-foreman-reply-text">Explicit developer reply (not an AI message)</label>
      <textarea id="dch-foreman-reply-text" value={reply} onChange={e => setReply(e.target.value)} maxLength={2000}
        placeholder="Write a response to this signed local message" disabled={pending.replyExists || busy}/>
      <button type="button" id="dch-foreman-send-reply" onClick={() => void send()}
        disabled={pending.replyExists || busy || reply.trim().length === 0 || new TextEncoder().encode(reply).length > 2000}>
        Send approved reply to Foreman
      </button>
    </>}
  </section>;
}
