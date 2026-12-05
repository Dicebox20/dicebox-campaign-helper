import { type ReactNode } from "react";

/** Small, safe Markdown display for DCH chat. Never injects model-supplied HTML. */
function inlineText(input:string):ReactNode[] {
  const pattern=/(\*\*([^*]+)\*\*|`([^`]+)`|\[([^\]]+)\]\((https?:\/\/[^)\s]+)\))/g;
  const parts:ReactNode[]=[];
  let at=0;
  for (const match of input.matchAll(pattern)) {
    const start=match.index??0;
    if (start>at) parts.push(input.slice(at,start));
    const key="md-"+start;
    if (match[2]!==undefined) parts.push(<strong key={key}>{match[2]}</strong>);
    else if (match[3]!==undefined) parts.push(<code key={key}>{match[3]}</code>);
    else if (match[4]!==undefined) parts.push(<a key={key} href={match[5]} target="_blank" rel="noopener noreferrer">{match[4]}</a>);
    at=start+match[0].length;
  }
  if(at<input.length) parts.push(input.slice(at));
  return parts;
}
function listItem(line:string) {
  const bullet=/^\s*(?:[-*]|\d+\.)\s+(.+)$/.exec(line);
  return bullet?.[1]??null;
}
function special(line:string) {
  return line.startsWith("```") ||
    /^#{1,4}\s+/.test(line) || listItem(line)!==null;
}
export function ChatMarkdown({content}:{content:string}) {
  const lines=content.replace(/\r\n?/g,"\n").split("\n");
  const blocks:ReactNode[]=[];
  let i=0;
  while(i<lines.length){
    const line=lines[i];
    if(!line.trim()){i++;continue;}
    if(line.startsWith("```")){
      const lang=line.slice(3).trim().replace(/[^a-z0-9+#.-]/gi,"").slice(0,24);
      i++;
      const code:string[]=[];
      while(i<lines.length && !lines[i].startsWith("```")){
        code.push(lines[i]);i++;
      }
      if(i<lines.length)i++;
      blocks.push(<pre key={"block-"+blocks.length} className="dch-chat-code" aria-label={"Code block"+(lang?" ("+lang+")":"")}>
        <code>{code.join("\n")}</code>
      </pre>);
      continue;
    }
    const heading=/^(#{1,4})\s+(.+)$/.exec(line);
    if(heading){
      blocks.push(<p key={"heading-"+blocks.length} className={"dch-chat-heading dch-chat-heading-"+heading[1].length}>{inlineText(heading[2])}</p>);
      i++;continue;
    }
    const li=listItem(line);
    if(li!==null){
      const ordered=/^\s*\d+\./.test(line);
      const content:ReactNode[]=[];
      while(i<lines.length && listItem(lines[i])!==null && /^\s*\d+\./.test(lines[i])===ordered){
        content.push(<li key={"li-"+i}>{inlineText(listItem(lines[i])??"")}</li>);i++;
      }
      blocks.push(ordered?<ol key={"list-"+blocks.length}>{content}</ol>:<ul key={"list-"+blocks.length}>{content}</ul>);
      continue;
    }
    const paragraph:string[]=[line];
    i++;
    while(i<lines.length && lines[i].trim() && !special(lines[i])){
      paragraph.push(lines[i]);i++;
    }
    blocks.push(<p key={"para-"+blocks.length}>{inlineText(paragraph.join(" "))}</p>);
  }
  return <div className="dch-message-markdown">{blocks}</div>;
}