const R=require("./pi_ref.js");
const fnv=(s)=>{let h=0xcbf29ce484222325n;for(const b of Buffer.from(s,"utf-8")){h^=BigInt(b);h=(h*0x100000001b3n)&0xffffffffffffffffn;}return "0x"+h.toString(16).padStart(16,"0");};
const lit=(s)=>{let o="\"";for(const ch of s){const c=ch.codePointAt(0);if(ch==="\"")o+="\\\"";else if(ch==="\\")o+="\\\\";else if(ch==="\n")o+="\\n";else if(ch==="\r")o+="\\r";else if(c<0x20||c>0x7e)o+="\\u{"+c.toString(16)+"}";else o+=ch;}return o+"\"";};
const B=(s)=>Buffer.from(s,"utf-8");
const chunk=(buf,n)=>{const o=[];for(let i=0;i<buf.length;i+=n)o.push(buf.subarray(i,i+n));return o;};
const SAVED={kind:"saved",path:"/tmp/pi-bash-0123456789abcdef.log"};
const FAILED={kind:"failed",error:"ENOSPC: no space left on device, write"};
const exit=(c)=>({kind:"exit",code:c});
const seq=(a,b,f)=>{const o=[];for(let i=a;i<=b;i++)o.push(f(i));return o;};
const C=[
["exit 3",[B("out\n")],SAVED,exit(3)],
["exit 0",[B("fine\n")],SAVED,exit(0)],
["no output",[],SAVED,exit(0)],
["no output, exit 1",[],SAVED,exit(1)],
["null exit code",[B("partial\n")],SAVED,{kind:"null"}],
["aborted, no output",[],SAVED,{kind:"aborted"}],
["timeout",[B("started\n")],SAVED,{kind:"timeout",secs:"0.3"}],
["timeout after shell exit",[B("tick\n"),B("boom\n")],SAVED,{kind:"timeout",secs:"1",shellExit:{exitCode:3,ms:250}}],
["timeout, 3000 lines",seq(1,3000,i=>B(`${i}\n`)),SAVED,{kind:"timeout",secs:"5"}],
["aborted, 3000 lines",seq(1,3000,i=>B(`${i}\n`)),SAVED,{kind:"aborted"}],
["4000 lines",seq(1,4000,i=>B(`line-${String(i).padStart(4,"0")}\n`)),SAVED,exit(0)],
["long last line after short line",chunk(B(`first line\n${"y".repeat(219000)}END\n`),8192),SAVED,exit(0)],
["60000 line then blank",chunk(B(`first line\n${"y".repeat(60000)}END\n\n`),8192),SAVED,exit(0)],
["219000 line then blank",chunk(B(`first line\n${"y".repeat(219000)}END\n\n`),8192),SAVED,exit(0)],
["219000 line then blank CRLF",chunk(B(`first line\r\n${"y".repeat(219000)}END\r\n\r\n`),8192),SAVED,exit(0)],
["euro split",[Buffer.from([0xe2]),Buffer.from([0x82,0xac,0x0a])],SAVED,exit(0)],
["seq 300000, file failed",chunk(B(seq(1,300000,i=>`${i}\n`).join("")),65536),FAILED,exit(0)],
["bytes limit",[B(seq(1,1000,()=>"x".repeat(100)+"\n").join(""))],SAVED,exit(0)],
["100KB single line",[B("q".repeat(102400))],SAVED,exit(0)],
["BOM",chunk(Buffer.concat([Buffer.from([0xef,0xbb,0xbf]),B("hi\n")]),1),SAVED,exit(0)],
["BOM split and invalid",[Buffer.from([0xef]),Buffer.from([0xbb]),Buffer.from([0xbf,0x61,0xff,0x0a,0xe2,0x82])],SAVED,exit(0)],
["truncated without file",seq(1,3000,i=>B(`${i}\n`)),undefined,exit(0)],
["300000 newlines",[B("\n".repeat(300000))],SAVED,exit(0)],
["long line then NBSP line",chunk(B(`${"y".repeat(300000)}\n\u00a0`),65536),SAVED,exit(0)],
["long line then NEL line",chunk(B(`${"y".repeat(300000)}\n\u0085`),65536),SAVED,exit(0)],
["long line then FEFF line",chunk(B(`${"y".repeat(300000)}\n\ufeff`),65536),SAVED,exit(0)],
["killed",[B("before-kill\n")],SAVED,exit(137)],
["negative code",[B("x")],SAVED,exit(-1)],
["multi-byte long line",[B("€".repeat(30000))],SAVED,exit(0)],
["clipped tail",chunk(B(seq(1,1500,()=>"z".repeat(99)+"\n").join("")+"w".repeat(300000)+"\nabc"),4096),SAVED,exit(0)],
["trim on line boundary",seq(1,300,()=>B("x".repeat(1023)+"\n")),SAVED,exit(0)],
["emoji tail cut",[B("😀".repeat(20000)+"\n")],SAVED,exit(0)],
["timeout shell exit rounding",[],SAVED,{kind:"timeout",secs:"2",shellExit:{exitCode:0,ms:1950}}],
["timeout shell exit whole",[B("a")],SAVED,{kind:"timeout",secs:"10",shellExit:{exitCode:1,ms:2000}}],
];
const out=[];
C.forEach(([name,chunks,file,end],i)=>{ const r=R.bashText(chunks,file,end); const short=r.text.length<=200?lit(r.text):'""';
 out.push(`    BashRow { case: ${i}, is_error: ${r.err}, bytes: ${Buffer.byteLength(r.text)}, hash: ${fnv(r.text)}, text: ${short} }, // ${name}`);
 if(r.text.length>200) console.log(i,name,lit(r.text.slice(0,60)),"...",lit(r.text.slice(-200)));
});
require("fs").writeFileSync(process.argv[2]+"/bash_rows.txt",out.join("\n")+"\n");
console.log(out.filter(l=>!l.includes('text: ""')).join("\n"));
