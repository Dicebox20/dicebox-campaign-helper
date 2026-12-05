import { lstat, open } from "node:fs/promises";
import { parseArgs } from "node:util";
import { MAX_RUNTIME_TRACE_LOG_BYTES, verifyCapturedRuntimeStatusTrace } from "./runtime-status-trace";

async function main() {
  const { values } = parseArgs({ strict:true, allowPositionals:false, options:{
    log:{type:"string"},pid:{type:"string"},version:{type:"string"},"binary-sha256":{type:"string"},identifier:{type:"string"},
  }});
  if (!values.log || !values.pid || !/^[1-9][0-9]{0,9}$/.test(values.pid) ||
      !values.version || !values["binary-sha256"])
    throw new Error("Missing or invalid explicit trace input.");
  const initial = await lstat(values.log);
  if (!initial.isFile() || initial.isSymbolicLink() || !initial.size || initial.size > MAX_RUNTIME_TRACE_LOG_BYTES)
    throw new Error("Trace must be a bounded ordinary file.");
  const file = await open(values.log,"r");
  try {
    const before = await file.stat();
    if (!before.isFile() || before.dev !== initial.dev || before.ino !== initial.ino ||
        before.size !== initial.size || before.mtimeMs !== initial.mtimeMs)
      throw new Error("Trace file changed before reading.");
    const bytes = Buffer.alloc(MAX_RUNTIME_TRACE_LOG_BYTES+1);
    let length = 0;
    while (length < bytes.length) {
      const {bytesRead} = await file.read(bytes,length,bytes.length-length,length);
      if (!bytesRead) break;
      length += bytesRead;
    }
    const after = await file.stat();
    if (length !== before.size || before.size !== after.size || before.mtimeMs !== after.mtimeMs)
      throw new Error("Trace file changed during bounded read.");
    const proof = verifyCapturedRuntimeStatusTrace(bytes.subarray(0,length),{
      pid:Number(values.pid),version:values.version,binarySha256:values["binary-sha256"],...(values.identifier === undefined ? {} : {identifier:values.identifier}),
    });
    console.log(JSON.stringify(proof,null,2));
  } finally { await file.close(); }
}
// Keep argument values, local paths, log contents and native failures out of output.
try { await main(); }
catch {
  console.error(JSON.stringify({classification:"TRACE_REJECTED",liveModelVerified:false,launchAuthorized:false}));
  process.exitCode=1;
}
