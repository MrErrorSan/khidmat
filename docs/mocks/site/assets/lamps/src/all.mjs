// node all.mjs <night|day|phone|day-phone|shop> [spp] [outDir] [scale] [ids] : renders the lamp pictures into ../ as WebP.
//   night-abc.webp, phone-abc.webp   a, b, c = PostgreSQL, MySQL, Redis, 1 when its switch and its lamp are on
//   shop-*.webp                      close-ups for the sample project in b3.html
//   day.webp, day-phone.webp         the same wall in daylight, all three left on
import path from 'node:path';import {open,SCENES} from './render.mjs';
const [what,n,dir,scale,ids]=process.argv.slice(2),out=dir||path.join(import.meta.dirname,'..'),r=await open();
if(what==='shop')for(const k of['shop-lamp','shop-switch','shop-screw'])await r.make(path.join(out,k+'.webp'),{a:{...SCENES.common,...SCENES[k],spp:+(n||600)}},'whole(a,.82)');
else{const list=ids?ids.split(','):what.startsWith('day')?['111']:['000','100','010','001','110','101','011','111'];
for(const k of list){const b=[...k].map(Number),s={...SCENES.common,...SCENES[what],spp:+(n||1200),lit:b,tilt:b.map(x=>x*2-1)};s.pxmm*=+(scale||1);
  await r.make(path.join(out,(what.startsWith('day')?what:what+'-'+k)+'.webp'),{a:s},`whole(a,${what.startsWith('day')?.8:.84})`)}
}
await r.close();process.exit();
