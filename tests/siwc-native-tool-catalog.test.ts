import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { ChatToolsSetup } from "../apps/campaign-helper-desktop/src/DchSetupTools";
import { DCH_READ_ONLY_TOOLS, DCH_FOUNDRY_STATUS_TOOLS, DCH_OWNER_ENROLLED_STATUS_TOOLS, expectedNativeStatusOperation, requireRequestedNativeStatus } from "../apps/campaign-helper-desktop/src/workspace-native-tool-catalog";

const all = [...DCH_READ_ONLY_TOOLS,...DCH_FOUNDRY_STATUS_TOOLS,...DCH_OWNER_ENROLLED_STATUS_TOOLS];
const src = resolve(process.cwd(),"apps/campaign-helper-desktop/src-tauri/src");
const native = readFileSync(resolve(src,"siwc_app_tools.rs"),"utf8");
const fixed = ["siwc_bridge_local_status.rs","siwc_bridge_project_context.rs","siwc_fixed_build_status.rs"]
  .map(p=>readFileSync(resolve(src,p),"utf8")).join("\n");

describe("source-aligned native status catalog", () => {
  it("lists exactly twelve distinct implemented status operations and commands", () => {
    expect(all).toHaveLength(12);
    expect(new Set(all.map(t=>t.name)).size).toBe(12);
    expect(new Set(all.map(t=>t.operation)).size).toBe(12);
    for (const tool of all) {
      expect(native).toContain('Some("'+tool.operation+'")');
      expect(native+fixed).toContain('"'+tool.name.split(".").at(-1)+'"');
      expect(expectedNativeStatusOperation("Call "+tool.name)).toBe(tool.operation);
    }
  });
  it.each(["tools check","tool check","check tools","check available tools","what tools are available",
    "what tools do you have","which tools are available","do you have access to dch tools","check dch tool availability"])(
    "requires runtime proof for the native probe phrase %s",
    phrase => expect(expectedNativeStatusOperation(phrase.toUpperCase()+"?")).toBe(DCH_READ_ONLY_TOOLS[0].operation));
  it("does not treat inspection prefixes, embedded commands or unknown names as single probes", () => {
    for (const prompt of ["DCH development inspection: Call dch.runtime_status",
      "DCH development proposal: Call dch.runtime_status","explain Call dch.runtime_status",
      "Call dch.runtime_status_fake","Call dch_foundry.dbx_foundry_bridge_status_fake"])
      expect(expectedNativeStatusOperation(prompt)).toBeNull();
  });
  it("rejects an inspection sequence substituted for an exact single runtime probe", () => {
    const receipt={operation:DCH_READ_ONLY_TOOLS[0].operation};
    expect(()=>requireRequestedNativeStatus("Call dch.runtime_status",{toolsUsed:true,toolReceipt:receipt,toolReceipts:[receipt]})).toThrow();
  });
  it("renders all probe names without claiming installed/live readiness in the offline UI", () => {
    const html=renderToStaticMarkup(createElement(ChatToolsSetup,{
      nativeAvailable:false,persistenceReady:false,provider:"offline",connectionProof:"unverified",
      accountRevision:0,selfDevToolsEnabled:false,
    }));
    for(const tool of all) expect(html).toContain(tool.name);
    expect(html).toContain("not live availability evidence");
    expect(html).toContain("not verify the Foundry peer");
    expect(html).toContain("Not verified in this session");
    expect(html).toContain("Not enabled in this session");
  });
});
