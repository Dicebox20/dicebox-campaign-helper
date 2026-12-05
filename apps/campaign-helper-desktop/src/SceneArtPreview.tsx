import { useEffect, useId, useMemo, useState } from "react";
import { validateSceneDocument, type SceneDocument, type SceneEntity } from "@dicebox/scene";
import { readVerifiedSceneBackground, type ProjectLoadResponse, type VerifiedSceneBackgroundRequest, type VerifiedSceneBackgroundReceipt } from "./project-store";

/** Fixed local art, not Foundry output or an imported project asset. */
export const BUNDLED_SCENE_ART = Object.freeze({
  floor: "/scene-art/stone-floor.svg",
  wall: "/scene-art/stone-wall.svg",
  door: "/scene-art/wood-door.svg",
  apparatus: "/scene-art/arcane-dais.svg",
} as const);
export type LocalArtPlan = Readonly<{
  status: "illustrative" | "requires-saved-asset-loader" | "invalid";
  message: string; rooms: readonly SceneEntity[];
  regions: readonly SceneEntity[]; doors: readonly SceneEntity[];
  apparatus: readonly SceneEntity[];
}>;
export function planLocalSceneArt(document: SceneDocument): LocalArtPlan {
  const groups = {
    rooms: document.entities.filter(e => e.kind === "room"),
    regions: document.entities.filter(e => e.kind === "region"),
    doors: document.entities.filter(e => e.kind === "door"),
    apparatus: document.entities.filter(e => e.kind === "apparatus"),
  };
  // Keep local preview work bounded independently of Foundry and project storage.
  if (document.width > 8192 || document.height > 8192 || document.entities.length > 500) return {
    ...groups, status: "invalid",
    message: "This scene exceeds the local preview size limit; scene data is preserved.",
  };  if (validateSceneDocument(document).length) return {
    ...groups, status: "invalid",
    message: "Fix the scene validation errors before rendering.",
  };
  if (document.background.assetId) return {
    ...groups, status: "requires-saved-asset-loader",
    message: "An imported background is registered. Its verified image loader is not yet connected.",
  };
  return {...groups,status:"illustrative",
    message:"Illustrative scene using the built-in art pack. Not final Foundry output."};
}
export type SavedSceneArtSource = Readonly<{
  projectId: string | null;
  activeSceneId: string;
  projectDirty: boolean;
  projectReceipt: ProjectLoadResponse["receipt"] | null;
}>;

export function exactSavedBackgroundRequest(
  document: SceneDocument,
  source: SavedSceneArtSource | undefined,
): VerifiedSceneBackgroundRequest | null {
  const receipt=source?.projectReceipt;
  if(validateSceneDocument(document).length!==0 || document.width>8192 || document.height>8192 ||
    document.entities.length>500 ||
    !source?.projectId || source.activeSceneId!==document.id ||
    source.projectDirty || !document.background.assetId || !receipt ||
    receipt.status!=="PASS" || receipt.noFoundryWrite!==true ||
    receipt.projectId!==source.projectId || receipt.migrationStatus!=="current" ||
    receipt.recoveredFrom!==null || !Number.isSafeInteger(receipt.generation) ||
    !/^[0-9a-f]{64}$/.test(receipt.contentSha256) ||
    !receipt.scenes.some(scene=>scene.sceneId===document.id)) return null;
  return {
    projectId:source.projectId,
    sceneId:document.id,
    assetId:document.background.assetId,
    expectedGeneration:receipt.generation,
    expectedContentSha256:receipt.contentSha256,
  };
}

export function verifiedImageBytes(
  receipt:VerifiedSceneBackgroundReceipt, request:VerifiedSceneBackgroundRequest,
): Uint8Array {
  if(receipt.operation!=="dicebox.scene.background.read-verified"||
    receipt.status!=="PASS"||receipt.noWrite!==true||receipt.noFoundryWrite!==true||
    receipt.projectId!==request.projectId||receipt.sceneId!==request.sceneId||
    receipt.assetId!==request.assetId||receipt.generation!==request.expectedGeneration||
    receipt.contentSha256!==request.expectedContentSha256||
    !/^[0-9a-f]{64}$/.test(receipt.assetSha256)||
    !["image/png","image/webp"].includes(receipt.mediaType)||
    !Number.isInteger(receipt.byteLength)||receipt.byteLength<=0||
    receipt.byteLength>8*1024*1024 ||
    !Array.isArray(receipt.bytes) || receipt.bytes.length!==receipt.byteLength ||
    receipt.bytes.some(byte=>!Number.isInteger(byte)||byte<0||byte>255)) {
    throw new Error("The saved background response does not match this scene.");
  }
  return Uint8Array.from(receipt.bytes);
}

/** Read image dimensions from PNG/WebP headers before decoding browser textures. */
export function preflightImageDimensions(
  bytes:Uint8Array,mediaType:"image/png"|"image/webp",
): Readonly<{width:number;height:number}> {
  let width=0,height=0;
  if(mediaType==="image/png"){
    if(bytes.length<24 || ![137,80,78,71,13,10,26,10].every((v,i)=>bytes[i]===v) ||
      bytes[12]!==73||bytes[13]!==72||bytes[14]!==68||bytes[15]!==82)
      throw new Error("Saved PNG header invalid.");
    const view=new DataView(bytes.buffer,bytes.byteOffset,bytes.byteLength);
    width=view.getUint32(16);height=view.getUint32(20);
  }else{
    if(bytes.length<25 || bytes[0]!==82||bytes[1]!==73||bytes[2]!==70||bytes[3]!==70||
      bytes[8]!==87||bytes[9]!==69||bytes[10]!==66||bytes[11]!==80)
      throw new Error("Invalid WebP header.");
    const format=String.fromCharCode(bytes[12],bytes[13],bytes[14],bytes[15]);
    if(format==="VP8X" && bytes.length>=30){
      width=1+bytes[24]+(bytes[25]<<8)+(bytes[26]<<16);
      height=1+bytes[27]+(bytes[28]<<8)+(bytes[29]<<16);
    }else if(format==="VP8L"&&bytes.length>=25&&bytes[20]===47){
      width=1+bytes[21]+((bytes[22]&63)<<8);
      height=1+((bytes[22]>>6)&3)+(bytes[23]<<2)+((bytes[24]&15)<<10);
    }else if(format==="VP8 "&&bytes.length>=30&&
      bytes[23]===157&&bytes[24]===1&&bytes[25]===42){
      width=((bytes[26]|(bytes[27]<<8))&0x3fff);
      height=((bytes[28]|(bytes[29]<<8))&0x3fff);
    }else throw new Error("Unsupported WebP header.");
  }
  if(!width||!height||width>8192||height>8192||width*height>32_000_000)
    throw new Error("Saved background dimensions exceed the preview limit.");
  return {width,height};
}
function imageDigestHex(bytes:Uint8Array):Promise<string>{
  // Independently check the serialized native image bytes before exposing a Blob URL.
  const owned=new Uint8Array(bytes.byteLength);
  owned.set(bytes);
  return crypto.subtle.digest("SHA-256",owned.buffer).then(value=>
    [...new Uint8Array(value)].map(n=>n.toString(16).padStart(2,"0")).join(""));
}
const shape=(e:SceneEntity)=>({x:e.x,y:e.y,width:e.width,height:e.height});
function loadBundledArt():Promise<boolean>{
  return Promise.all(Object.values(BUNDLED_SCENE_ART).map(src => new Promise<boolean>(resolve=>{
    const img=new Image();
    img.onload=()=>resolve(img.naturalWidth>0 && img.naturalHeight>0);
    img.onerror=()=>resolve(false);
    img.src=src;
  }))).then(values=>values.every(Boolean));
}
export function SceneArtPreview({document,source}:{readonly document:SceneDocument;readonly source?:SavedSceneArtSource}) {
  const plan=useMemo(()=>planLocalSceneArt(document),[document]);
  const id=useId().replace(/[^a-z0-9]/gi,"");
  const request=useMemo(()=>exactSavedBackgroundRequest(document,source),[
    document.id,document.background.assetId,source?.projectId,source?.activeSceneId,
    source?.projectDirty,source?.projectReceipt,
  ]);
  const requestKey=request?[
    request.projectId,request.sceneId,request.assetId,
    request.expectedGeneration,request.expectedContentSha256,
  ].join("|"):null;
  const [verifiedImage,setVerifiedImage]=useState<null|{key:string;url:string}>(null);
  const [savedImageError,setSavedImageError]=useState<null|{key:string;message:string}>(null);
  useEffect(()=>{
    if(!request || !requestKey){setVerifiedImage(null);setSavedImageError(null);return;}
    let cancelled=false;
    let objectUrl:string|null=null;
    setVerifiedImage(null);
    setSavedImageError(null);
    void (async()=>{
      const receipt=await readVerifiedSceneBackground(request);
      const bytes=verifiedImageBytes(receipt,request);
      const dimensions=preflightImageDimensions(bytes,receipt.mediaType);
      const digest=await imageDigestHex(bytes);
      if(digest!==receipt.assetSha256)throw new Error("The received image failed its final SHA-256 check.");
      // Native approval and content hashes precede every browser-facing URL.
      objectUrl=URL.createObjectURL(new Blob([new Uint8Array(bytes)],{type:receipt.mediaType}));
      const img=new Image();
      img.src=objectUrl;
      await img.decode();
      if(img.naturalWidth!==dimensions.width || img.naturalHeight!==dimensions.height){
        throw new Error("The approved image exceeds local preview dimensions.");
      }
      if(cancelled) {
        if(objectUrl){URL.revokeObjectURL(objectUrl);objectUrl=null;}
        return;
      }
      setVerifiedImage({key:requestKey,url:objectUrl});
    })().catch(error=>{
      if(!cancelled)setSavedImageError({key:requestKey,message: String(error instanceof Error?error.message:"Saved background unavailable").slice(0,170)});
      if(objectUrl){URL.revokeObjectURL(objectUrl);objectUrl=null;}
    });
    return ()=>{
      cancelled=true;
      if(objectUrl)URL.revokeObjectURL(objectUrl);
    };
  },[requestKey]);
  const approvedUrl=verifiedImage?.key===requestKey?verifiedImage.url:null;
  const approvedError=savedImageError?.key===requestKey?savedImageError.message:null;
  const [artState,setArtState]=useState<"loading"|"ready"|"failed">("loading");
  useEffect(()=>{
    if(plan.status!=="illustrative")return;
    let active=true;
    setArtState("loading");
    void loadBundledArt().then(ready=>{if(active)setArtState(ready?"ready":"failed");});
    return ()=>{active=false;};
  },[plan.status]);
  const floor=id+"floor",wall=id+"wall",door=id+"door",light=id+"light",shade=id+"shade";
  const ready=plan.status==="illustrative" && artState==="ready";
  const mode=approvedUrl?"verified-saved-background":plan.status;
  return <div className="dch-art-preview" data-art-mode={mode}
    data-art-state={approvedUrl?"ready":artState}
    aria-label="Illustrative local preview, not the live Foundry scene">
    {plan.status==="illustrative" && <svg className="dch-art-preview-svg"
      viewBox={"0 0 "+document.width+" "+document.height}
      preserveAspectRatio="xMidYMid meet" role="img"
      aria-label="Textured overhead illustration of the active scene">
      <defs>
        <pattern id={floor} width="160" height="160" patternUnits="userSpaceOnUse">
          <image href={BUNDLED_SCENE_ART.floor} width="160" height="160"/>
        </pattern>
        <pattern id={wall} width="128" height="64" patternUnits="userSpaceOnUse">
          <image href={BUNDLED_SCENE_ART.wall} width="128" height="64"/>
        </pattern>
        <pattern id={door} width="160" height="64" patternUnits="userSpaceOnUse">
          <image href={BUNDLED_SCENE_ART.door} width="160" height="64"/>
        </pattern>
        <radialGradient id={light}>
          <stop offset="0" stopColor="#8ac6ff" stopOpacity=".34"/>
          <stop offset="1" stopColor="#8ac6ff" stopOpacity="0"/>
        </radialGradient>
        <radialGradient id={shade}>
          <stop offset=".48" stopColor="#080d16" stopOpacity="0"/>
          <stop offset="1" stopColor="#050911" stopOpacity=".65"/>
        </radialGradient>
      </defs>
      <rect width={document.width} height={document.height} fill="#0c1724"/>
      {plan.rooms.map(e=><g key={e.id}>
        <rect x={e.x+14} y={e.y+15} width={e.width} height={e.height}
          fill="#000" opacity=".55"/>
        <rect {...shape(e)} fill={"url(#"+floor+")"}/>
        <rect {...shape(e)} fill="none" stroke="#0b121c" strokeWidth="48"/>
        <rect {...shape(e)} fill="none" stroke={"url(#"+wall+")"} strokeWidth="33"/>
        {e.width>60&&e.height>60&&<rect x={e.x+26} y={e.y+26}
          width={e.width-52} height={e.height-52} fill="none"
          stroke="#c3cdd1" strokeOpacity=".25" strokeWidth="4"/>}
      </g>)}
      {plan.regions.map(e=><g key={e.id}>
        <ellipse cx={e.x+e.width/2} cy={e.y+e.height/2}
          rx={e.width*.68} ry={e.height*.75}
          fill={"url(#"+light+")"} opacity=".7"/>
        <rect {...shape(e)} fill="#5b8dbf" fillOpacity=".04"
          stroke="#b4c9e3" strokeOpacity=".1" strokeWidth="3"/>
      </g>)}
      {plan.apparatus.map(e=><g key={e.id}>
        <ellipse cx={e.x+e.width/2} cy={e.y+e.height/2}
          rx={e.width*.65} ry={e.height*.67} fill="#7861ca" opacity=".24"/>
        <rect x={e.x+e.width*.1} y={e.y+e.height*.04}
          width={e.width*.8} height={e.height*.92}
          fill="#172234" stroke="#8a939f" strokeWidth="9" rx="12"/>
        <image href={BUNDLED_SCENE_ART.apparatus}
          x={e.x+e.width*.16} y={e.y+e.height*.04}
          width={e.width*.68} height={e.height*.92}
          preserveAspectRatio="xMidYMid meet"/>
      </g>)}
      {plan.doors.map(e=><g key={e.id}>
        <rect x={e.x-5} y={e.y-5} width={e.width+10} height={e.height+10}
          fill="#161e2a" stroke="#a4b0bc" strokeWidth="7"/>
        <rect {...shape(e)} fill={"url(#"+door+")"}/>
      </g>)}
      <rect width={document.width} height={document.height} fill={"url(#"+shade+")"}/>
    </svg>}
    {approvedUrl && <svg className="dch-art-preview-svg"
      viewBox={"0 0 "+document.width+" "+document.height}
      preserveAspectRatio="xMidYMid meet" role="img"
      aria-label="Hash-verified approved saved scene background">
      <image href={approvedUrl} width={document.width} height={document.height}
        preserveAspectRatio="xMidYMid meet"/>
    </svg>}    {plan.status!=="illustrative" && !approvedUrl && <div className="dch-art-preview-unavailable" role="status">
      <strong>{plan.status==="invalid"?"Scene needs attention":"Saved artwork not rendered"}</strong>
      <p>{approvedError ?? (request?"Verifying the saved background image…":plan.message)}</p>
    </div>}
    {plan.status==="illustrative" && !ready && <div className="dch-art-preview-loading" role="status">
      {artState==="failed"?"Scene art could not be loaded.":"Loading built-in scene art…"}
    </div>}
    <div className="dch-art-preview-caption"><strong>{approvedUrl?"Verified saved artwork":ready?"Illustrative render":"Scene preview"}</strong>
      <span>{approvedUrl?"Approved image · not Foundry": "Built-in artwork · not live Foundry"}</span></div>
  </div>;
}