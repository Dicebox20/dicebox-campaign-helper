import {useEffect,useState,useRef} from "react";
import {invoke} from "@tauri-apps/api/core";

const schema="dch.context-enrollment-preparation.v1";
const denied=()=>new Error("Invalid native enrollment preparation receipt.");
const obj=(x:unknown):x is Record<string,unknown>=>typeof x==="object"&&x!==null&&!Array.isArray(x);
const exact=(x:unknown,keys:readonly string[]):x is Record<string,unknown>=>obj(x)&&Object.keys(x).length===keys.length&&keys.every(k=>Object.prototype.hasOwnProperty.call(x,k));
const id=(x:unknown):x is string=>typeof x==="string"&&/^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$/.test(x);
const digest=(x:unknown):x is string=>typeof x==="string"&&/^[a-f0-9]{64}$/.test(x);
const integer=(x:unknown,min:number,max:number)=>typeof x==="number"&&Number.isSafeInteger(x)&&x>=min&&x<=max;
export type OwnerPreparationResult={status:"CANCELLED_NO_WRITE"}|{status:"PREPARED_NOT_GRANTED";request:Record<string,unknown>};
export function verifyOwnerPreparationReceipt(v:unknown):OwnerPreparationResult{
 if(!obj(v)||v.schemaVersion!==schema)throw denied();
 if(v.status==="CANCELLED_NO_WRITE"){
  if(!exact(v,["schemaVersion","status","noWrite","grantRecorded","noMessageSent"])||v.noWrite!==true||v.grantRecorded!==false||v.noMessageSent!==true)throw denied();
  return {status:"CANCELLED_NO_WRITE"};
 }
 if(!exact(v,["schemaVersion","status","intentSha256","credentialStoredInOsVault","rawCredentialReturned","grantRecorded","foremanAuthorityGranted","noMessageSent","grantRequest"])||
  v.status!=="PREPARED_NOT_GRANTED"||!digest(v.intentSha256)||v.credentialStoredInOsVault!==true||v.rawCredentialReturned!==false||v.grantRecorded!==false||v.foremanAuthorityGranted!==false||v.noMessageSent!==true)throw denied();
 const r=v.grantRequest;
 if(!exact(r,["projectKey","expectedVersion","operationId","grantId","principal","taskIds","ttlSeconds","authorityReference","tokenSha256"])||
  !id(r.projectKey)||!id(r.operationId)||!id(r.grantId)||!integer(r.expectedVersion,1,Number.MAX_SAFE_INTEGER)||!integer(r.ttlSeconds,60,86400)||
  !digest(r.tokenSha256)||typeof r.authorityReference!=="string"||r.authorityReference.length<1||r.authorityReference.length>180||r.authorityReference.trim()!==r.authorityReference||!/^[ -~]+$/.test(r.authorityReference)||
  !Array.isArray(r.taskIds)||r.taskIds.length<1||r.taskIds.length>16||r.taskIds.some((t,i,a)=>!id(t)||(i>0&&String(t)<=String(a[i-1]))))throw denied();
 const p=r.principal;
 if(!exact(p,["platform","projectId","conversationId","actorId"])||p.platform!=="other"||p.projectId!==r.projectKey||p.actorId!=="dch-context-reader"||typeof p.conversationId!=="string"||!/^dch-install-[a-f0-9]{32}$/.test(p.conversationId))throw denied();
 // Only a validated digest-only request is displayed. Never append to chat history.
 return {status:"PREPARED_NOT_GRANTED",request:r};
}
export async function prepareOwnerBridgeEnrollment(nativeInvoke:typeof invoke=invoke):Promise<OwnerPreparationResult>{
 return verifyOwnerPreparationReceipt(await nativeInvoke("prepare_siwc_bridge_owner_enrollment"));
}
export function OwnerBridgeEnrollment({nativeAvailable,disabled}:{nativeAvailable:boolean;disabled:boolean}){
 const [available,setAvailable]=useState(false);
 const [busy,setBusy]=useState(false);
 const [message,setMessage]=useState("");
 const [request,setRequest]=useState<Record<string,unknown>|null>(null);
 const running=useRef(false);
 useEffect(()=>{
  let active=true;setAvailable(false);
  if(nativeAvailable)void invoke<boolean>("siwc_bridge_owner_preparation_available").then(v=>{if(active)setAvailable(v===true);}).catch(()=>{if(active)setAvailable(false);});
  return()=>{active=false;};
 },[nativeAvailable]);
 if(!available)return null; // Default/offline layout stays unchanged.
 async function prepare(){
  if(running.current||disabled||!available)return;
  running.current=true;setBusy(true);setMessage("");setRequest(null);
  try{
   const r=await prepareOwnerBridgeEnrollment();
   if(r.status==="CANCELLED_NO_WRITE"){setMessage("Cancelled. No credential or grant was created by this action.");return;}
   setRequest(r.request);setMessage("Credential prepared locally. Access has NOT been granted. Give this digest-only request to the existing registry administrator only after approval.");
  }catch{setMessage("Preparation unavailable or denied. No grant was issued. Reconcile the exact preparation record before retrying.");}
  finally{running.current=false;setBusy(false);}
 }
 return <div className="dch-menu-actions" aria-label="Owner Bridge enrollment preparation" style={{display:"grid",gap:6,minWidth:0}}>
  <button type="button" disabled={disabled||busy} onClick={()=>void prepare()}>Review local Bridge enrollment...</button>
  {message&&<small role="status" style={{overflowWrap:"anywhere"}}>{message}</small>}
  {request&&<><label htmlFor="dch-bridge-owner-grant-request">Digest-only administrator request (not sent)</label><textarea id="dch-bridge-owner-grant-request" readOnly rows={7} style={{width:"100%",boxSizing:"border-box",minWidth:0,resize:"vertical"}} value={JSON.stringify(request,null,2)}/></>}
 </div>;
}
