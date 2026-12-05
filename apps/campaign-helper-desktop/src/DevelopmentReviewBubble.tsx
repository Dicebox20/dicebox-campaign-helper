import { useEffect, useId, useState } from "react";
import { createPortal } from "react-dom";
import type { WorkspaceSelfDevEditPreview, WorkspaceSelfDevApplyReceipt, WorkspaceTestPreview, WorkspaceApprovedTestReceipt } from "./workspace-chat";

type Props = {
  busy: boolean;
  pendingWorkspaceEdit: WorkspaceSelfDevEditPreview | null;
  pendingWorkspaceTest: WorkspaceTestPreview | null;
  lastAppliedWorkspaceEdit: WorkspaceSelfDevApplyReceipt | null;
  workspaceTestBusy?: boolean;
  workspaceTestStatus?: string | null;
  workspaceTestResult?: WorkspaceApprovedTestReceipt | null;
  workspaceEditBusy?: boolean;
  workspaceEditStatus?: string | null;
  onApproveWorkspaceEdit?: () => void;
  onDismissWorkspaceEdit?: () => void;
  onApproveWorkspaceTest?: () => void;
  onDismissWorkspaceTest?: () => void;
  onRollbackWorkspaceEdit?: () => void;
};

export function developmentReviewCount(edit: unknown, test: unknown): number {
  return Number(Boolean(edit)) + Number(Boolean(test));
}

export function DevelopmentReviewBubble({
  busy, pendingWorkspaceEdit, pendingWorkspaceTest, lastAppliedWorkspaceEdit,
  workspaceTestBusy, workspaceTestStatus, workspaceTestResult,
  workspaceEditBusy, workspaceEditStatus, onApproveWorkspaceEdit,
  onDismissWorkspaceEdit, onApproveWorkspaceTest, onDismissWorkspaceTest,
  onRollbackWorkspaceEdit,
}: Props) {
  const [open, setOpen] = useState(Boolean(pendingWorkspaceEdit || pendingWorkspaceTest || lastAppliedWorkspaceEdit));
  const panelId = useId();
  const approvals = developmentReviewCount(pendingWorkspaceEdit, pendingWorkspaceTest);
  useEffect(() => {
    if (pendingWorkspaceEdit || pendingWorkspaceTest) setOpen(true);
  }, [pendingWorkspaceEdit?.proposalId, pendingWorkspaceTest?.proposalId]);
  const active = Boolean(approvals || lastAppliedWorkspaceEdit || workspaceTestStatus ||
    workspaceEditStatus || workspaceTestResult);
  if (!active) return null;
  const title = approvals ? approvals + (approvals === 1 ? " review ready" : " reviews ready") : "Development update";
  const bubble = (
    <aside className="dch-development-bubble" aria-label="Development approvals and results">
      <button type="button" className="dch-development-bubble-toggle"
        aria-expanded={open} aria-controls={panelId} onClick={() => setOpen(current => !current)}>
        <span className="dch-development-bubble-symbol" aria-hidden="true">✦</span>
        <span>{title}</span>
        <span aria-hidden="true">{open ? "−" : "+"}</span>
      </button>
      {open && <div id={panelId} className="dch-development-bubble-panel">
        <div className="dch-development-bubble-heading">
          <strong>Development review</strong>
          <button type="button" aria-label="Minimize development review"
            onClick={() => setOpen(false)}>×</button>
        </div>
        {pendingWorkspaceEdit && <section className="dch-development-bubble-card" aria-label="Proposed source edit">
          <strong>Source edit · Not applied</strong>
          <p className="dch-development-bubble-muted"><code>{pendingWorkspaceEdit.relativePath}</code></p>
          <details><summary>View exact replacement</summary>
            <small>Before</small><pre>{pendingWorkspaceEdit.oldText}</pre>
            <small>After</small><pre>{pendingWorkspaceEdit.newText}</pre>
          </details>
          <p>Requires owner approval. Preview did not change source or Foundry.</p>
          <div className="dch-development-bubble-actions">
            <button type="button" disabled={Boolean(workspaceEditBusy) || busy}
              onClick={onApproveWorkspaceEdit}>{workspaceEditBusy ? "Applying…" : "Approve edit"}</button>
            <button type="button" disabled={Boolean(workspaceEditBusy)}
              onClick={onDismissWorkspaceEdit}>Discard</button>
          </div>
        </section>}
        {pendingWorkspaceTest && <section className="dch-development-bubble-card" aria-label="Review development test">
          <strong>Test · Not run</strong>
          <p>Check: <strong>{pendingWorkspaceTest.suiteId === "selfdev-contracts"
            ? "Self-development contracts" : "Interface checks"}</strong></p>
          <p className="dch-development-bubble-muted"><code>{pendingWorkspaceTest.testFile}</code></p>
          <details><summary>Test boundaries</summary>
            <p>One fixed local test file, up to 75 seconds. Execution is not OS-sandboxed.</p>
          </details>
          <div className="dch-development-bubble-actions">
            <button type="button" disabled={Boolean(workspaceTestBusy) || busy}
              onClick={onApproveWorkspaceTest}>{workspaceTestBusy ? "Running…" : "Approve test"}</button>
            <button type="button" disabled={Boolean(workspaceTestBusy)}
              onClick={onDismissWorkspaceTest}>Dismiss</button>
          </div>
        </section>}
        {lastAppliedWorkspaceEdit && <section className="dch-development-bubble-card" aria-label="Undo last source change">
          <strong>Source edit available for rollback</strong>
          <p className="dch-development-bubble-muted"><code>{lastAppliedWorkspaceEdit.relativePath}</code></p>
          <button type="button" disabled={Boolean(workspaceEditBusy) || busy}
            onClick={onRollbackWorkspaceEdit}>Undo last edit</button>
        </section>}
        {workspaceTestStatus && <p role="status" className="dch-development-bubble-status">{workspaceTestStatus}</p>}
        {workspaceTestResult && <details className="dch-development-bubble-card" aria-label="Native test execution details">
          <summary>{workspaceTestResult.status === "PASS" ? "Passed check details" : "Failed check details"}</summary>
          <pre>{workspaceTestResult.outputExcerpt || "The native process returned no text output."}</pre>
        </details>}
        {workspaceEditStatus && <p role="status" className="dch-development-bubble-status">{workspaceEditStatus}</p>}
      </div>}
    </aside>
  );
  return typeof document === "undefined" ? bubble : createPortal(bubble, document.body);
}
