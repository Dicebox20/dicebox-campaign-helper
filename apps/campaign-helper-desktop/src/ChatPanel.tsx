import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import type { CampaignDirectorConversation, CampaignDirectorProviderMode } from "@dicebox/director";
import type { WorkspaceSelfDevEditPreview, WorkspaceSelfDevApplyReceipt, WorkspaceTestPreview, WorkspaceApprovedTestReceipt } from "./workspace-chat";
import { ChatMarkdown } from "./ChatMarkdown";
import { DevelopmentReviewBubble } from "./DevelopmentReviewBubble";
import type { DchBuildSourceInventory } from "./build-source-inventory";

export type ChatInteractionMode = "chat" | "scene-proposal";

export function shouldSubmitChatOnKeyDown(event: Pick<KeyboardEvent<HTMLTextAreaElement>, "key" | "shiftKey" | "altKey" | "ctrlKey" | "metaKey"> & { nativeEvent?: { isComposing?: boolean }; isComposing?: boolean }): boolean {
  return event.key === "Enter" && !event.shiftKey && !event.altKey && !event.ctrlKey &&
    !event.metaKey && !event.nativeEvent?.isComposing && !event.isComposing;
}

export function formatChatTranscript(conversation: Pick<CampaignDirectorConversation, "messages">): string {
  return conversation.messages.map((message) =>
    `${message.role === "user" ? "You" : "DiceBox"}: ${message.content}`
  ).join("\n\n");
}

export type ChatConnectionProof = "unverified" | "chat-verified" | "tool-verified";
export function chatConnectionDescription(nativeAvailable: boolean, persistenceReady: boolean, provider: CampaignDirectorProviderMode, busy: boolean, proof: ChatConnectionProof = "unverified", failed = false): string {
  if (!persistenceReady) return "Loading saved conversation";
  if (busy) return "Waiting for a reply";
  if (provider === "offline") return "Offline — messages are not sent";
  if (!nativeAvailable) return "Desktop connection unavailable — local preview";
  if (provider === "api-key") return "API key selected — billed separately";
  if (failed) return "Latest ChatGPT reply failed — see details";
  if (proof === "tool-verified") return "ChatGPT connected — native DCH tool verified";
  if (proof === "chat-verified") return "ChatGPT connected — chat reply verified";
  return "ChatGPT plan selected — awaiting a verified chat reply";
}

type Props = {
  conversation: CampaignDirectorConversation;
  prompt: string;
  busy: boolean;
  error: string | null;
  nativeAvailable: boolean;
  persistenceReady: boolean;
  provider: CampaignDirectorProviderMode;
  connectionProof: ChatConnectionProof;
  interactionMode: ChatInteractionMode;
  onPromptChange: (value: string) => void;
  onSubmit: (event: FormEvent<HTMLFormElement>) => void;
  onCancel: () => void;
  onRetry: () => void;
  selfDevToolsEnabled?: boolean;
  buildInventoryBusy?: boolean;
  buildInventoryStatus?: string | null;
  buildInventoryReceipt?: DchBuildSourceInventory | null;
  onInspectBuildInventory?: () => void;
  pendingWorkspaceEdit?: WorkspaceSelfDevEditPreview | null;
  lastAppliedWorkspaceEdit?: WorkspaceSelfDevApplyReceipt | null;
  pendingWorkspaceTest?: WorkspaceTestPreview | null;
  workspaceTestBusy?: boolean;
  workspaceTestStatus?: string | null;
  workspaceTestResult?: WorkspaceApprovedTestReceipt | null;
  onApproveWorkspaceTest?: () => void;
  onDismissWorkspaceTest?: () => void;
  onRollbackWorkspaceEdit?: () => void;
  workspaceEditBusy?: boolean;
  workspaceEditStatus?: string | null;
  onApproveWorkspaceEdit?: () => void;
  onDismissWorkspaceEdit?: () => void;
};
export function ChatPanel({
  conversation, prompt, busy, error, nativeAvailable, persistenceReady,
  provider, connectionProof, interactionMode, onPromptChange, onSubmit, onCancel, onRetry,
  selfDevToolsEnabled, buildInventoryBusy, buildInventoryStatus, buildInventoryReceipt, onInspectBuildInventory, pendingWorkspaceEdit, lastAppliedWorkspaceEdit, onRollbackWorkspaceEdit, workspaceEditBusy, workspaceEditStatus, onApproveWorkspaceEdit, onDismissWorkspaceEdit,
  pendingWorkspaceTest, workspaceTestBusy, workspaceTestStatus, workspaceTestResult, onApproveWorkspaceTest, onDismissWorkspaceTest,
}: Props) {
  const historyRef = useRef<HTMLOListElement | null>(null);
  const lastContent = conversation.messages.at(-1)?.content ?? "";
  const [atBottom, setAtBottom] = useState(true);
  const [copyNotice, setCopyNotice] = useState("");
  const retryable = !busy && conversation.turns.some((turn) =>
    turn.status === "cancelled" || turn.status === "blocked" || turn.status === "offline");
  const pending = busy || conversation.turns.some((turn) => turn.status === "streaming");
  const canSend = persistenceReady && !busy && prompt.trim().length > 0;
  const label = chatConnectionDescription(nativeAvailable, persistenceReady, provider, busy, connectionProof, Boolean(error));
  // Keep full technical evidence in the tooltip; use straightforward language in the conversation.
  const friendlyConnectionStatus = !persistenceReady ? "Opening your conversation…"
    : busy ? "DiceBox is thinking…"
    : provider === "offline" ? "Offline mode"
    : !nativeAvailable ? "Desktop connection unavailable"
    : provider === "api-key" ? "API key mode"
    : error ? "ChatGPT needs attention"
    : connectionProof === "unverified" ? "ChatGPT account selected"
    : "ChatGPT connected";
  const verified = nativeAvailable && persistenceReady && provider === "chatgpt-subscription" &&
    connectionProof !== "unverified" && !error;

  useEffect(() => {
    const element = historyRef.current;
    if (element && atBottom) element.scrollTop = element.scrollHeight;
  }, [conversation.messages.length, lastContent, pending, atBottom]);
  useEffect(() => {
    setAtBottom(true);
    setCopyNotice("");
  }, [conversation.projectId, conversation.conversationId]);

  function handleScroll() {
    const element = historyRef.current;
    if (element) setAtBottom(element.scrollHeight - element.scrollTop - element.clientHeight < 64);
  }
  function handleKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (shouldSubmitChatOnKeyDown(event)) {
      event.preventDefault();
      if (canSend) event.currentTarget.form?.requestSubmit();
    }
  }
  async function copyHistory() {
    if (!conversation.messages.length) return;
    if (typeof navigator === "undefined" || !navigator.clipboard?.writeText) {
      setCopyNotice("Clipboard is unavailable in this environment.");
      return;
    }
    try {
      await navigator.clipboard.writeText(formatChatTranscript(conversation));
      setCopyNotice("Conversation copied.");
    } catch {
      setCopyNotice("Clipboard permission denied. No conversation data was copied.");
    }
  }
  return <section className="campaign-director-chat chat-panel-v002" aria-label="DiceBox conversation">
    <header className="chat-panel-header">
      <div>
        <p className="chat-panel-kicker">DiceBox</p>
        <h3>Campaign Assistant</h3>
      </div>
      <span className="chat-panel-mode">{interactionMode === "chat" ? "Conversation" : "Scene proposal"}</span>
    </header>
    <p className="chat-panel-connection" aria-label="Chat connection status" title={label}>
      <span className={"chat-connection-dot " + (busy ? "chat-connection-dot--busy" : verified ? "chat-connection-dot--verified" : "chat-connection-dot--unverified")} aria-hidden="true" />
      {friendlyConnectionStatus}
    </p>
    {error && <div role="alert" className="chat-panel-error">
      <strong>Couldn’t finish that reply</strong>
      <p>{error}</p>
      {retryable && <button type="button" onClick={onRetry}>Try again</button>}
    </div>}
    <div className="chat-history-frame">
      <ol className="campaign-director-history chat-panel-messages" aria-label="Conversation messages"
        ref={historyRef} onScroll={handleScroll} aria-live="off">
        {conversation.messages.length === 0 && <li className="chat-panel-empty">
          <span aria-hidden="true" className="chat-panel-empty-symbol">✦</span>
          <strong>What would you like to create?</strong>
          <p>Describe a campaign, scene, NPC, or puzzle. DiceBox can currently plan, inspect saved scenes, and prepare reviewed changes while full automatic creation is being built.</p>
        </li>}
        {conversation.messages.map((message) => <li key={message.messageId} className={"chat-message chat-message--" + message.role}>
          <div className="chat-message-heading">{message.role === "user" ? "You" : "DiceBox"}</div>
          <div className="chat-message-bubble"><ChatMarkdown content={message.content} /></div>
          {message.citations.length > 0 && <details className="chat-message-metadata">
            <summary>Sources ({message.citations.length})</summary>
            <small className="chat-message-sources">
              Sources: {message.citations.map((citation) => citation.label).join(" · ")}
            </small>
          </details>}
        </li>)}
        {pending && <li className="chat-panel-pending" role="status" aria-live="polite">
          <span className="chat-panel-pulse" aria-hidden="true" /> DiceBox is working on a reply…
        </li>}
      </ol>
      {!atBottom && <button className="chat-panel-jump" type="button" onClick={() => {
        const element = historyRef.current;
        if (element) element.scrollTop = element.scrollHeight;
        setAtBottom(true);
      }}>Latest ↓</button>}
    </div>
    <DevelopmentReviewBubble
      busy={busy}
      pendingWorkspaceEdit={pendingWorkspaceEdit ?? null}
      pendingWorkspaceTest={pendingWorkspaceTest ?? null}
      lastAppliedWorkspaceEdit={lastAppliedWorkspaceEdit ?? null}
      workspaceTestBusy={workspaceTestBusy}
      workspaceTestStatus={workspaceTestStatus}
      workspaceTestResult={workspaceTestResult}
      workspaceEditBusy={workspaceEditBusy}
      workspaceEditStatus={workspaceEditStatus}
      onApproveWorkspaceEdit={onApproveWorkspaceEdit}
      onDismissWorkspaceEdit={onDismissWorkspaceEdit}
      onApproveWorkspaceTest={onApproveWorkspaceTest}
      onDismissWorkspaceTest={onDismissWorkspaceTest}
      onRollbackWorkspaceEdit={onRollbackWorkspaceEdit}
    />
    <details className="chat-panel-tools-menu"><summary>Tools and actions</summary><div className="chat-panel-toolbar">
      {interactionMode === "chat" && provider === "chatgpt-subscription" && <>
        <button type="button" disabled={!persistenceReady || busy}
          title="Prepare a read-only summary of UI-supplied project and scene counts; this is not a live Foundry reread."
          onClick={() => onPromptChange("Call dch.workspace_snapshot and explain the current workspace context.")}>
          My workspace
        </button>
        <button type="button" disabled={!persistenceReady || busy}
          title="Prepare a bounded read of local DCH roadmap references; current project state is not verified."
          onClick={() => onPromptChange("Read dch.project_brief and summarize the local roadmap reference.")}>
          Project info
        </button>
        <button type="button" disabled={!persistenceReady || busy}
          title="Prepare a read-only listing of saved DCH project bundles from the native project store. Does not inspect live Foundry."
          onClick={() => onPromptChange("List dch.saved_project_catalog and summarize the saved DCH projects. These are stored projects, not live Foundry worlds.")}>
          My projects
        </button>
        <button type="button" disabled={!persistenceReady || busy}
          title="Prepare a read-only summary of the selected scene from its saved DCH project bundle. Unsaved edits are excluded."
          onClick={() => onPromptChange("Inspect dch.saved_scene_summary and summarize the saved active scene metadata. If it is unsaved or missing, explain that honestly.")}>
          Current scene
        </button>
        {selfDevToolsEnabled && <>
        <button type="button" disabled={!persistenceReady || busy}
          title="Isolated debug workspace only: reads one named allowlisted source file when running an isolated debug profile."
          onClick={() => onPromptChange("Read dch.workspace_file_read for apps/campaign-helper-desktop/src/ChatPanel.tsx. Show the exact native source excerpt and hash. Do not edit.")}>
          Read source
        </button>
        <button type="button" disabled={!persistenceReady || busy}
          title="Isolated debug workspace only: preview one exact source replacement. Requires separate owner approval to apply."
          onClick={() => onPromptChange("Propose dch.workspace_edit_preview for a bounded change to an existing DCH source file. Give the relativePath, a uniquely matching oldText and newText. Preview only; do not claim it was applied.")}>
          Propose source edit
        </button>
        <button type="button" disabled={!persistenceReady || busy}
          title="Prepare a native preview of a fixed DCH development test. No test runs without separate approval."
          onClick={() => onPromptChange('Propose dch.test_run_preview with suiteId "selfdev-contracts". Preview only; do not claim tests were executed.')}>
          Prepare test
        </button>
        <button type="button" disabled={!persistenceReady || busy || Boolean(buildInventoryBusy)}
          title="Inspect eight fixed local build-source files and SHA-256 hashes. No Git verification, test, build or promotion."
          onClick={onInspectBuildInventory}>
          {buildInventoryBusy ? "Inspecting inputs…" : "Inspect build inputs"}
        </button>
        {buildInventoryStatus && <span role="status">{buildInventoryStatus}</span>}
        {buildInventoryReceipt && <details className="chat-panel-build-inventory" aria-label="Read-only build source inventory">
          <summary>{buildInventoryReceipt.files.length} source inputs inspected · no build performed</summary>
          <p>This is a fixed source sample, not a clean Git tree, approved build or promotable artifact.</p>
          <p>Sample SHA-256: <code>{buildInventoryReceipt.sampleDigest}</code></p>
          <ul>{buildInventoryReceipt.files.map(file => <li key={file.relativePath}>
            <code>{file.relativePath}</code> · <code>{file.sha256}</code> · {file.bytes} bytes
          </li>)}</ul>
        </details>}
        </>}
      </>}
      <button type="button" disabled={!conversation.messages.length} onClick={() => void copyHistory()}>
        Copy chat
      </button>
      {pending && <button type="button" onClick={onCancel}>Dismiss pending reply</button>}
      {!pending && retryable && !error && <button type="button" onClick={onRetry}>Retry last reply</button>}
      {copyNotice && <span role="status">{copyNotice}</span>}
    </div></details>
    <form className="chat-panel-composer" onSubmit={onSubmit} aria-label="Send a message">
      <label htmlFor="campaign-director-prompt" className="chat-composer-label">Message DiceBox</label>
      <textarea id="campaign-director-prompt" value={prompt}
        onChange={(event) => onPromptChange(event.target.value)}
        onKeyDown={handleKeyDown} placeholder="Describe your campaign or ask DiceBox a question…"
        maxLength={1200} rows={3} disabled={!persistenceReady || busy} />
      <div className="chat-composer-footer">
        <small>Enter to send · Shift+Enter for a new line</small>
        <button type="submit" disabled={!canSend}>{busy ? "Working…" : "Send"}</button>
      </div>
    </form>
  </section>;
}
