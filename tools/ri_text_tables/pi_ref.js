// Re-implementation of Pi's truncate.ts / read.ts (referenceRead) / output-accumulator.ts / bash.ts formatOutput,
// copied line for line with the TypeScript types removed, used only to produce expected values for ri_text checks.
const DEFAULT_MAX_LINES = 2000, DEFAULT_MAX_BYTES = 50 * 1024;
function splitLinesForCounting(c){ if(c.length===0) return []; const l=c.split("\n"); if(c.endsWith("\n")) l.pop(); return l; }
function isBlankLine(l){ return l.trim().length===0; }
function formatSize(b){ if(b<1024) return `${b}B`; else if(b<1024*1024) return `${(b/1024).toFixed(1)}KB`; else return `${(b/(1024*1024)).toFixed(1)}MB`; }
function truncateHead(content, o={}){ const maxLines=o.maxLines??DEFAULT_MAX_LINES, maxBytes=o.maxBytes??DEFAULT_MAX_BYTES;
 const totalBytes=Buffer.byteLength(content,"utf-8"); const lines=splitLinesForCounting(content); const totalLines=lines.length;
 if(totalLines<=maxLines&&totalBytes<=maxBytes) return {content,truncated:false,truncatedBy:null,totalLines,totalBytes,outputLines:totalLines,outputBytes:totalBytes,lastLinePartial:false,firstLineExceedsLimit:false,maxLines,maxBytes};
 const firstLineBytes=Buffer.byteLength(lines[0],"utf-8");
 if(firstLineBytes>maxBytes) return {content:"",truncated:true,truncatedBy:"bytes",totalLines,totalBytes,outputLines:0,outputBytes:0,lastLinePartial:false,firstLineExceedsLimit:true,maxLines,maxBytes};
 const out=[]; let ob=0; let by="lines";
 for(let i=0;i<lines.length&&i<maxLines;i++){ const line=lines[i]; const lb=Buffer.byteLength(line,"utf-8")+(i>0?1:0); if(ob+lb>maxBytes){by="bytes";break;} out.push(line); ob+=lb; }
 if(out.length>=maxLines&&ob<=maxBytes) by="lines";
 const oc=out.join("\n"); return {content:oc,truncated:true,truncatedBy:by,totalLines,totalBytes,outputLines:out.length,outputBytes:Buffer.byteLength(oc,"utf-8"),lastLinePartial:false,firstLineExceedsLimit:false,maxLines,maxBytes}; }
function truncateStringToBytesFromEnd(str,maxBytes){ const buf=Buffer.from(str,"utf-8"); if(buf.length<=maxBytes) return str; let start=buf.length-maxBytes; while(start<buf.length&&(buf[start]&0xc0)===0x80) start++; return buf.slice(start).toString("utf-8"); }
function truncateTail(content,o={}){ const maxLines=o.maxLines??DEFAULT_MAX_LINES, maxBytes=o.maxBytes??DEFAULT_MAX_BYTES;
 const totalBytes=Buffer.byteLength(content,"utf-8"); const lines=splitLinesForCounting(content); const totalLines=lines.length;
 if(totalLines<=maxLines&&totalBytes<=maxBytes) return {content,truncated:false,truncatedBy:null,totalLines,totalBytes,outputLines:totalLines,outputBytes:totalBytes,lastLinePartial:false,firstLineExceedsLimit:false,maxLines,maxBytes};
 const out=[]; let ob=0; let by="lines"; let llp=false;
 for(let i=lines.length-1;i>=0&&out.length<maxLines;i--){ const line=lines[i]; const lb=Buffer.byteLength(line,"utf-8")+(out.length>0?1:0);
  if(ob+lb>maxBytes){ by="bytes"; const rem=maxBytes-ob-(out.length>0?1:0);
   if(out.length===0||(!isBlankLine(line)&&out.every(isBlankLine)&&rem>0)){ const t=truncateStringToBytesFromEnd(line,rem); out.unshift(t); ob+=lb-Buffer.byteLength(line,"utf-8")+Buffer.byteLength(t,"utf-8"); llp=true; }
   break; }
  out.unshift(line); ob+=lb; }
 if(out.length>=maxLines&&ob<=maxBytes) by="lines";
 const oc=out.join("\n"); return {content:oc,truncated:true,truncatedBy:by,totalLines,totalBytes,outputLines:out.length,outputBytes:Buffer.byteLength(oc,"utf-8"),lastLinePartial:llp,firstLineExceedsLimit:false,maxLines,maxBytes}; }
// read.ts whole-file path (selectLinesFromBuffer + execute's notice building)
function readText(textContent, path, offset, limit){
 const allLines=textContent.split("\n"); const startLine=offset?Math.max(0,offset-1):0; const startLineDisplay=startLine+1;
 const endLine=limit===undefined?undefined:Math.min(startLine+limit,allLines.length);
 const truncation=truncateHead(allLines.slice(startLine,endLine).join("\n"));
 const firstLineBytes=truncation.firstLineExceedsLimit?Buffer.byteLength(allLines[startLine],"utf-8"):0;
 const totalFileLines=allLines.length;
 if(startLine>=totalFileLines) throw new Error(`Offset ${offset} is beyond end of file (${totalFileLines} lines total)`);
 const userLimitedLines=limit===undefined?undefined:Math.min(startLine+limit,totalFileLines)-startLine;
 let outputText;
 if(truncation.firstLineExceedsLimit){ const s=formatSize(firstLineBytes); outputText=`[Line ${startLineDisplay} is ${s}, exceeds ${formatSize(DEFAULT_MAX_BYTES)} limit. Use bash: sed -n '${startLineDisplay}p' ${path} | head -c ${DEFAULT_MAX_BYTES}]`; }
 else if(truncation.truncated){ const e=startLineDisplay+truncation.outputLines-1; const n=e+1; outputText=truncation.content;
  if(truncation.truncatedBy==="lines") outputText+=`\n\n[Showing lines ${startLineDisplay}-${e} of ${totalFileLines}. Use offset=${n} to continue.]`;
  else outputText+=`\n\n[Showing lines ${startLineDisplay}-${e} of ${totalFileLines} (${formatSize(DEFAULT_MAX_BYTES)} limit). Use offset=${n} to continue.]`; }
 else if(userLimitedLines!==undefined&&startLine+userLimitedLines<totalFileLines){ const r=totalFileLines-(startLine+userLimitedLines); const n=startLine+userLimitedLines+1; outputText=`${truncation.content}\n\n[${r} more lines in file. Use offset=${n} to continue.]`; }
 else outputText=truncation.content;
 return outputText; }
// output-accumulator.ts without the raw chunks and temp file
class Acc { constructor(){ this.maxLines=DEFAULT_MAX_LINES; this.maxBytes=DEFAULT_MAX_BYTES; this.maxRollingBytes=Math.max(this.maxBytes*2,1); this.decoder=new TextDecoder();
  this.tailText=""; this.tailBytes=0; this.tailStartsAtLineBoundary=true; this.totalDecodedBytes=0; this.completedLines=0; this.totalLines=0; this.currentLineBytes=0; this.hasOpenLine=false; }
 append(d){ this.appendDecodedText(this.decoder.decode(d,{stream:true})); }
 finish(){ this.appendDecodedText(this.decoder.decode()); }
 snapshot(){ const t=truncateTail(this.getRetainedText(),{maxLines:this.maxLines,maxBytes:this.maxBytes}); const truncated=this.totalLines>this.maxLines||this.totalDecodedBytes>this.maxBytes;
  const by=truncated?(t.truncatedBy??(this.totalDecodedBytes>this.maxBytes?"bytes":"lines")):null; return {...t,truncated,truncatedBy:by,totalLines:this.totalLines,totalBytes:this.totalDecodedBytes,maxLines:this.maxLines,maxBytes:this.maxBytes}; }
 getLastLineBytes(){ return this.currentLineBytes; }
 appendDecodedText(text){ if(text.length===0) return; const bytes=Buffer.byteLength(text,"utf-8"); this.totalDecodedBytes+=bytes; this.tailText+=text; this.tailBytes+=bytes; if(this.tailBytes>this.maxRollingBytes*2) this.trimTail();
  let nl=0, last=-1; for(let i=text.indexOf("\n");i!==-1;i=text.indexOf("\n",i+1)){nl++;last=i;}
  if(nl===0){ this.currentLineBytes+=bytes; this.hasOpenLine=true; } else { this.completedLines+=nl; const tail=text.slice(last+1); this.currentLineBytes=Buffer.byteLength(tail,"utf-8"); this.hasOpenLine=tail.length>0; }
  this.totalLines=this.completedLines+(this.hasOpenLine?1:0); }
 trimTail(){ const buffer=Buffer.from(this.tailText,"utf-8"); if(buffer.length<=this.maxRollingBytes){this.tailBytes=buffer.length;return;} let start=buffer.length-this.maxRollingBytes; while(start<buffer.length&&(buffer[start]&0xc0)===0x80) start++;
  this.tailStartsAtLineBoundary=start===0?this.tailStartsAtLineBoundary:buffer[start-1]===0x0a; this.tailText=buffer.subarray(start).toString("utf-8"); this.tailBytes=Buffer.byteLength(this.tailText,"utf-8"); }
 getRetainedText(){ const c=this.getSnapshotText(); return c.trim().length===0?this.tailText:c; }
 getSnapshotText(){ if(this.tailStartsAtLineBoundary) return this.tailText; const f=this.tailText.indexOf("\n"); return f===-1?this.tailText:this.tailText.slice(f+1); } }
function formatOutput(acc, snapshot, file, emptyText="(no output)"){ const truncation=snapshot; let text=snapshot.content||emptyText;
 if(truncation.truncated){ const fullOutput=file?.kind==="failed"?`Could not save the full output: ${file.error}`:`Full output: ${file?.path}`;
  const startLine=truncation.totalLines-truncation.outputLines+1; const endLine=truncation.totalLines;
  if(truncation.lastLinePartial){ const s=formatSize(acc.getLastLineBytes()); text+=`\n\n[Showing last ${formatSize(truncation.outputBytes)} of line ${startLine} (line is ${s}). ${fullOutput}]`; }
  else if(truncation.truncatedBy==="lines") text+=`\n\n[Showing lines ${startLine}-${endLine} of ${truncation.totalLines}. ${fullOutput}]`;
  else text+=`\n\n[Showing lines ${startLine}-${endLine} of ${truncation.totalLines} (${formatSize(DEFAULT_MAX_BYTES)} limit). ${fullOutput}]`; }
 return text; }
const appendStatus=(text,status)=>`${text?`${text}\n\n`:""}${status}`;
function bashText(chunks, file, end){ const acc=new Acc(); for(const c of chunks) acc.append(c); acc.finish(); const snap=acc.snapshot();
 if(end.kind==="aborted") return {text:appendStatus(formatOutput(acc,snap,file,""),"Command aborted"),err:true};
 if(end.kind==="timeout"){ let s=`Command timed out after ${end.secs} seconds`; if(end.shellExit) s+=`. The shell exited with code ${end.shellExit.exitCode} after ${Math.round(end.shellExit.ms/100)/10} seconds, but background processes it started kept writing output until the timeout.`; return {text:appendStatus(formatOutput(acc,snap,file,""),s),err:true}; }
 const t=formatOutput(acc,snap,file); if(end.kind==="null") return {text:appendStatus(t,"Command terminated without an exit code"),err:true};
 if(end.code!==0) return {text:appendStatus(t,`Command exited with code ${end.code}`),err:true}; return {text:t,err:false}; }
module.exports={formatSize,truncateHead,truncateTail,readText,bashText,Acc};
