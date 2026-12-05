import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";

/** The only Library document backed by a fixed read-only local file.
 * Never parse stored Markdown as HTML or run content as code. */
export function ChatContinuityLibrary({ nativeAvailable }: { nativeAvailable: boolean }) {
  const [open,setOpen]=useState(false);
  const [loading,setLoading]=useState(false);
  const [content,setContent]=useState("");
  const [problem,setProblem]=useState("");
  async function showDocument(){
    setOpen(true);setLoading(true);setProblem("");setContent("");
    if(!nativeAvailable){
      setProblem("Chat Continuity is available inside the installed DCH desktop app.");
      setLoading(false);return;
    }
    try{
      const data=await invoke<string>("dch_read_chat_continuity");
      if(!data || data.length>262144)throw new Error("Invalid document size");
      setContent(data);
    }catch{
      setProblem("The Chat Continuity Library document is unavailable. The existing project continuity ledger is unchanged.");
    }finally{setLoading(false)}
  }
  return <>
    <button className="dch-library-link dch-library-link--continuity" type="button"
      title="Read the verified chat continuity document" onClick={()=>void showDocument()}>
      <span aria-hidden="true">◦</span> Chat Continuity
    </button>
    {open && <div className="dch-continuity-backdrop" role="presentation">
      <section role="dialog" aria-modal="true" aria-label="Chat Continuity Library document"
        className="dch-continuity-modal" onKeyDown={e=>{if(e.key==="Escape")setOpen(false)}}>
        <header className="dch-continuity-modal-header">
          <div><h2>Chat Continuity</h2><p>Read-only · updated at each verified work turn</p></div>
          <div><button type="button" disabled={loading}
            onClick={()=>void showDocument()}>Refresh</button>
          <button type="button" onClick={()=>setOpen(false)}>Close</button></div>
        </header>
        {loading && <p role="status">Reading local continuity document…</p>}
        {problem && <p role="alert">{problem}</p>}
        {content && <pre className="dch-continuity-document">{content}</pre>}
      </section>
    </div>}
  </>;
}