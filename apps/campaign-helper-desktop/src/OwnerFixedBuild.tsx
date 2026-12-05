import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
const bad=()=>new Error("Invalid fixed-build receipt");
const compiler="50d4c0aeea605618d7a1b7e9888fcdfcc8af5556072f9c0ad16ffaa304d0d81a";
const obj=(v:unknown):v is Record<string,unknown>=>typeof v==="object"&&v!==null&&!Array.isArray(v);
const exact=(v:unknown,keys:string[]):v is Record<string,unknown>=>obj(v)&&Object.keys(v).length===keys.length&&keys.every(k=>Object.hasOwn(v,k));
const hex=(v:unknown,n=64):v is string=>typeof v==="string"&&v.length===n&&/^[a-f0-9]+$/.test(v);
const int=(v:unknown,min:number,max:number):v is number=>typeof v==="number"&&Number.isSafeInteger(v)&&v>=min&&v<=max;
const rel=(p:unknown):p is string=>typeof p==="string"&&p.length>0&&p.length<=300&&/^[\x20-\x7e]+$/.test(p)&&p.split("/").every(x=>x!==""&&x!=="."&&x!==".."&&!/[<>:"\\|?*]/.test(x)&&!/[. ]$/.test(x));
function canonical(v:unknown):string{
 if(Array.isArray(v))return "["+v.map(canonical).join(",")+"]";
 if(obj(v))return "{"+Object.keys(v).sort().map(k=>JSON.stringify(k)+":"+canonical(v[k])).join(",")+"}";
 return JSON.stringify(v);
}
async function hash(v:unknown):Promise<string>{
 const digest=await crypto.subtle.digest("SHA-256",new TextEncoder().encode(canonical(v)));
 return Array.from(new Uint8Array(digest),b=>b.toString(16).padStart(2,"0")).join("");
}
type TerminalStatus="PASS"|"FAIL"|"START_DENIED"|"TIMED_OUT"|"LIMIT_EXCEEDED"|"PROCESS_FAILED";
export type FixedBuildView={status:"ABSENT"|"CANCELLED_NO_WRITE"}|{status:TerminalStatus;operationId:string;intentSha256:string;artifactTreeSha256:string;recordSha256:string;emittedFiles:number;emittedBytes:number;sourceFiles:number;diagnostics:number};
export async function verifyFixedBuildReceipt(v:unknown):Promise<FixedBuildView>{
 if(exact(v,["schemaVersion","status","noWrite"])&&v.noWrite===true){
  if(v.schemaVersion==="dch.fixed-build-cancelled.v1"&&v.status==="CANCELLED_NO_WRITE")return {status:"CANCELLED_NO_WRITE"};
  if(v.schemaVersion==="dch.fixed-build-lookup.v1"&&v.status==="ABSENT")return {status:"ABSENT"};
 }
 if(!exact(v,["record","recordSha256"])||!hex(v.recordSha256))throw bad();
 const r=v.record;
 if(!exact(r,["schemaVersion","operationId","intentSha256","sourceTreeSha256","scope","status","exitCode","durationMs","artifacts","artifactTreeSha256","compilerTreeSha256","compilerResult","ownerApproved","approvalConsumed","productionPromotion","runnableBundle","noFoundryWriteAuthorized","executionIsolation"])||
  r.schemaVersion!=="dch.fixed-build-receipt.v1"||!hex(r.operationId,32)||!hex(r.intentSha256)||!hex(r.sourceTreeSha256)||r.scope!=="dch-frontend-typescript-emit"||
  !hex(r.artifactTreeSha256)||r.compilerTreeSha256!==compiler||!int(r.durationMs,0,300000)||r.ownerApproved!==true||r.approvalConsumed!==true||r.productionPromotion!==false||r.runnableBundle!==false||r.noFoundryWriteAuthorized!==true||r.executionIsolation!=="windows-single-process-job-not-os-filesystem-sandbox")throw bad();
 if(!Array.isArray(r.artifacts)||r.artifacts.length>5001)throw bad();
 let prior="",count=0,bytes=0,resultCount=0,total=0;
 for(const a of r.artifacts){
  if(!exact(a,["path","bytes","sha256"])||!rel(a.path)||a.path<=prior||!int(a.bytes,0,24*1024*1024+65536)||!hex(a.sha256))throw bad();
  prior=a.path;total+=a.bytes;
  if(a.path==="result.json"){resultCount++;continue;}
  if(!/\.jsx?$/.test(a.path)||!(/^(apps\/campaign-helper-desktop\/src\/|packages\/dicebox-(bridge|codex-adapter|compiler|core|director|scene|storage)\/src\/)/.test(a.path)))throw bad();
  count++;bytes+=a.bytes;
 }
 if(total>24*1024*1024+65536)throw bad();
 let sources=0,diagnostics=0;
 if(r.status==="PASS"||r.status==="FAIL"){
  const c=r.compilerResult;
  if(r.exitCode!==(r.status==="PASS"?0:2)||!exact(c,["schemaVersion","status","sourceFiles","emittedFiles","emittedBytes","diagnostics"])||c.schemaVersion!=="dch.fixed-typescript-result.v1"||c.status!==r.status||
   !int(c.sourceFiles,0,12000)||c.emittedFiles!==count||c.emittedBytes!==bytes||resultCount!==1||!Array.isArray(c.diagnostics)||c.diagnostics.length>128||r.status==="PASS"&&(c.sourceFiles===0||count===0))throw bad();
  for(const d of c.diagnostics){if(!exact(d,["code","category","path","line"])||!int(d.code,0,Number.MAX_SAFE_INTEGER)||!int(d.category,0,3)||!(d.path===null||rel(d.path))||!(d.line===null||int(d.line,1,Number.MAX_SAFE_INTEGER)))throw bad();}
  sources=c.sourceFiles;diagnostics=c.diagnostics.length;
 }else if(r.status==="START_DENIED"||r.status==="TIMED_OUT"||r.status==="LIMIT_EXCEEDED"){
  if(r.exitCode!==null||r.compilerResult!==null)throw bad();
 }else if(r.status==="PROCESS_FAILED"){
  if(!int(r.exitCode,1,4294967295)||r.exitCode===2||r.compilerResult!==null)throw bad();
 }else throw bad();
 if(await hash(r.artifacts)!==r.artifactTreeSha256||await hash(r)!==v.recordSha256)throw bad();
 return {status:r.status,operationId:r.operationId,intentSha256:r.intentSha256,artifactTreeSha256:r.artifactTreeSha256,recordSha256:v.recordSha256,emittedFiles:count,emittedBytes:bytes,sourceFiles:sources,diagnostics};
}
export async function requestFixedBuild(kind:"execute"|"lookup",nativeInvoke:typeof invoke=invoke):Promise<FixedBuildView>{
 return verifyFixedBuildReceipt(await nativeInvoke(kind==="execute"?"execute_siwc_fixed_build":"lookup_siwc_fixed_build"));
}
export function OwnerFixedBuild({nativeAvailable,disabled}:{nativeAvailable:boolean;disabled:boolean}){
 const [available,setAvailable]=useState(false),[busy,setBusy]=useState(false),[message,setMessage]=useState(""),[receipt,setReceipt]=useState<FixedBuildView|null>(null);
 const running=useRef(false);
 useEffect(()=>{let active=true;setAvailable(false);if(nativeAvailable)void invoke<boolean>("siwc_fixed_build_owner_available").then(v=>{if(active)setAvailable(v===true);}).catch(()=>{if(active)setAvailable(false);});return()=>{active=false;};},[nativeAvailable]);
 if(!available)return null;
 async function action(kind:"execute"|"lookup"){
  if(disabled||!available||running.current)return;
  running.current=true;setBusy(true);setMessage("");setReceipt(null);
  try{const r=await requestFixedBuild(kind);setReceipt(r);
   setMessage(r.status==="CANCELLED_NO_WRITE"?"Cancelled. No operation was started.":r.status==="ABSENT"?"No recorded operation. An execution requires the native owner review.":r.status==="PASS"?"Verified isolated TypeScript emission. Not a runnable bundle or production promotion.":"Recorded terminal build outcome. No automatic retry or promotion.");
  }catch{setMessage("Build unavailable or reconciliation required. Inspect the exact operation record before retrying. Do not create a new operation blindly.");}
  finally{running.current=false;setBusy(false);}
 }
 return <div className="dch-menu-actions" aria-label="Owner isolated frontend build" style={{display:"grid",gap:6,minWidth:0}}>
  <button type="button" disabled={disabled||busy} onClick={()=>void action("execute")}>Review isolated frontend build...</button>
  <button type="button" disabled={disabled||busy} onClick={()=>void action("lookup")}>Check recorded build result</button>
  {busy&&<small role="status">Validating pinned operation...</small>}
  {message&&<small role="status" style={{overflowWrap:"anywhere"}}>{message}</small>}
  {receipt&&"operationId" in receipt&&<textarea aria-label="Verified isolated build receipt summary" readOnly rows={8} style={{width:"100%",boxSizing:"border-box",minWidth:0,resize:"vertical"}} value={JSON.stringify(receipt,null,2)}/>}
 </div>;
}
