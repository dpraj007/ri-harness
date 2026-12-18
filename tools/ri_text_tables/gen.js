const R=require("./pi_ref.js");
const fnv=(s)=>{let h=0xcbf29ce484222325n;for(const b of Buffer.from(s,"utf-8")){h^=BigInt(b);h=(h*0x100000001b3n)&0xffffffffffffffffn;}return "0x"+h.toString(16).padStart(16,"0");};
const lit=(s)=>JSON.stringify(s).replace(/\\u([0-9a-fA-F]{4})/g,(m,h)=>`\\u{${h}}`);
const lines=(n,f)=>Array.from({length:n},(_,i)=>f(i)).join("\n");
const FIFTY=`${lines(512,()=>"y".repeat(99))}y`;
const invalid=Buffer.concat([Buffer.from("aé€😀\n😀b\u{10348}\n","utf-8"),Buffer.from([0x61,0xc3,0x0a,0xe2,0x82,0x0a,0xff,0xfe,0x80,0xf0,0x9f,0x98,0x0a,0xed,0xa0,0x80])]).toString("utf-8");
const CASES=[
["empty",""],["no trailing newline","alpha\nbeta\ngamma"],["trailing newline","alpha\nbeta\n"],["CRLF","alpha\r\nbeta\r\n\r\ngamma\r\n"],
["multi-byte and BOM","\uFEFFé€😀\nñ\u{10348}字\n😀😀😀"],["2001 lines",lines(2001,i=>`line ${i}`)],
["2001 lines, empty line, more",`${lines(2001,i=>`line ${i}`)}\n\nmore`],["first line over 50KB",`${"é".repeat(25601)}\nsecond`],
["line over 50KB after short lines",`a\nb\n${"z".repeat(60*1024)}\nc`],["exactly 50KB and trailing newline",`${FIFTY}\n`],
["exactly 50KB, empty line, more",`${FIFTY}\n\nmore`],["multi-byte over 50KB",lines(700,i=>`${i} ${"€😀".repeat(13)}`)],
["invalid UTF-8 decoded",invalid],["one two three four","one\ntwo\nthree\nfour"],["only newlines","\n\n\n"],
["2500 lines",lines(2500,i=>`Line ${i+1}`)],["500 long lines",lines(500,i=>`Line ${i+1}: ${"x".repeat(200)}`)],["100 lines",lines(100,i=>`Line ${i+1}`)],
];
const U=undefined; const out=[];
const PATH="dir/file.txt";
CASES.forEach(([name,text],ci)=>{ const total=text.split("\n").length;
 const offs=[U,0,-5,2,3,41,51,total,total+1]; const lims=[U,0,1,10,20,-1,-100,total,1e15];
 const seen=new Set();
 for(const o of offs){ const k=`${o}`; if(seen.has(k)) continue; seen.add(k);
  const parts=[]; for(const l of lims){ let r; try{ r="OK:"+R.readText(text,PATH,o,l);}catch(e){ r="ERR:"+e.message; } parts.push(r); }
  const all=parts.join("\u0000");
  out.push(`    ReadRow { case: ${ci}, offset: ${o===U?"NO":o}, bytes: ${Buffer.byteLength(all)}, hash: ${fnv(all)} },`); } });
require("fs").writeFileSync(process.argv[2]+"/read_rows.txt",out.join("\n")+"\n");
console.log("read rows",out.length, "invalid decoded:", lit(invalid));
// spot values
for (const [ci,o,l] of [[1,U,U],[13,2,1],[13,9,U],[13,U,-1],[17,U,10],[17,41,20],[17,100,U],[14,U,U],[14,2,1],[0,U,U],[0,2,U],[7,U,U],[7,2,U],[13,U,0],[13,3,-100],[9,U,U],[10,U,U]]) {
 let r; try{ r="OK:"+R.readText(CASES[ci][1],PATH,o,l);}catch(e){ r="ERR:"+e.message; } console.log(ci,o,l, r.length>300? lit(r.slice(-160)) : lit(r)); }
