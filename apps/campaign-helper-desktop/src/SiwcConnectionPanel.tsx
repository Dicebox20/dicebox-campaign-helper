import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export type SiwcAccountOption = {
  clientId: string;
  label: string;
  status: "plan_granted" | "identity_only" | "signed_out" | "registration_pending";
};
/** A pending issued client belongs to its previous account/workspace.
 * A different account must explicitly discard the incomplete record first. */
export function siwcPendingRegistration(accounts: SiwcAccountOption[]):SiwcAccountOption|undefined{
  return accounts.find((item)=>item.status==="registration_pending");
}
export function siwcNewRegistrationBlocked(accounts: SiwcAccountOption[],selection:string):boolean{
  return !selection && Boolean(siwcPendingRegistration(accounts));
}/** Only grant-bearing, already-registered accounts may be used for DCH chat. */
/** Excludes exactly selected account; includes pending registrations for cleanup. */
export function siwcUnusedRegistrations(accounts:SiwcAccountOption[],selected:string|null):SiwcAccountOption[]{
  return selected ? accounts.filter(a=>a.clientId!==selected) : [];
}export function siwcChatEligibleAccounts(accounts: SiwcAccountOption[]):SiwcAccountOption[]{
  return accounts.filter((account)=>account.status==="plan_granted");
}type SignInResult = {
  clientId: string;
  status: "plan_granted" | "identity_only" | "cancelled";
};
/**
 * One explicit browser approval activates the authenticated ChatGPT account
 * for DCH and saves the choice in the native Windows credential store.
 * No model requests or password handling occur here.
 */
export async function activateVerifiedChatSignIn(
  result: SignInResult,
  nativeInvoke: (command: string, args?: Record<string,unknown>) => Promise<unknown>,
): Promise<string> {
  const id=result.clientId;
  if(result.status!=="plan_granted" || typeof id!=="string" || id.length<15 || id.length>180
    || !/^oaiapp_[A-Za-z0-9_-]+$/.test(id)) {
    throw new Error("SIWC_SIGNIN_NO_PLAN_AUTHORIZATION");
  }
  await nativeInvoke("siwc_select_chat_account",{clientId:id});
  const confirmed=await nativeInvoke("siwc_get_selected_chat_account");
  if(confirmed!==id) throw new Error("SIWC_SIGNIN_SELECTION_NOT_CONFIRMED");
  return id;
}

export function siwcAccountStatusText(status: SiwcAccountOption["status"]): string {
  switch (status) {
    case "plan_granted": return "Signed in - plan permission granted";
    case "identity_only": return "Signed in - plan use disabled";
    case "signed_out": return "Saved account - sign in again";
    case "registration_pending": return "Registration incomplete - retry with a fresh code";
  }
}
/** Never reflect arbitrary native strings: only allowlisted nonsecret phase codes. */
export function siwcSafeLoginErrorDescription(error: unknown): string {
  const code = typeof error === "string" ? error : "";
  switch (code) {
    case "SIWC_TOKEN_NETWORK":
      return "SIWC_TOKEN_NETWORK: OpenAI token exchange could not be reached securely.";
    case "SIWC_TOKEN_INVALID_GRANT":
      return "SIWC_TOKEN_INVALID_GRANT: The authorization code was rejected or expired. Select the unfinished registration and retry with a fresh code.";
    case "SIWC_TOKEN_INVALID_CLIENT":
      return "SIWC_TOKEN_INVALID_CLIENT: The issued client registration was not accepted. DCH configuration requires review.";
    case "SIWC_TOKEN_INVALID_REQUEST":
      return "SIWC_TOKEN_INVALID_REQUEST: The OAuth exchange request was not accepted. DCH must be checked before retrying.";
    case "SIWC_TOKEN_UNAUTHORIZED_CLIENT":
      return "SIWC_TOKEN_UNAUTHORIZED_CLIENT: This client is not authorized for the attempted exchange.";
    case "SIWC_TOKEN_UNSUPPORTED_GRANT":
      return "SIWC_TOKEN_UNSUPPORTED_GRANT: The OAuth grant type was not accepted by OpenAI.";
    case "SIWC_TOKEN_ACCESS_DENIED":
      return "SIWC_TOKEN_ACCESS_DENIED: OpenAI declined the OAuth exchange. No connection was activated.";
    case "SIWC_TOKEN_REDIRECT":
      return "SIWC_TOKEN_REDIRECT: The trusted token endpoint unexpectedly redirected.";
    case "SIWC_TOKEN_RATE_LIMITED":
      return "SIWC_TOKEN_RATE_LIMITED: OpenAI is limiting OAuth exchange requests. Avoid repeated sign-ins.";
    case "SIWC_TOKEN_SERVER_ERROR":
      return "SIWC_TOKEN_SERVER_ERROR: OpenAI token exchange is temporarily unavailable.";
    case "SIWC_PENDING_RETRY_REQUIRED":
      return "SIWC_PENDING_RETRY_REQUIRED: An Unfinished ChatGPT registration exists. Retry it only with the original account/workspace, or discard it to sign in with a different account.";
    case "SIWC_PENDING_DISCARD_FAILED":
      return "SIWC_PENDING_DISCARD_FAILED: DCH could not clear the unfinished registration safely. Saved accounts were not changed.";    case "SIWC_PENDING_SAVE_FAILED":
      return "SIWC_PENDING_SAVE_FAILED: DCH could not preserve the issued client registration. No account activated.";
    case "SIWC_ACCOUNT_SELECTION_INVALID":
      return "SIWC_ACCOUNT_SELECTION_INVALID: The selected registration is not saved on this computer.";
    case "SIWC_TOKEN_REJECTED":
      return "SIWC_TOKEN_REJECTED: OpenAI declined the one-time code exchange. A fresh sign-in is required.";
    case "SIWC_TOKEN_RESPONSE_INVALID":
      return "SIWC_TOKEN_RESPONSE_INVALID: OpenAI returned a response DCH could not validate.";
    case "SIWC_JWKS_UNAVAILABLE":
      return "SIWC_JWKS_UNAVAILABLE: DCH could not verify OpenAI's signing-key service.";
    case "SIWC_IDENTITY_UNVERIFIED":
      return "SIWC_IDENTITY_UNVERIFIED: DCH could not verify the signed account identity or granted permissions.";
    case "SIWC_CALLBACK_FAILED":
      return "SIWC_CALLBACK_FAILED: The local browser callback did not complete securely.";
    case "SIWC_OS_STORE_FAILED":
      return "SIWC_OS_STORE_FAILED: Windows could not securely save the verified account.";
    case "SIWC_CATALOG_SAVE_FAILED":
      return "SIWC_CATALOG_SAVE_FAILED: The protected account registration could not be saved.";
    case "SIWC_SIGNIN_CANCELLED":
      return "SIWC_SIGNIN_CANCELLED: The authorization was cancelled.";
    case "SIWC_SIGNIN_SETUP_FAILED":
      return "SIWC_SIGNIN_SETUP_FAILED: The browser sign-in could not be started or completed securely.";
    default:
      return "SIWC_UNKNOWN: Sign-in did not complete. Account tokens were not confirmed saved.";
  }
}
export type SiwcReadinessState =
  "sign_in_required" | "browser_authorization_in_progress" | "saved_account_needs_selection" |
  "saved_account_selected_live_check_pending" |
  "selected_account_plan_permission_missing" |
  "selected_account_reauthorization_required" |
  "selected_account_registration_incomplete" | "saved_selection_needs_review" |
  "registration_incomplete" | "plan_permission_missing" |
  "saved_account_reauthorization_required";
export type SiwcReadiness = Readonly<{
  schemaVersion:1;
  source:"native-siwc-protected-catalog";
  state:SiwcReadinessState;
  selectedAccountSaved:boolean;
  savedPlanAccountExists:boolean;
  savedAccountCount:number;
  userActionRequired:boolean;
  liveProviderVerified:false;
  noProviderCalls:true;
  noModelCalls:true;
  noCredentialValuesReturned:true;
}>;
const readinessStates:ReadonlySet<string> = new Set([
  "sign_in_required","browser_authorization_in_progress","saved_account_needs_selection",
  "saved_account_selected_live_check_pending",
  "selected_account_plan_permission_missing",
  "selected_account_reauthorization_required",
  "selected_account_registration_incomplete","saved_selection_needs_review",
  "registration_incomplete","plan_permission_missing",
  "saved_account_reauthorization_required"
]);
export function verifySiwcReadiness(raw:unknown):SiwcReadiness {
  if(!raw || typeof raw!=="object" || Array.isArray(raw))throw new Error("SIWC_READINESS_UNVERIFIED");
  const r=raw as Record<string,unknown>;
  const allowed=new Set(["schemaVersion","source","state","selectedAccountSaved",
    "savedPlanAccountExists","savedAccountCount","userActionRequired",
    "liveProviderVerified","noProviderCalls","noModelCalls","noCredentialValuesReturned"]);
  if(Object.keys(r).length!==allowed.size || Object.keys(r).some(key=>!allowed.has(key)))
    throw new Error("SIWC_READINESS_UNVERIFIED");
  if(r.schemaVersion!==1 || r.source!=="native-siwc-protected-catalog"
    || typeof r.state!=="string" || !readinessStates.has(r.state)
    || typeof r.selectedAccountSaved!=="boolean"
    || typeof r.savedPlanAccountExists!=="boolean"
    || !Number.isSafeInteger(r.savedAccountCount) || (r.savedAccountCount as number)<0
    || (r.savedAccountCount as number)>9
    || typeof r.userActionRequired!=="boolean"
    || r.liveProviderVerified!==false || r.noProviderCalls!==true
    || r.noModelCalls!==true || r.noCredentialValuesReturned!==true
    || (r.state==="saved_account_selected_live_check_pending" &&
        (r.selectedAccountSaved!==true || r.savedPlanAccountExists!==true || r.userActionRequired!==false))
    || (r.state==="sign_in_required" &&
        (r.selectedAccountSaved!==false || r.savedAccountCount!==0))
  ) throw new Error("SIWC_READINESS_UNVERIFIED");
  return r as SiwcReadiness;
}
export function siwcReadinessText(state:SiwcReadinessState):string {
  switch(state){
    case "sign_in_required": return "Not signed in. Choose Continue with ChatGPT to authorize DCH in your browser.";
    case "browser_authorization_in_progress": return "Complete ChatGPT sign-in in your browser. DCH has not yet activated an account.";
    case "saved_account_needs_selection": return "Your ChatGPT authorization is saved. Select the account to use for DCH chat.";
    case "saved_account_selected_live_check_pending": return "Saved ChatGPT account selected. Sign-in can survive app restarts; a live ChatGPT response has not yet been verified.";
    case "selected_account_plan_permission_missing": case "plan_permission_missing":
      return "This account does not currently have the required ChatGPT-plan permission.";
    case "selected_account_reauthorization_required": case "saved_account_reauthorization_required":
      return "The saved authorization needs a new ChatGPT sign-in.";
    case "selected_account_registration_incomplete": case "registration_incomplete":
      return "An earlier account registration is unfinished. Retry or resolve it before switching accounts.";
    case "saved_selection_needs_review":
      return "The previously selected account no longer matches a saved registration. Review the saved accounts.";
  }
}

type Props = { nativeAvailable: boolean; onAccountChange?: () => void };
export function SiwcConnectionPanel({ nativeAvailable, onAccountChange }: Props) {
  const [accounts, setAccounts] = useState<SiwcAccountOption[]>([]);
  const [selection, setSelection] = useState("");
  const [chatChoice, setChatChoice] = useState("");
  const [activeChatClient, setActiveChatClient] = useState<string | null>(null);
  const [chatSaving, setChatSaving] = useState(false);
  const [chatStatus, setChatStatus] = useState("");
  const [removeOtherConfirm,setRemoveOtherConfirm]=useState(false);
  const [removeOtherPending,setRemoveOtherPending]=useState(false);
  const [signOutConfirm,setSignOutConfirm]=useState(false);
  const [signOutPending,setSignOutPending]=useState(false);
  const [browser, setBrowser] = useState<"chrome" | "default">("chrome");
  const [pending, setPending] = useState(false);
  const [discardConfirm, setDiscardConfirm] = useState(false);
  const [discarding, setDiscarding] = useState(false);
  const [notice, setNotice] = useState("");
  const [problem, setProblem] = useState("");
  const [readiness, setReadiness] = useState<SiwcReadiness|null>(null);
  const [readinessError, setReadinessError] = useState(false);
  async function refreshReadiness() {
    if (!nativeAvailable) return;
    try {
      const raw=await invoke<unknown>("siwc_connection_readiness");
      setReadiness(verifySiwcReadiness(raw));
      setReadinessError(false);
    } catch { setReadiness(null);setReadinessError(true); }
  }
  useEffect(() => {
    if (!nativeAvailable) return;
    let current=true;

    void Promise.all([
      invoke<SiwcAccountOption[]>("siwc_list_account_options"),
      invoke<string | null>("siwc_get_selected_chat_account"),
    ]).then(([results,selected])=>{
      if(!current)return;
      setAccounts(results);
      setActiveChatClient(selected);
      setChatChoice(selected && results.some(a=>a.clientId===selected && a.status==="plan_granted") ? selected : "");
      // First load the protected account catalog/host ID, then query the
      // native status. Parallel first-run host creation can race on Windows.
      void invoke<unknown>("siwc_connection_readiness").then(raw=>{
        if(current){setReadiness(verifySiwcReadiness(raw));setReadinessError(false);}
      }).catch(()=>{if(current){setReadiness(null);setReadinessError(true);}});
    }).catch(()=>{if(current)setProblem("Protected ChatGPT accounts could not be loaded.");});
    return ()=>{current=false;};
  },[nativeAvailable]);  async function refreshAccounts() {
    try {
      const [next,selected]=await Promise.all([
        invoke<SiwcAccountOption[]>("siwc_list_account_options"),
        invoke<string | null>("siwc_get_selected_chat_account"),
      ]);
      setAccounts(next);
      setActiveChatClient(selected);
      if(selected && next.some(a=>a.clientId===selected && a.status==="plan_granted"))setChatChoice(selected);
      setProblem("");
      await refreshReadiness();
    } catch {
      setReadiness(null);
      setReadinessError(true);
      setProblem("Protected ChatGPT accounts could not be loaded.");
    }
  }
  const oldAccounts=siwcUnusedRegistrations(accounts,activeChatClient);
  const chatAccounts=siwcChatEligibleAccounts(accounts);
  const activeChatAccount=chatAccounts.find(a=>a.clientId===activeChatClient);
  const canChooseChat=Boolean(chatChoice && chatAccounts.some(a=>a.clientId===chatChoice));
  async function signOutSelectedAccount(){
    if(!nativeAvailable || !signOutConfirm || signOutPending || !activeChatAccount)return;
    setSignOutPending(true);setChatStatus("");
    try{
      const revoked=await invoke<boolean>("siwc_sign_out_active_chat_account",{confirm:true});
      setSignOutConfirm(false);
      await refreshAccounts();
      onAccountChange?.();
      setChatChoice("");
      setChatStatus(revoked
        ? "Signed out. The selected ChatGPT renewable session was revoked and its local DCH credentials cleared."
        : "Signed out locally. OpenAI remote revocation could not be confirmed; you can disconnect DCH in ChatGPT Settings. Your saved account can be signed in again.");
    }catch(error:unknown){
      setChatStatus(String(error).includes("SIWC_SIGNOUT_REFRESH_IN_PROGRESS")
        ? "A ChatGPT token renewal is in progress. Sign-out was not started; try again after the current request completes."
        : "SIWC_SIGNOUT_LOCAL_FAILED: Sign-out could not be confirmed. Check Account status before retrying; no automatic retry was attempted.");
    }finally{setSignOutPending(false)}
  }  async function removeOtherSavedAccounts(){
    if(!nativeAvailable || !removeOtherConfirm || removeOtherPending || pending || !activeChatAccount)return;
    setRemoveOtherPending(true);setChatStatus("");
    try{
      const removed=await invoke<number>("siwc_remove_other_saved_accounts",{confirm:true});
      setRemoveOtherConfirm(false);
      await refreshAccounts();
      setChatStatus(removed===0
        ? "No other saved signed-in accounts needed removal."
        : "Removed "+removed+" unused saved account registration(s) and their local credentials. Your active chat account was preserved.");
    }catch{
      setChatStatus("SIWC_CLEANUP_FAILED: The active Plus account was preserved. Check account list before retrying.");
    }finally{setRemoveOtherPending(false)}
  }  async function useSelectedAccountForChat(){
    if(!nativeAvailable || pending || discarding || chatSaving || !canChooseChat)return;
    setChatSaving(true);setChatStatus("");
    try{
      await invoke<void>("siwc_select_chat_account",{clientId:chatChoice});
      const confirmed=await invoke<string | null>("siwc_get_selected_chat_account");
      if(confirmed!==chatChoice)throw new Error("Chat account selection not confirmed");
      setActiveChatClient(confirmed);
      await refreshReadiness();
      onAccountChange?.();
      setChatStatus("DCH chat account selected. Failed messages were not resent. Send one new read-only message to test the connection.");
    }catch{
      setChatStatus("SIWC_CHAT_ACCOUNT_SELECTION_FAILED: Could not activate the chosen account. No messages were sent.");
    }finally{setChatSaving(false)}
  }  const unfinished=siwcPendingRegistration(accounts);
  const mustResolveUnfinished=siwcNewRegistrationBlocked(accounts,selection);
  async function discardUnfinished(){
    if (!nativeAvailable || pending || discarding || !unfinished || !discardConfirm) return;
    setDiscarding(true);
    setProblem("");
    try{
      await invoke<boolean>("siwc_discard_unfinished_registration");
      // The native command deletes only the unverified host-bound client;
      // no signed account, credentials or browser session are touched.
      setAccounts((previous)=>previous.filter((account)=>account.status!=="registration_pending"));
      setSelection("");
      setNotice("Unfinished registration discarded. Select Continue with ChatGPT to register your different account in Chrome.");
      setDiscardConfirm(false);
      try{
        const refreshed=await invoke<SiwcAccountOption[]>("siwc_list_account_options");
        setAccounts(refreshed);
      }catch{
        setProblem("Registration was discarded. The account list could not be refreshed.");
      }
    }catch(error:unknown){
      setProblem(siwcSafeLoginErrorDescription(error));
    }finally{setDiscarding(false)}
  }
  async function beginSignIn() {
    if (!nativeAvailable || pending || discarding) return;
    if (mustResolveUnfinished) {
      setProblem(siwcSafeLoginErrorDescription("SIWC_PENDING_RETRY_REQUIRED"));
      return;
    }
    setProblem("");
    setNotice("Waiting for your approval in the selected browser. No account data is copied from its profile.");
    setPending(true);
    try {
      const result = await invoke<SignInResult>("siwc_begin_sign_in", {
        browser, selectedClientId: selection || null,
      });
      if (result.status === "cancelled") {
        setNotice("ChatGPT sign-in cancelled.");
        await refreshAccounts();
      } else if (result.status === "identity_only") {
        setNotice("Account signed in. ChatGPT-plan use remains disabled.");
        await refreshAccounts();
      } else {
        // An official browser approval also selects this verified plan account.
        try {
          const selected=await activateVerifiedChatSignIn(result, invoke);
          setActiveChatClient(selected);
          setChatChoice(selected);
          await refreshAccounts();
          onAccountChange?.();
          setNotice("Signed in with ChatGPT. DCH will remember this account and renew authorization when permitted. Send one message to verify connectivity.");
        } catch {
          // The approved OAuth grant may be saved even if activation fails.
          // Leave it available for explicit selection; never erase credentials.
          await refreshAccounts();
          setChatChoice(result.clientId);
          setNotice("ChatGPT sign-in saved, but the account could not be activated automatically. Choose it under DCH chat account and select Use this account for DCH chat.");
          setChatStatus("SIWC_CHAT_ACCOUNT_SELECTION_FAILED: No chat messages were sent.");
        }
      }
    } catch (error: unknown) {
      setProblem(siwcSafeLoginErrorDescription(error));
      setNotice("");
      // Invalid grant leaves the state-verified issued ID in protected native
      // storage. Refresh only read-only options without hiding the failure.
      try {
        const refreshed = await invoke<SiwcAccountOption[]>("siwc_list_account_options");
        setAccounts(refreshed);
      } catch {
        // Preserve the original OAuth error and permit manual refresh.
      }
    } finally {
      setPending(false);
    }
  }
  async function cancelSignIn() {
    if (!pending) return;
    try {
      await invoke<boolean>("siwc_cancel_sign_in");
      setNotice("Cancelling the pending ChatGPT sign-in...");
    } catch {
      setProblem("Could not confirm cancellation. Close the authorization tab without approving it.");
    }
  }
  return <section className="siwc-connection-panel" aria-label="ChatGPT account connection">
    <strong>ChatGPT account</strong>
    <div id="dch-siwc-readiness" className="siwc-readiness" data-state={readiness?.state ?? "unverified"} role="status">
      <strong>Sign-in status</strong>
      <p>{!nativeAvailable ? "Sign-in is available in the DCH desktop application."
        : readiness ? siwcReadinessText(readiness.state)
        : readinessError ? "Could not verify saved ChatGPT authorization in this desktop build."
        : "Checking protected ChatGPT account state..."}</p>
      <small>This status is read from local protected accounts, not a live OpenAI connection test. DCH never asks for your password.</small>
      {nativeAvailable && <button type="button" id="dch-siwc-readiness-refresh" onClick={()=>void refreshReadiness()} disabled={pending || discarding}>Refresh sign-in status</button>}
    </div>
    <p>Choose an eligible ChatGPT Plus or Pro account and workspace in Chrome for plan usage. A Free account may be unable to grant the required permission. Your saved connection is reused across restarts; only sign in again if renewal is unavailable or authorization has ended.</p>
    {!nativeAvailable ? <p>Account sign-in is available only in the installed DCH desktop app.</p> : <>
      <div className="siwc-chat-account-picker" role="group" aria-label="DCH chat account selection">
        <strong>Account used for DCH chat</strong>
        <p>This is separate from signing in. Choose the account with ChatGPT plan permission, then confirm. Other accounts and saved credentials stay unchanged.</p>
        <label htmlFor="siwc-chat-active-select">Chat account for replies</label>
        <select id="siwc-chat-active-select" value={chatChoice} disabled={pending || discarding || chatSaving}
          onChange={(event)=>{setChatChoice(event.target.value);setChatStatus("");}}>
          <option value="">Select a plan-authorized account</option>
          {chatAccounts.map((account)=><option key={account.clientId} value={account.clientId}>
            {account.label} - Plan permission granted
          </option>)}
        </select>
        <button type="button" disabled={!canChooseChat || pending || discarding || chatSaving}
          onClick={()=>void useSelectedAccountForChat()}>
          Use this account for DCH chat
        </button>
        {activeChatAccount
          ? <p role="status">Selected for replies: {activeChatAccount.label}</p>
          : <p role="status">No plan-authorized DCH chat account selected yet.</p>}
        {chatStatus && <p role="status">{chatStatus}</p>}
        <small>Previously failed prompts remain in local history and are never automatically resent.</small>
        <div className="siwc-saved-account-cleanup" role="group" aria-label="Saved account cleanup">
          <strong>Saved sign-in</strong>
          <p>DCH remembers your selected Plus account securely across restarts. When access expires, it tries renewing automatically without opening Chrome. You may have to sign in again only if OpenAI expires, revokes or declines renewal.</p>
          {activeChatAccount && oldAccounts.length>0 && <>
            <button type="button" disabled={pending || removeOtherPending || chatSaving}
              onClick={()=>setRemoveOtherConfirm(v=>!v)}>Remove other saved/unfinished registrations ({oldAccounts.length})</button>
            {removeOtherConfirm && <div role="group" aria-label="Confirm removal of old accounts">
              <p>This permanently removes {oldAccounts.length} other registrations, including unfinished ones, and any associated local DCH credentials. Your selected Plus account remains untouched. This does not confirm remote OpenAI session revocation.</p>
              <button type="button" disabled={pending || removeOtherPending || chatSaving}
                onClick={()=>void removeOtherSavedAccounts()}>Confirm remove other accounts</button>
              <button type="button" disabled={removeOtherPending}
                onClick={()=>setRemoveOtherConfirm(false)}>Keep other accounts</button>
            </div>}
          </>}
          {activeChatAccount && <div role="group" aria-label="Sign out selected ChatGPT account">
            <button type="button" disabled={signOutPending || pending || removeOtherPending || chatSaving}
              onClick={()=>{setSignOutConfirm(v=>!v);setRemoveOtherConfirm(false);}}>
              Sign out of selected ChatGPT account
            </button>
            {signOutConfirm && <div role="group" aria-label="Confirm ChatGPT sign out">
              <p>Stop using this Plus account in DCH, attempt to revoke its renewable session with OpenAI, and clear its local tokens. This will not delete your account registration or DCH conversations.</p>
              <button type="button" disabled={signOutPending || pending}
                onClick={()=>void signOutSelectedAccount()}>Confirm sign out</button>
              <button type="button" disabled={signOutPending}
                onClick={()=>setSignOutConfirm(false)}>Stay signed in</button>
            </div>}
          </div>}          {!activeChatAccount && <small>Choose the active Plus account first; removal is disabled until then.</small>}
        </div>
      </div>      <label htmlFor="siwc-saved-account">ChatGPT account</label>
      <select id="siwc-saved-account" value={selection} disabled={pending || discarding}
        onChange={(event) => { setSelection(event.target.value); setDiscardConfirm(false); setProblem(""); }}>
        <option value="">Add another ChatGPT account</option>
        {accounts.map((account) => <option key={account.clientId} value={account.clientId}>
          {account.label} - {siwcAccountStatusText(account.status)}
        </option>)}
      </select>
      {unfinished && <div className="siwc-unfinished-notice" role="group" aria-label="Unfinished ChatGPT registration recovery">
        <strong>Unfinished registration from a previous sign-in</strong>
        <p>An issued client belongs to the account and workspace used when it was registered. A retry is only for that same account and workspace.</p>
        <button type="button" disabled={pending || discarding}
          onClick={()=>{setSelection(unfinished.clientId);setDiscardConfirm(false);setProblem("");}}>
          Retry unfinished registration (original account)
        </button>
        <button type="button" disabled={pending || discarding}
          onClick={()=>{setDiscardConfirm(true);setSelection("");setProblem("");}}>
          Use a different ChatGPT account or workspace
        </button>
        {discardConfirm && <div className="siwc-discard-confirm" role="group" aria-label="Confirm different ChatGPT account">
          <p>To sign into your subscribed account, discard this unfinished registration first. This removes only the unverified client ID; saved accounts and their credentials stay intact.</p>
          <button type="button" disabled={pending || discarding}
            onClick={()=>void discardUnfinished()}>Discard unfinished registration</button>
          <button type="button" disabled={pending || discarding}
            onClick={()=>setDiscardConfirm(false)}>Keep unfinished registration</button>
        </div>}
      </div>}
      {mustResolveUnfinished && <p role="status">To add a different account, choose the different-account action above first. Continue is disabled until the unfinished registration is resolved.</p>}
      {selection && unfinished?.clientId===selection && <p role="status">You selected the previous registration. Only continue if Chrome will authorize the same account and workspace.</p>}      <label htmlFor="siwc-browser-choice">Open sign-in with</label>
      <select id="siwc-browser-choice" value={browser} disabled={pending || discarding}
        onChange={(event) => setBrowser(event.target.value as "chrome" | "default")}>
        <option value="chrome">Google Chrome (normal browser profile)</option>
        <option value="default">Default system browser</option>
      </select>
      <div className="siwc-connection-actions">
        <button type="button" disabled={pending || discarding || mustResolveUnfinished} onClick={() => void beginSignIn()}>Continue with ChatGPT</button>
        {pending && <button type="button" onClick={() => void cancelSignIn()}>Cancel sign-in</button>}
        {!pending && <button type="button" disabled={discarding} onClick={() => void refreshAccounts()}>Refresh accounts</button>}
      </div>
    </>}
    {notice && <p role="status">{notice}</p>}
    {problem && <p role="alert">{problem}</p>}
    <small>Existing ChatGPT sessions, project history, and browser cookies are not imported. No automatic API-key billing fallback.</small>
  </section>;
}
