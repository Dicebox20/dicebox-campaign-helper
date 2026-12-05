import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

/** Developer-only diagnostics; never sends model requests or exposes credentials. */
type NativeRuntime = Readonly<{
  operation: "dicebox.desktop.developer-runtime-status";
  status: "PASS";
  provider: "native-tauri-debug-only";
  pid: number;
  version: string;
  identifier: "com.dicebox.campaign-helper.debug-harness" | "com.dicebox.campaign-helper.debug-relay-v1";
  mainWindowRegistered: boolean;
  buildProfile: "debug";
  noWrite: true;
  commandsAllowed: false;
}>;
type State = Readonly<{
  phase: "checking" | "verified" | "unavailable";
  runtime?: NativeRuntime;
  selection: "selected" | "not-selected" | "unknown";
}>;

export function verifyDeveloperRuntime(value: unknown): NativeRuntime {
  if (!value || typeof value !== "object") throw new Error("DCH_DEBUG_NATIVE_UNAVAILABLE");
  const v = value as Record<string, unknown>;
  if (v.operation !== "dicebox.desktop.developer-runtime-status"
    || v.status !== "PASS"
    || v.provider !== "native-tauri-debug-only"
    || v.buildProfile !== "debug"
    || (v.identifier !== "com.dicebox.campaign-helper.debug-harness" && v.identifier !== "com.dicebox.campaign-helper.debug-relay-v1")
    || v.noWrite !== true
    || v.commandsAllowed !== false
    || v.mainWindowRegistered !== true
    || !Number.isSafeInteger(v.pid) || (v.pid as number) <= 0
    || typeof v.version !== "string" || v.version.length < 1 || v.version.length > 80) {
    throw new Error("DCH_DEBUG_NATIVE_UNVERIFIED");
  }
  return v as NativeRuntime;
}

export function DevHarnessDiagnostics({ mode }: { mode: "banner" | "details" }) {
  const [state, setState] = useState<State>({ phase: "checking", selection: "unknown" });
  const refresh = useCallback(async () => {
    if (!import.meta.env.DEV) return;
    setState({ phase: "checking", selection: "unknown" });
    try {
      const runtime = verifyDeveloperRuntime(await invoke<unknown>("developer_runtime_status"));
      let selection: State["selection"] = "unknown";
      try {
        // Display only selection state, never a client ID or token.
        const selected = await invoke<string | null>("siwc_get_selected_chat_account");
        selection = selected === null ? "not-selected" : typeof selected === "string" && selected.length > 0 ? "selected" : "unknown";
      } catch { /* Keyring failure is UNKNOWN, not "not selected". */ }
      setState({ phase: "verified", runtime, selection });
    } catch {
      setState({ phase: "unavailable", selection: "unknown" });
    }
  }, []);
  useEffect(() => { if (import.meta.env.DEV) void refresh(); }, [refresh]);
  if (!import.meta.env.DEV) return null;
  if (mode === "banner") {
    return <span id="dch-debug-sandbox-banner" role="status"
      data-verified={state.phase === "verified"}
      title={state.phase === "verified"
        ? "This is an isolated testing workspace. Developer details are under View > Developer tools."
        : "The testing environment has not yet been verified."}
      className="dch-dev-sandbox-banner">
      {state.phase === "verified" ? "Test workspace"
        : state.phase === "checking" ? "Checking test mode…" : "Test mode not verified"}
    </span>;
  }  return <section id="dch-debug-diagnostics" aria-label="Developer harness diagnostics" className="dch-dev-diagnostics">
    <h3>Development sandbox — native diagnostics</h3>
    <p data-testid="dch-debug-native-check">Native Tauri: <strong>{state.phase === "verified" ? "verified" : state.phase === "checking" ? "checking" : "unavailable"}</strong></p>
    {state.runtime && <p>Version: {state.runtime.version}. Process ID: {state.runtime.pid}. Main window: {state.runtime.mainWindowRegistered ? "registered" : "not registered"}.</p>}
    <p data-testid="dch-debug-chat-account">Debug ChatGPT account selection: <strong>{state.selection === "selected" ? "selected (live plan access unverified)"
      : state.selection === "not-selected" ? "none — use Account at bottom left to connect"
      : "unknown"}</strong></p>
    <p>Native developer control is verified independently. A live in-app ChatGPT function call has not been verified by this panel.</p>
    <button type="button" onClick={() => void refresh()} disabled={state.phase === "checking"}>Refresh development diagnostics</button>
  </section>;
}
