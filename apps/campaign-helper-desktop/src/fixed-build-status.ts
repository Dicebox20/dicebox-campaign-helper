/** Strict bounded native fixed-compiler lookup. The envelope PASS means read success, not build PASS. */
const OP="dicebox.development.fixed-build-status-read";
const SOURCE="native-owner-pinned-fixed-build-receipt";
const COMPILER="50d4c0aeea605618d7a1b7e9888fcdfcc8af5556072f9c0ad16ffaa304d0d81a";
const NODE="9a4eb5f1c29c6a2e93852ead46b999e284a6a5ca8bab4d4e241d587d025a52de";
const RUNNER="182a17072f4bba6c51d8aa7ba0ea0484f0d1619bef6d73b0278a63c22292ebdc";
const exact=(v:unknown,k:readonly string[]):v is Record<string,unknown>=>typeof v==="object"&&v!==null&&!Array.isArray(v)&&Object.keys(v).length===k.length&&k.every(x=>Object.prototype.hasOwnProperty.call(v,x));
const hex=(v:unknown,n=64):v is string=>typeof v==="string"&&v.length===n&&/^[a-f0-9]+$/.test(v);
const int=(v:unknown,lo:number,hi:number):v is number=>typeof v==="number"&&Number.isSafeInteger(v)&&v>=lo&&v<=hi;
const diagnosticPath=(v:unknown):v is string=>typeof v==="string"&&v.length<=180&&/^[A-Za-z0-9._/-]+$/.test(v)&&!v.split("/").some(p=>!p||p.startsWith(".")||/^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:\.|$)/i.test(p)||/(credential|private[-_]key|api[-_]?key|password|secret[-_](token|key)|access[-_]token|refresh[-_]token)/i.test(p)||/^(secrets?|profiles?)(\.|$)/i.test(p))&&/^(apps\/campaign-helper-desktop\/src\/|packages\/dicebox-(bridge|codex-adapter|compiler|core|director|scene|storage|foundry)\/src\/)/.test(v)&&/\.tsx?$/.test(v);
type BuildStatus="PASS"|"FAIL"|"START_DENIED"|"TIMED_OUT"|"LIMIT_EXCEEDED"|"PROCESS_FAILED";
type Result=Readonly<{
 operationId:string;intentSha256:string;sourceTreeSha256:string;recordSha256:string;artifactTreeSha256:string;
 nodeSha256:string;runnerSha256:string;compilerTreeSha256:string;buildStatus:BuildStatus;exitCode:number|null;durationMs:number;
 ownerApprovedRecordedOperation:true;approvalConsumed:true;sourceFiles:number|null;emittedFiles:number|null;emittedBytes:number|null;
 diagnosticCount:number;diagnostics:readonly Readonly<{code:number;category:number;path:string|null;line:number|null}>[];diagnosticsTruncated:boolean;
}>;
export type WorkspaceFixedBuildStatusReceipt=Readonly<{
 schemaVersion:"dch.fixed-build-status-read.v1";operation:typeof OP;source:typeof SOURCE;scope:"dch-frontend-typescript-emit";
 noWrite:true;noShell:true;noSend:true;noFoundryWrite:true;executionAuthorized:false;productionPromotion:false;runnableBundle:false;
}&(
 {status:"PASS";lookupStatus:"TERMINAL";reason:null;receiptVerified:true;result:Result}|
 {status:"PASS";lookupStatus:"ABSENT";reason:null;receiptVerified:false;result:null}|
 {status:"UNAVAILABLE";lookupStatus:"UNAVAILABLE";reason:"PINNED_BUILD_SCOPE_UNAVAILABLE";receiptVerified:false;result:null}|
 {status:"RECONCILIATION_REQUIRED";lookupStatus:"RECONCILIATION_REQUIRED";reason:"PINNED_OPERATION_INTEGRITY_UNVERIFIED";receiptVerified:false;result:null}
)>;
export function verifyWorkspaceFixedBuildStatusReceipt(v:unknown):WorkspaceFixedBuildStatusReceipt{
 const bad=()=>new Error("Fixed build status failed strict native provenance validation.");
 if(!exact(v,["schemaVersion","operation","source","scope","status","lookupStatus","reason","receiptVerified","result","noWrite","noShell","noSend","noFoundryWrite","executionAuthorized","productionPromotion","runnableBundle"])||
 v.schemaVersion!=="dch.fixed-build-status-read.v1"||v.operation!==OP||v.source!==SOURCE||v.scope!=="dch-frontend-typescript-emit"||
 !["noWrite","noShell","noSend","noFoundryWrite"].every(k=>v[k]===true)||!["executionAuthorized","productionPromotion","runnableBundle"].every(k=>v[k]===false))throw bad();
 if(v.lookupStatus!=="TERMINAL"){
  if(v.receiptVerified!==false||v.result!==null||!(
   (v.lookupStatus==="ABSENT"&&v.status==="PASS"&&v.reason===null)||
   (v.lookupStatus==="UNAVAILABLE"&&v.status==="UNAVAILABLE"&&v.reason==="PINNED_BUILD_SCOPE_UNAVAILABLE")||
   (v.lookupStatus==="RECONCILIATION_REQUIRED"&&v.status==="RECONCILIATION_REQUIRED"&&v.reason==="PINNED_OPERATION_INTEGRITY_UNVERIFIED")))throw bad();
  return v as WorkspaceFixedBuildStatusReceipt;
 }
 const r=v.result;
 if(v.status!=="PASS"||v.receiptVerified!==true||v.reason!==null||!exact(r,["operationId","intentSha256","sourceTreeSha256","recordSha256","artifactTreeSha256","nodeSha256","runnerSha256","compilerTreeSha256","buildStatus","exitCode","durationMs","ownerApprovedRecordedOperation","approvalConsumed","sourceFiles","emittedFiles","emittedBytes","diagnosticCount","diagnostics","diagnosticsTruncated"])||
 !hex(r.operationId,32)||!["intentSha256","sourceTreeSha256","recordSha256","artifactTreeSha256"].every(k=>hex(r[k]))||r.nodeSha256!==NODE||r.runnerSha256!==RUNNER||r.compilerTreeSha256!==COMPILER||
 r.ownerApprovedRecordedOperation!==true||r.approvalConsumed!==true||!int(r.durationMs,0,300000)||!int(r.diagnosticCount,0,128)||!Array.isArray(r.diagnostics)||r.diagnostics.length!==Math.min(16,r.diagnosticCount)||r.diagnosticsTruncated!==(r.diagnosticCount>16))throw bad();
 for(const d of r.diagnostics)if(!exact(d,["code","category","path","line"])||!int(d.code,0,Number.MAX_SAFE_INTEGER)||!int(d.category,0,3)||!((d.path===null&&d.line===null)||(diagnosticPath(d.path)&&(d.line===null||int(d.line,1,Number.MAX_SAFE_INTEGER)))))throw bad();
 if(r.buildStatus==="PASS"||r.buildStatus==="FAIL"){
  if(r.exitCode!==(r.buildStatus==="PASS"?0:2)||!int(r.sourceFiles,0,12000)||!int(r.emittedFiles,0,5000)||!int(r.emittedBytes,0,24*1024*1024)||(r.buildStatus==="PASS"&&(r.sourceFiles===0||r.emittedFiles===0||r.diagnostics.some(d=>d.category===1))))throw bad();
 }else if(r.buildStatus==="START_DENIED"||r.buildStatus==="TIMED_OUT"||r.buildStatus==="LIMIT_EXCEEDED"||r.buildStatus==="PROCESS_FAILED"){
  if(r.sourceFiles!==null||r.emittedFiles!==null||r.emittedBytes!==null||r.diagnosticCount!==0||(r.buildStatus==="PROCESS_FAILED"?(!int(r.exitCode,1,4294967295)||r.exitCode===2):r.exitCode!==null))throw bad();
 }else throw bad();
 return v as WorkspaceFixedBuildStatusReceipt;
}
export function fixedBuildCitationLabel(v:WorkspaceFixedBuildStatusReceipt):string{
 if(v.lookupStatus==="TERMINAL")return "Verified recorded frontend compiler outcome ("+v.result.buildStatus+"; no promotion)";
 if(v.lookupStatus==="ABSENT")return "Native fixed-build lookup (no recorded operation)";
 if(v.lookupStatus==="UNAVAILABLE")return "Native fixed-build lookup unavailable";
 return "Native fixed-build receipt requires reconciliation";
}
