// node all.mjs <wall|bar|plates|desk|bare|phone|shade|flips> [spp] [outDir] : renders the page's pictures into ../ as WebP.
//   wall.webp           a piece of the painted wall that joins itself on every side
//   shade.webp          the window's light on it, as a dark film
//   desk, phone.webp    the board with everything off, cut out, with the shadow it throws
//   bare.webp           desk without the pipe that runs up from it
//   desk-1..4.webp      its three switches alone, on their way from off to on (4 = on)
//   plate*.webp         blank plates that carry text; bar.webp is the lower edge of one
import path from 'node:path';import {open,SCENES} from './render.mjs';
const [what,n,dir]=process.argv.slice(2),out=dir||path.join(import.meta.dirname,'..'),r=await open(),spp=+(n||1200),f=x=>path.join(out,x+'.webp');
const WALL=[224,161,39]; // --wall in the page
const sc=(v,o={})=>({...SCENES.common,...SCENES[v],spp,...o}),px=(s,[x,y,w,h])=>[(x-s.view[0])*s.pxmm,(s.view[1]+s.view[3]-y)*s.pxmm,w*s.pxmm,h*s.pxmm].map(Math.round);
const cut=(v,q=.9,...e)=>{const s=sc(v);if(s.cut)s.crop=px(s,s.cut);return r.make(f(v),{a:s,b:{...s,plain:2}},`cut(${['a','b',q,...e]})`)};
if(what==='wall')await r.make(f('wall'),{b:sc('wall')},`tile(b,1400,.86,${JSON.stringify(WALL)})`);
if(what==='shade')await r.make(f('shade'),{b:sc('desk',{plain:2,pxmm:2})},'shade(b,620,.8)');
if(what==='bar')await cut('bar',.86,14,1);
if(what==='plates')for(const v of['plate','plate-tall'])await cut(v,.84,30);
if(what==='desk'||what==='bare'||what==='phone')await cut(what,.9,40,+(what==='desk'));
if(what==='flips')for(const v of['desk','phone'])for(const[i,t]of[[4,1],[1,-.5],[2,.05],[3,.6]]){
  // 1.5 pitches either side of the middle, from 40 mm above it to 76 mm below
  const s=sc(v,{tilt:[t,t,t],spp:i==4?spp:spp/3|0}),w=s.board[2]*3;s.crop=px(s,[-w/2,40,w,116]);await r.make(f(`${v}-${i}`),{a:s},`whole(a,${i==4?.9:.8})`)}
await r.close();process.exit();
