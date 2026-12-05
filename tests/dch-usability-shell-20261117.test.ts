import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, it, expect } from "vitest";
import { WorkstationFrame } from "../apps/campaign-helper-desktop/src/WorkstationFrame";
const html=()=>renderToStaticMarkup(createElement(WorkstationFrame,{
 header:createElement("div",null,"Native details"),
 navigation:createElement("nav",{"aria-label":"Projects"},"Saved projects"),
 chat:createElement("div",null,"My conversation"),
 workspace:createElement("main",null,"Scene map"),
 inspector:createElement("div",null,"Selected object"),
 preview:createElement("div",null,"Draft scene"),
 technical:createElement("div",null,"Raw diagnostic receipts"),
 fileActions:createElement("button",{type:"button"},"Open project"),
 editActions:createElement("button",{type:"button"},"Undo"),
 conversationSettings:createElement("select",{"aria-label":"AI connection"},
   createElement("option",{value:"chatgpt-subscription"},"ChatGPT account")),
 account:createElement("div",null,"Secure account management"),
}));
describe("DCH novice-friendly desktop structure",()=>{
 it("places File, Edit, View, Help immediately after the logo on the top LEFT",()=>{
  const s=html(), brand=s.indexOf('class="dch-brand"'), menu=s.indexOf('aria-label="Application menu"');
  const banner=s.indexOf('id="dch-debug-sandbox-banner"');
  expect(brand).toBeGreaterThan(-1);
  expect(menu).toBeGreaterThan(brand);
  expect(banner).toBeGreaterThan(menu);
  expect(s.indexOf("<summary>File</summary>")).toBeLessThan(s.indexOf("<summary>Edit</summary>"));
  expect(s.indexOf("<summary>Edit</summary>")).toBeLessThan(s.indexOf("<summary>View</summary>"));
  expect(s.indexOf("<summary>View</summary>")).toBeLessThan(s.indexOf("<summary>Help</summary>"));
 });
 it("keeps the everyday profile menu small and does not expose the account form until expanded",()=>{
  const s=html();
  expect(s).toContain('data-position="bottom-left"');
  expect(s).toContain('class="dch-profile-avatar"');
  expect(s).toContain("My account");
  expect(s).toContain("<summary>Manage ChatGPT account</summary>");
  expect(s).toContain("Secure account management");
  expect(s).toContain("Chat preferences");
  expect(s).not.toContain("Connected to ChatGPT");
 });
 it("routes chat preferences and workspace layout to separate settings windows",()=>{
  const s=html();
  expect(s).toContain("Chat preferences");
  expect(s).toContain("Layout settings");
  expect(s).toContain("Reset panel widths");
  expect(s).toContain("Developer tools");
  expect(s).toContain("Diagnostic logs");
  expect(s).toContain("Getting started");
  expect(s).toContain("About DiceBox");
 });
 it("keeps technical information in the explicitly collapsed Advanced section",()=>{
  const s=html();
  expect(s).toContain("Developer tools");
  expect(s).not.toContain("Native details");
  const chatStart=s.indexOf('aria-label="DiceBox Chat conversation"');
  const workspaceStart=s.indexOf('class="workstation-center"');
  const chatColumn=s.slice(chatStart,workspaceStart);
  expect(chatColumn).toContain("My conversation");
  expect(chatColumn).not.toContain("Raw diagnostic receipts");
 });
});