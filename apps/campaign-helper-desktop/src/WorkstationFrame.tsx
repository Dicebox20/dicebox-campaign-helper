import { useEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { WORKSPACE_BOOTSTRAP_STEPS } from "./workspace-chat";
import { BUILD_IDENTITY } from "./build-identity";
import { DevHarnessDiagnostics } from "./DevHarnessDiagnostics";
import { DevForemanRelayPanel } from "./DevForemanRelayPanel";

type Pane = "chat" | "right";
type InspectorTab = "Details" | "Settings" | "Advanced" | "Logs";
type SettingsSection = "Chat" | "Tools" | "Workspace" | "Advanced";
type Props = {
  header: ReactNode; navigation: ReactNode; chat: ReactNode; workspace: ReactNode;
  inspector: ReactNode; preview: ReactNode; technical: ReactNode;
  fileActions: ReactNode; editActions: ReactNode; conversationSettings?: ReactNode; account: ReactNode;
  toolSetup?: ReactNode; diagnostics?: ReactNode; selectionActions?: ReactNode;
  onRunSceneCheck?: () => void;
};
const LIMITS = {
  chat: { min: 310, max: 820, initial: 475 },
  right: { min: 270, max: 550, initial: 340 },
} as const;
const storageKey = (pane: Pane) => "dicebox.workstation.v2." + pane;
function restoredWidth(pane: Pane) {
  try {
    const stored = Number(window.localStorage.getItem(storageKey(pane)));
    if (Number.isFinite(stored) && stored >= LIMITS[pane].min && stored <= LIMITS[pane].max) return stored;
  } catch { /* Optional layout preference. Never an authentication store. */ }
  return LIMITS[pane].initial;
}
function withinLimits(pane: Pane, value: number) {
  return Math.min(LIMITS[pane].max, Math.max(LIMITS[pane].min, Math.round(value)));
}
function Divider({ pane, value, change }: { pane: Pane; value: number; change: (next: number) => void }) {
  const [drag, setDrag] = useState<{ pointerId: number; startX: number; initial: number } | null>(null);
  const reversed = pane === "right";
  function start(event: PointerEvent<HTMLDivElement>) {
    if (event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    setDrag({ pointerId: event.pointerId, startX: event.clientX, initial: value });
  }
  function move(event: PointerEvent<HTMLDivElement>) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    change(withinLimits(pane, drag.initial + (event.clientX - drag.startX) * (reversed ? -1 : 1)));
  }
  function keys(event: KeyboardEvent<HTMLDivElement>) {
    const delta = event.key === "ArrowLeft" ? -16 : event.key === "ArrowRight" ? 16 : 0;
    if (delta || event.key === "Home" || event.key === "End") {
      event.preventDefault();
      change(event.key === "Home" ? LIMITS[pane].min : event.key === "End" ? LIMITS[pane].max : withinLimits(pane, value + delta * (reversed ? -1 : 1)));
    }
  }
  return <div className={"workstation-divider workstation-divider--" + pane}
    role="separator" tabIndex={0} aria-label={"Resize " + (pane === "chat" ? "conversation" : "preview and inspector") + " panel"}
    aria-orientation="vertical" aria-valuemin={LIMITS[pane].min} aria-valuemax={LIMITS[pane].max} aria-valuenow={value}
    onPointerDown={start} onPointerMove={move} onPointerUp={() => setDrag(null)}
    onPointerCancel={() => setDrag(null)} onLostPointerCapture={() => setDrag(null)} onKeyDown={keys}
    title="Drag to resize; arrow keys or Home / End also work" />;
}
export function WorkstationFrame({
  header, navigation, chat, workspace, inspector, preview, technical,
  fileActions, editActions, conversationSettings, account, toolSetup, diagnostics, selectionActions, onRunSceneCheck,
}: Props) {
  const [chatWidth, setChatWidth] = useState(() => restoredWidth("chat"));
  const [rightWidth, setRightWidth] = useState(() => restoredWidth("right"));
  const [inspectorTab, setInspectorTab] = useState<InspectorTab>("Details");
  const [previewVisible, setPreviewVisible] = useState(true);
  const [inspectorVisible, setInspectorVisible] = useState(true);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsSection, setSettingsSection] = useState<SettingsSection>("Chat");
  const [helpOpen, setHelpOpen] = useState<"guide" | "about" | null>(null);
  const menuRef = useRef<HTMLElement>(null);
  const profileRef = useRef<HTMLDetailsElement>(null);

  useEffect(() => { try { window.localStorage.setItem(storageKey("chat"), String(chatWidth)); } catch { /* optional */ } }, [chatWidth]);
  useEffect(() => { try { window.localStorage.setItem(storageKey("right"), String(rightWidth)); } catch { /* optional */ } }, [rightWidth]);
  useEffect(() => {
    function closeMenus(event: globalThis.KeyboardEvent) {
      if (event.key !== "Escape") return;
      setSettingsOpen(false);
      setHelpOpen(null);
      menuRef.current?.querySelectorAll("details[open]").forEach(el => { (el as HTMLDetailsElement).open = false; });
      if (profileRef.current) profileRef.current.open = false;
    }
    window.addEventListener("keydown", closeMenus);
    return () => window.removeEventListener("keydown", closeMenus);
  }, []);
  useEffect(() => {
    function outside(event: globalThis.PointerEvent) {
      const target=event.target;
      if (!(target instanceof Node)) return;
      if (menuRef.current && !menuRef.current.contains(target))
        menuRef.current.querySelectorAll("details[open]").forEach(el => { (el as HTMLDetailsElement).open = false; });
      if (profileRef.current && !profileRef.current.contains(target)) profileRef.current.open = false;
    }
    document.addEventListener("pointerdown", outside);
    return () => document.removeEventListener("pointerdown", outside);
  }, []);
  const vars={ "--workstation-chat-size": chatWidth + "px", "--workstation-right-size": rightWidth + "px" } as CSSProperties;
  const tabs: InspectorTab[] = ["Details", "Settings", "Advanced", "Logs"];
  function closeApplicationMenu() {
    menuRef.current?.querySelectorAll("details[open]").forEach(el => { (el as HTMLDetailsElement).open = false; });
  }
  function openSettings(section:SettingsSection="Chat") {
    closeApplicationMenu();
    if (profileRef.current) profileRef.current.open=false;
    setHelpOpen(null);
    setSettingsSection(section);
    setSettingsOpen(true);
  }
  function openHelp(section:"guide"|"about") {
    closeApplicationMenu();
    if (profileRef.current) profileRef.current.open=false;
    setSettingsOpen(false);
    setHelpOpen(section);
  }
  function chooseInspector(tab:InspectorTab) {
    setInspectorVisible(true);
    setInspectorTab(tab);
    closeApplicationMenu();
  }
  function resetLayout() {
    setChatWidth(LIMITS.chat.initial);
    setRightWidth(LIMITS.right.initial);
    setPreviewVisible(true);
    setInspectorVisible(true);
  }

  return <div className="app-shell app-shell--workstation app-shell--approved app-shell--organized app-shell--usability app-shell--reference-v001" style={vars}>
    <header className="dch-global-header">
      <div className="dch-brand"><span className="dch-logo" aria-hidden="true">✦</span><strong>DiceBox</strong><span>Campaign Helper</span></div>
      <nav ref={menuRef} aria-label="Application menu" className="dch-menubar"
        onClick={event => {
          const target=event.target as Element;
          const summary=target.closest("summary");
          const parent=summary?.closest("details");
          if (parent && parent.parentElement===menuRef.current) {
            menuRef.current?.querySelectorAll(":scope > details[open]").forEach(el => {
              if (el!==parent) (el as HTMLDetailsElement).open=false;
            });
          } else if(target.closest("button")) closeApplicationMenu();
        }}>
        <details><summary>File</summary><div className="dch-menu-panel" aria-label="File actions">
          <h3>Campaigns</h3>{fileActions}
          <button type="button" className="dch-menu-link" onClick={() => openSettings("Workspace")}>Workspace preferences…</button>
        </div></details>
        <details><summary>Edit</summary><div className="dch-menu-panel" aria-label="Edit actions">
          <h3>History</h3>{editActions}

        </div></details>
        <details><summary>Select</summary><div className="dch-menu-panel" aria-label="Selection actions">
          <h3>Select scene object</h3>
          <button type="button" onClick={() => chooseInspector("Details")}>Selected object</button>
          {selectionActions ?? <p>Choose an object from the top-down canvas.</p>}
        </div></details>
        <details><summary>View</summary><div className="dch-menu-panel" aria-label="View settings">
          <h3>Show and hide</h3>
          <button type="button" aria-pressed={previewVisible} onClick={() => setPreviewVisible(value => !value || !inspectorVisible)}> {previewVisible ? "✓ " : ""}Scene preview</button>
          <button type="button" aria-pressed={inspectorVisible} onClick={() => setInspectorVisible(value => !value || !previewVisible)}> {inspectorVisible ? "✓ " : ""}Details panel</button>
          <div className="dch-menu-separator" />
          <button type="button" onClick={() => chooseInspector("Details")}>Selected object</button>
          <button type="button" onClick={() => openSettings("Workspace")}>Layout settings…</button>
          <button type="button" onClick={resetLayout}>Reset panel widths</button>
        </div></details>
        <details><summary>Tools</summary><div className="dch-menu-panel" aria-label="AI tools and diagnostics">
          <h3>Campaign tools</h3>
          <button type="button" onClick={() => openSettings("Tools")}>ChatGPT tools and readiness…</button>
          <button type="button" disabled={!onRunSceneCheck} onClick={() => {
            onRunSceneCheck?.();
            chooseInspector("Logs");
          }}>Run local scene check</button>
          <button type="button" onClick={() => chooseInspector("Logs")}>Diagnostic logs…</button>
          <div className="dch-menu-separator" />
          <h3>Advanced</h3>
          <button type="button" onClick={() => chooseInspector("Advanced")}>Developer tools…</button>
          <button type="button" onClick={() => openSettings("Chat")}>ChatGPT connection settings…</button>
        </div></details>
        <details><summary>Help</summary><div className="dch-menu-panel dch-menu-panel--help" aria-label="Help and documentation">
          <button type="button" onClick={() => openHelp("guide")}>Getting started…</button>
          <button type="button" onClick={() => openSettings("Chat")}>Chat connection settings…</button>
          <button type="button" onClick={() => openHelp("about")}>About DiceBox…</button>
          <details className="dch-help-steps"><summary>Development guidance</summary>
            <ol>{WORKSPACE_BOOTSTRAP_STEPS.map(step => <li key={step}>{step}</li>)}</ol>
          </details>
        </div></details>
      </nav>
      <DevHarnessDiagnostics mode="banner" />
      <span className="dch-workspace-caption">Your campaign workspace</span>
    </header>
    {navigation}
    <section className="workstation-chat" aria-label="DiceBox Chat conversation">{chat}</section>
    <Divider pane="chat" value={chatWidth} change={setChatWidth} />
    <div className="workstation-center">
      <div className="dch-panel-title"><span aria-hidden="true">▤</span><h2>Workspace</h2><small>90° top-down canvas</small></div>
      {workspace}
    </div>
    <Divider pane="right" value={rightWidth} change={setRightWidth} />
    <aside className={"workstation-right" + (!previewVisible ? " workstation-right--inspector-only" : "") +
      (!inspectorVisible ? " workstation-right--preview-only" : "")} aria-label="Preview and details">
      {previewVisible && <section className="workstation-preview" aria-label="Scene preview">
        <div className="dch-panel-title"><span aria-hidden="true">◉</span><h2>Scene preview</h2></div>
        <div className="dch-preview-content">{preview}</div>
      </section>}
      {inspectorVisible && <section className="workstation-technical" aria-label="Inspector">
        <div className="dch-panel-title"><span aria-hidden="true">⚙</span><h2>Inspector</h2></div>
        <div role="tablist" aria-label="Inspector sections" className="dch-inspector-tabs">
          {tabs.map(tab => <button key={tab} type="button" role="tab" aria-selected={inspectorTab === tab}
            id={"dch-tab-" + tab.toLowerCase()} aria-controls="dch-active-inspector"
            className={inspectorTab === tab ? "dch-inspector-tab--active" : ""}
            onClick={() => setInspectorTab(tab)}>{tab==="Advanced"?"More":tab}</button>)}
        </div>
        <div className="dch-inspector-content" id="dch-active-inspector" role="tabpanel"
          aria-labelledby={"dch-tab-" + inspectorTab.toLowerCase()}>
          {inspectorTab === "Details" && inspector}
          {inspectorTab === "Settings" && <section className="dch-inspector-note">
            <h3>Workspace preferences</h3>
            <p>Personalize your chat and layout without changing campaign data.</p>
            <button type="button" onClick={() => openSettings("Chat")}>Open settings</button>
          </section>}
          {inspectorTab === "Advanced" && <section className="dch-inspector-note">
            <h3>Developer tools</h3>
            <p>These details are for troubleshooting. You do not need them to use DiceBox.</p>
            <details className="dch-developer-details">
              <summary>Show technical information</summary>
              <DevHarnessDiagnostics mode="details" />
              <DevForemanRelayPanel />
              <h3>Scene validation</h3>{header}
            </details>
          </section>}
          {inspectorTab === "Logs" && <div className="dch-diagnostics-content">
            {diagnostics}
            <details className="dch-developer-details dch-technical-receipts">
              <summary>Extended logs and technical receipts</summary>
              {technical}
            </details>
          </div>}
        </div>
      </section>}
    </aside>
    <div className="dch-profile-dock" data-position="bottom-left">
      <details ref={profileRef} className="dch-profile-menu">
        <summary aria-label="Open ChatGPT account and profile">
          <span className="dch-profile-avatar" aria-hidden="true">C</span>
          <span className="dch-profile-label"><strong>My account</strong><small>ChatGPT</small></span>
          <span aria-hidden="true" className="dch-profile-chevron">⌃</span>
        </summary>
        <div className="dch-profile-popup" aria-label="Account and ChatGPT sign-in">
          <div className="dch-profile-heading">
            <span className="dch-profile-avatar dch-profile-avatar--large" aria-hidden="true">C</span>
            <div><strong>ChatGPT account</strong><small>Manage how DiceBox connects to ChatGPT</small></div>
          </div>
          <button type="button" className="dch-profile-action" onClick={() => openSettings("Chat")}>Chat preferences</button>
          <details className="dch-profile-account-settings">
            <summary>Manage ChatGPT account</summary>
            <div className="dch-account-details">{account}</div>
          </details>
          <button type="button" className="dch-profile-action" onClick={() => openHelp("guide")}>Help and getting started</button>
          <p className="dch-profile-footnote">Your account stays signed in unless you choose to sign out.</p>
        </div>
      </details>
    </div>
    {settingsOpen && <div className="dch-modal-backdrop" onMouseDown={event => {
      if (event.target===event.currentTarget) setSettingsOpen(false);
    }}>
      <section className="dch-settings-dialog" role="dialog" aria-modal="true" aria-label="DiceBox settings">
        <header><div><small>DiceBox</small><h2>Settings</h2></div><button type="button" aria-label="Close settings" onClick={() => setSettingsOpen(false)}>×</button></header>
        <div className="dch-settings-layout">
          <nav aria-label="Settings categories">
            {(["Chat","Tools","Workspace","Advanced"] as const).map(section =>
              <button type="button" key={section} className={settingsSection===section?"is-active":""}
                aria-current={settingsSection===section?"page":undefined}
                onClick={() => setSettingsSection(section)}>{section==="Workspace"?"Appearance & layout":section==="Tools"?"ChatGPT tools":section}</button>)}
          </nav>
          <div className="dch-settings-content">
            {settingsSection==="Chat" && <>
              <h3>Chat preferences</h3>
              <p>Choose how DiceBox responds. These options do not change your ChatGPT subscription.</p>
              {conversationSettings ?? editActions}
            </>}
            {settingsSection==="Tools" && <>
              {toolSetup ?? <p>ChatGPT tool readiness is not available in this build.</p>}
            </>}
            {settingsSection==="Workspace" && <>
              <h3>Appearance & layout</h3>
              <p>Adjust the workspace to make the map, conversation and details more comfortable.</p>
              <label htmlFor="dch-view-chat-width">Chat panel width</label>
              <input id="dch-view-chat-width" type="range" min={LIMITS.chat.min} max={LIMITS.chat.max} step={10}
                value={chatWidth} onChange={event => setChatWidth(withinLimits("chat", Number(event.target.value)))} />
              <label htmlFor="dch-view-inspector-width">Details panel width</label>
              <input id="dch-view-inspector-width" type="range" min={LIMITS.right.min} max={LIMITS.right.max} step={10}
                value={rightWidth} onChange={event => setRightWidth(withinLimits("right", Number(event.target.value)))} />
              <label><input type="checkbox" checked={previewVisible} disabled={previewVisible && !inspectorVisible}
                onChange={event=>setPreviewVisible(event.target.checked)} /> Show scene preview</label>
              <label><input type="checkbox" checked={inspectorVisible} disabled={inspectorVisible && !previewVisible}
                onChange={event=>setInspectorVisible(event.target.checked)} /> Show details panel</label>
              <button type="button" onClick={resetLayout}>Reset layout</button>
            </>}
            {settingsSection==="Advanced" && <>
              <h3>Advanced options</h3>
              <p>Developer diagnostics and troubleshooting are available here when needed.</p>
              <button type="button" onClick={() => {setSettingsOpen(false);chooseInspector("Advanced");}}>Open developer tools</button>
              <button type="button" onClick={() => {setSettingsOpen(false);chooseInspector("Logs");}}>View diagnostic logs</button>
            </>}
          </div>
        </div>
      </section>
    </div>}
    {helpOpen && <div className="dch-modal-backdrop" onMouseDown={event => {
      if (event.target===event.currentTarget) setHelpOpen(null);
    }}>
      <section role="dialog" aria-modal="true" aria-label={helpOpen==="guide"?"Getting started":"About DiceBox"} className="dch-settings-dialog dch-help-dialog">
        <header><div><small>DiceBox</small><h2>{helpOpen==="guide"?"Getting started":"About DiceBox"}</h2></div>
          <button type="button" aria-label="Close help" onClick={() => setHelpOpen(null)}>×</button></header>
        <div className="dch-settings-content">
          {helpOpen==="guide"?<>
            <h3>Build campaigns through conversation</h3>
            <ol><li>Choose a campaign from the left, or create one from File.</li>
              <li>Describe your story, scenes, characters and goals in the Campaign Assistant chat.</li>
              <li>Use the map and Inspector only when you want to inspect or adjust a scene.</li>
              <li>Review available change proposals before applying them.</li></ol>
            <p>Full automatic campaign generation and Foundry deployment are being developed.
              The current chat provides conversation, inspection and reviewed scene proposals.</p>
            <p>Use File for projects, Edit for undo and redo, View for your layout, and the account menu for ChatGPT sign-in.</p>
          </>:<>
            <h3>DiceBox Campaign Helper</h3>
            <dl aria-label="Build identity">
              <dt>Application package version</dt><dd>{BUILD_IDENTITY.packageVersion}</dd>
              <dt>Source revision</dt><dd><code style={{ overflowWrap: "anywhere" }}>{BUILD_IDENTITY.sourceRevision ?? "Unknown"}</code></dd>
              <dt>Source checkout at bundle time</dt><dd>{BUILD_IDENTITY.checkoutState}</dd>
              <dt>Frontend mode</dt><dd>{BUILD_IDENTITY.frontendMode}</dd>
            </dl>
            <p>Build identity identifies this frontend, not approval for production deployment.</p>
            <p>An AI-first campaign creation studio, with an optional semantic editor and scene preview.</p>
            <p>Some features are still in development. Advanced tools are kept separate from everyday controls.</p>
          </>}
        </div>
      </section>
    </div>}
  </div>;
}