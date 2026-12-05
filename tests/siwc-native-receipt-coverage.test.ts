import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

// This is a structural integration guard, not live tool acceptance.
const base=resolve(process.cwd(),"apps/campaign-helper-desktop");
const rust=readFileSync(resolve(base,"src-tauri/src/siwc_app_tools.rs"),"utf8");
const front=readFileSync(resolve(base,"src/workspace-chat.ts"),"utf8");
const ui=readFileSync(resolve(base,"src/App.tsx"),"utf8");
const citationProjection=readFileSync(resolve(base,"src/workspace-chat-citations.ts"),"utf8");
const begin=rust.indexOf("pub(crate) fn append_tool_result(");
const end=rust.indexOf("if name == RELAY_TOOL",begin);
if(begin<0||end<begin)throw new Error("Native tool receipt registry anchors missing.");
// The regex requires a capture. Refuse unexpected structure instead of
// treating missing captures as valid operations or silently dropping them.
const requireOperation=(match:RegExpMatchArray):string=>{
  const operation=match[1];
  if(operation===undefined)throw new Error("Native receipt operation capture missing.");
  return operation;
};
const operations=[...rust.slice(begin,end).matchAll(/Some\("([^"]+)"\)\s*=>/g)].map(requireOperation);
const frontendDispatch=new Set([...front.matchAll(/native\.operation\s*(?:===|!==)\s*"([^"]+)"/g)].map(requireOperation));
const citations=new Set([...citationProjection.matchAll(/tool\.operation\s*===\s*"([^"]+)"/g)].map(requireOperation));
const development=operations.filter(x=>x.startsWith("dicebox.development."));
describe("Native receipt registry integration coverage",()=>{
 it("has a nonempty unique native operation registry",()=>{
   expect(operations.length).toBeGreaterThan(10);
   expect(new Set(operations).size).toBe(operations.length);
 });
 it("requires a dedicated frontend validation dispatch for every development receipt",()=>{
   expect(development.filter(x=>!frontendDispatch.has(x))).toEqual([]);
 });
 it("requires an explicit citation mapping for every development receipt",()=>{
   expect(development.filter(x=>!citations.has(x))).toEqual([]);
     expect(ui).toContain('workspaceChatCitations(receipt, sequence, request.context)');
     expect(ui).toContain('from "./workspace-chat-citations"');
 });
 it("requires exact validation and advisory citations for every Foundry status receipt",()=>{
   const foundry=operations.filter(x=>x.startsWith("dicebox.foundry."));
   expect(foundry).toHaveLength(3);
   expect(foundry.filter(x=>!frontendDispatch.has(x))).toEqual([]);
   expect(foundry.filter(x=>!citations.has(x))).toEqual([]);
 });
});