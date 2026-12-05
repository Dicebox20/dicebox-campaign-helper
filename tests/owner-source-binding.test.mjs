import test from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, mkdirSync, writeFileSync, rmSync, realpathSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { resolveOwnerSourceBinding } from "../tools/owner-source-binding.mjs";
function fixture(fn) {
  const d=mkdtempSync(join(tmpdir(),"dch-owner-binding-"));
  const root=join(d,"canonical"), build=join(d,"isolated"), identity=join(d,"DCH-CURRENT-PRODUCT-IDENTITY.json");
  const git=(...args)=>execFileSync("git",["-C",root,...args],{encoding:"utf8",stdio:["ignore","pipe","pipe"]}).trim();
  try {
    mkdirSync(root);mkdirSync(build);
    git("init","-b","canonical");writeFileSync(join(root,"fixture.txt"),"synthetic\n");
    git("add","fixture.txt");git("-c","user.name=Fixture","-c","user.email=fixture@local.invalid","commit","--no-gpg-sign","-m","fixture");
    const revision=git("rev-parse","HEAD"),tree=git("rev-parse","HEAD^{tree}");
    const data={canonicalDevelopment:{checkout:root,currentHead:revision,currentTree:tree,branch:"canonical"}};
    const save=()=>writeFileSync(identity,JSON.stringify(data));
    save();fn({root,build,identity,revision,tree,data,save,git});
  } finally { rmSync(d,{recursive:true,force:true}); }
}
test("explicit owner identity resolves only the clean disjoint pinned checkout",()=>fixture(f=>{
  const x=resolveOwnerSourceBinding(f.identity,f.build,f.revision,f.tree);
  assert.equal(x.root,realpathSync.native(f.root));assert.equal(x.revision,f.revision);
  assert.match(x.identitySha256,/^[0-9a-f]{64}$/);
  assert.equal(x.branch,"canonical");
}));
test("rejects stale record, dirty canonical, and same checkout",()=>fixture(f=>{
  f.data.canonicalDevelopment.currentHead="0".repeat(40);f.save();
  assert.throws(()=>resolveOwnerSourceBinding(f.identity,f.build,f.revision,f.tree),/exact build source/);
  f.data.canonicalDevelopment.currentHead=f.revision;f.save();
  assert.throws(()=>resolveOwnerSourceBinding(f.identity,f.root,f.revision,f.tree),/disjoint/);
  writeFileSync(join(f.root,"fixture.txt"),"changed\n");
  assert.throws(()=>resolveOwnerSourceBinding(f.identity,f.build,f.revision,f.tree),/differs/);
}));
test("rejects a remote and a foreign branch",()=>fixture(f=>{
  f.data.canonicalDevelopment.branch="foreign";f.save();
  assert.throws(()=>resolveOwnerSourceBinding(f.identity,f.build,f.revision,f.tree),/differs/);
  f.data.canonicalDevelopment.branch="canonical";f.save();
  f.git("remote","add","origin","https://example.invalid/not-used.git");
  assert.throws(()=>resolveOwnerSourceBinding(f.identity,f.build,f.revision,f.tree),/remote/);
}));

test("private binding rejects packed refs and unsupported branch layouts",()=>fixture(f=>{
  f.git("pack-refs","--all");
  assert.throws(()=>resolveOwnerSourceBinding(f.identity,f.build,f.revision,f.tree));
  f.git("checkout","-b","feature/branch");
  f.data.canonicalDevelopment.branch="feature/branch";f.save();
  assert.throws(()=>resolveOwnerSourceBinding(f.identity,f.build,f.revision,f.tree),/simple branch/);
}));
