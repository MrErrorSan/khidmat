// node render.mjs <desk|phone> <outDir> [--spp 64] [--scale 1] [--tilt -1,-1,-1] [--crop x,y,w,h (mm)] [--name file] [--set key=v,v,..]
// Path-traces the switchboard in headless Chrome on the GPU and writes WebP files. No dependencies.
import {spawn} from 'node:child_process';import fs from 'node:fs';import path from 'node:path';import os from 'node:os';import {pathToFileURL,fileURLToPath} from 'node:url';
const here=path.dirname(fileURLToPath(import.meta.url));
export const SCENES=JSON.parse(fs.readFileSync(path.join(here,'scenes.json'),'utf8'));
export async function open(){
  const dir=fs.mkdtempSync(path.join(os.tmpdir(),'khboard-'));
  const c=spawn(process.env.CHROME||'C:/Program Files/Google/Chrome/Application/chrome.exe',['--headless=new','--remote-debugging-port=0','--user-data-dir='+dir,'--no-first-run','--use-angle=d3d11','--enable-gpu','--ignore-gpu-blocklist','--disable-gpu-watchdog','--allow-file-access-from-files','about:blank'],{stdio:['ignore','ignore','pipe']});
  const ws=await new Promise(r=>{let b='';c.stderr.on('data',d=>{b+=d;const m=b.match(/ws:\/\/\S+/);if(m)r(m[0])})});
  const t=(await (await fetch(`http://127.0.0.1:${new URL(ws).port}/json`)).json()).find(x=>x.type==='page');
  const s=new WebSocket(t.webSocketDebuggerUrl);await new Promise(r=>s.onopen=r);let n=0;const P={};s.onmessage=e=>{const m=JSON.parse(e.data);P[m.id]?.(m.result||m);delete P[m.id]};
  const S=(method,params={})=>new Promise(r=>{P[++n]=r;s.send(JSON.stringify({id:n,method,params}))});
  const ev=async x=>{const r=await S('Runtime.evaluate',{expression:x,awaitPromise:true,returnByValue:true});if(r.exceptionDetails)throw Error(r.exceptionDetails.exception?.description||r.exceptionDetails.text);return r.result?.value};
  await S('Page.enable');await S('Page.navigate',{url:pathToFileURL(path.join(here,'render.html')).href});await new Promise(r=>setTimeout(r,500));
  const src=fs.readFileSync(path.join(here,'trace.frag'),'utf8');
  // crop: whole pixels of the full picture, so that crops lie over it exactly
  const full=o=>{const W=Math.round(o.view[2]*o.pxmm),H=Math.round(o.view[3]*o.pxmm);return{...o,src,res:[W,H],...(o.crop?{w:o.crop[2],h:o.crop[3],off:[o.crop[0],H-o.crop[1]-o.crop[3]]}:{w:W,h:H,off:[0,0]})}};
  // traces the named scenes, then runs an expression over them that returns a data URL, and writes it
  const make=async(file,scenes,expr)=>{const t=Date.now();const u=await ev(`(async()=>{${Object.entries(scenes).map(([k,o])=>`const ${k}=await trace(${JSON.stringify(full(o))});`).join('')}return ${expr}})()`);const d=Buffer.from(u.split(',')[1],'base64');fs.writeFileSync(file,d);console.log(path.basename(file),d.length,((Date.now()-t)/1e3).toFixed(1)+' s')};
  return{ev,make,render:(o,file)=>make(file,{a:o},'whole(a,.95)'),
    close(){c.kill();return new Promise(r=>setTimeout(()=>{try{fs.rmSync(dir,{recursive:true,force:true,maxRetries:5,retryDelay:200})}catch{}r()},500))}};
}
if(process.argv[1]&&path.resolve(process.argv[1])===fileURLToPath(import.meta.url)){
  const a=process.argv.slice(2),o={},pos=[];for(let i=0;i<a.length;i++)a[i].startsWith('--')?(a[i]=='--set'?(o.set??=[]).push(a[++i]):o[a[i].slice(2)]=a[++i]):pos.push(a[i]);
  const sc={...SCENES.common,...SCENES[pos[0]]};if(o.tilt)sc.tilt=o.tilt.split(',').map(Number);sc.spp=+(o.spp||64);sc.pxmm*=+(o.scale||1);
  for(const s of o.set||[]){const[k,v]=s.split('=');sc[k]=v.includes(',')?v.split(',').map(Number):+v}
  if(o.crop){const[x,y,w,h]=o.crop.split(',').map(Number),m=sc.pxmm;sc.crop=[(x-sc.view[0])*m,(sc.view[1]+sc.view[3]-y)*m,w*m,h*m].map(Math.round)}
  const r=await open();try{await r.render(sc,path.join(pos[1],(o.name||pos[0])+'.webp'))}finally{await r.close()}process.exit()
}
