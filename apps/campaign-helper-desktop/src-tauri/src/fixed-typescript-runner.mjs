// Fixed DCH frontend compiler adapter. Not a package script or runnable bundle.
import fs from "node:fs";
import path from "node:path";
import {createRequire} from "node:module";
const [inputArg,outArg,...rest]=process.argv.slice(2);
const cap=24*1024*1024, maxFiles=5000;
let wrote=0,count=0;
const require=createRequire(import.meta.url);
const normal=p=>{const s=fs.lstatSync(p);if(s.isSymbolicLink())throw Error("link");return s;};
const root=fs.realpathSync(inputArg),out=fs.realpathSync(outArg);
const inside=(base,p)=>{const x=path.resolve(p),r=path.relative(base,x);return !r.startsWith(".."+path.sep)&&r!==".."&&!path.isAbsolute(r)?x:null;};
const safe=(base,p)=>{
 const x=inside(base,p);if(!x)throw Error("boundary");
 let q=base;for(const segment of path.relative(base,x).split(path.sep).filter(Boolean)){q=path.join(q,segment);normal(q);}
 const real=fs.realpathSync(x);if(!inside(base,real))throw Error("link boundary");return real;
};
const fileExists=p=>{try{return normal(safe(root,p)).isFile();}catch{return false;}};
const directoryExists=p=>{try{return normal(safe(root,p)).isDirectory();}catch{return false;}};
const readFile=p=>{try{const f=safe(root,p);if(!normal(f).isFile()||fs.statSync(f).size>32*1024*1024)return undefined;return fs.readFileSync(f,"utf8");}catch{return undefined;}};
const getDirectories=p=>{try{return fs.readdirSync(safe(root,p),{withFileTypes:true}).filter(e=>e.isDirectory()&&!e.isSymbolicLink()).map(e=>e.name);}catch{return [];}};
const rel=p=>{const x=inside(root,p);return x?path.relative(root,x).split(path.sep).join("/"):null;};
function write(p,text){
 const x=inside(out,p);if(!x||!/\.jsx?$/.test(x)||!path.relative(out,x).length)throw Error("output boundary");
 const b=Buffer.from(text,"utf8");if(++count>maxFiles||(wrote+=b.length)>cap)throw Error("output cap");
 fs.mkdirSync(path.dirname(x),{recursive:true});safe(out,path.dirname(x));
 fs.writeFileSync(x,b,{flag:"wx"});
}
function finish(status,diagnostics,sourceFiles){
 const v={schemaVersion:"dch.fixed-typescript-result.v1",status,sourceFiles,emittedFiles:count,emittedBytes:wrote,diagnostics};
 fs.writeFileSync(path.join(out,"result.json"),JSON.stringify(v),{flag:"wx"});process.exitCode=status==="PASS"?0:2;
}
try{
 if(rest.length||!normal(root).isDirectory()||!normal(out).isDirectory()||inside(root,out)||inside(out,root)||fs.readdirSync(out).length)throw Error("arguments");
 const compiler=safe(root,path.join(root,"apps/campaign-helper-desktop/node_modules/typescript/lib/typescript.js"));
 const ts=require(compiler);
 const configPath=safe(root,path.join(root,"apps/campaign-helper-desktop/tsconfig.json"));
 const app=path.dirname(configPath);
 const raw=ts.parseConfigFileTextToJson(configPath,readFile(configPath));
 if(raw.error||!raw.config||Object.keys(raw.config).some(k=>!["compilerOptions","include"].includes(k))||JSON.stringify(raw.config.include)!=='["src"]')throw Error("config");
 const opts=raw.config.compilerOptions;
 if(!opts||Object.keys(opts).some(k=>!["target","useDefineForClassFields","lib","allowJs","skipLibCheck","esModuleInterop","allowSyntheticDefaultImports","strict","forceConsistentCasingInFileNames","module","moduleResolution","resolveJsonModule","isolatedModules","noEmit","jsx","types"].includes(k)))throw Error("config options");
 const sourceNames=[];
 function walk(dir){for(const e of fs.readdirSync(safe(root,dir),{withFileTypes:true})){const q=path.join(dir,e.name);if(e.isDirectory())walk(q);else if(e.isFile()&&/\.tsx?$/.test(e.name)){sourceNames.push(q);if(sourceNames.length>maxFiles)throw Error("source cap");}else if(e.isSymbolicLink())throw Error("link");}}
 walk(path.join(app,"src"));sourceNames.sort();
 if(!sourceNames.length)throw Error("empty source");
 const converted=ts.convertCompilerOptionsFromJson(opts,app,configPath);
 if(converted.errors.length)throw Error("compiler options");
 const paths=Object.fromEntries(["bridge","codex-adapter","compiler","core","director","scene","storage"].map(k=>["@dicebox/"+k,[path.join(root,"packages","dicebox-"+k,"src","index.ts")]]));
 const options={...converted.options,noEmit:false,noEmitOnError:true,outDir:out,rootDir:root,baseUrl:root,paths,incremental:false,declaration:false,sourceMap:false,inlineSourceMap:false};
 const host=ts.createCompilerHost(options);
 host.getCurrentDirectory=()=>root;host.fileExists=fileExists;host.readFile=readFile;host.directoryExists=directoryExists;host.getDirectories=getDirectories;
 host.realpath=p=>{try{return safe(root,p);}catch{return p;}};
 host.getSourceFile=(p,lang)=>{const text=readFile(p);return text===undefined?undefined:ts.createSourceFile(p,text,lang);};
 host.writeFile=(p,text)=>write(p,text);
 const program=ts.createProgram(sourceNames,options,host);
 const diag=ts.getPreEmitDiagnostics(program);
 const codes=ds=>ds.slice(0,128).map(d=>({code:d.code,category:d.category,path:d.file?rel(d.file.fileName):null,line:d.file&&d.start!==undefined?d.file.getLineAndCharacterOfPosition(d.start).line+1:null}));
 if(diag.some(d=>d.category===ts.DiagnosticCategory.Error)){finish("FAIL",codes(diag),program.getSourceFiles().length);}
 else {const e=program.emit();if(e.emitSkipped||e.diagnostics.some(d=>d.category===ts.DiagnosticCategory.Error))finish("FAIL",codes(e.diagnostics),program.getSourceFiles().length);else finish("PASS",codes(diag),program.getSourceFiles().length);}
}catch{try{finish("FAIL",[],0);}catch{process.exitCode=3;}}
