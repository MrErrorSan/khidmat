#version 300 es
// Path tracer for the switchboard with a lamp above each switch (from ../../board/src/trace.frag). Units are millimetres; the wall is z = 0, +z comes out of it.
precision highp float;precision highp int;
layout(location=0) out vec4 O;   // light from the objects, and how many samples hit one
layout(location=1) out vec4 W;   // light from the bare wall between them, and how many samples hit it
uniform vec4 uView;      // world rectangle on the wall that the picture shows: x0, y0 (bottom), width, height
uniform vec2 uRes;       // pixels of the whole picture
uniform vec2 uOff;       // pixel offset of this crop (from bottom left)
uniform vec3 uCam;       // eye. The film is parallel to the wall (a shift lens), so the board stays square to the page
uniform vec3 uTilt;      // each rocker: -1 off, 1 on
uniform vec4 uBoard;     // half width, half height, pitch, conduit direction (1 up, -1 down, 0 none)
uniform vec4 uMod;       // module half width, half height, module centre y, label centre y
uniform vec3 uWin;       // window centre
uniform vec4 uLight;     // window radiance, sun, fill, exposure (exposure unused here)
uniform vec4 uSun;        // sun patch: centre and half size across the beam
uniform float uPlain;    // 1 = a blank plate, without switches and labels; 2 = the wall alone
uniform float uCapMm;
uniform vec4 uLamp;      // globe centre y, radius, radiance, tint of the room's own light (0 day, 1 dusk)
uniform vec3 uLit;       // which lamps are on
uniform int uSeed,uSpp;
uniform sampler2D uLab;
const float PI=3.14159265;
uint st;
float rnd(){st=st*747796405u+2891336453u;uint w=((st>>((st>>28u)+4u))^st)*277803737u;return float((w>>22u)^w)/4294967296.;}
// ---- noise
float h2(vec2 p){uvec2 q=uvec2(ivec2(p)+32768);uint n=q.x*1597334673u^q.y*3812015801u;n=(n^(n>>15u))*2246822519u;n^=n>>13u;return float(n)/4294967296.;}
float vn(vec2 p){vec2 i=floor(p),f=p-i;f=f*f*f*(f*(f*6.-15.)+10.);return mix(mix(h2(i),h2(i+vec2(1,0)),f.x),mix(h2(i+vec2(0,1)),h2(i+1.),f.x),f.y);}
const mat2 R2=mat2(.8,.6,-.6,.8);
float fbm(vec2 p,int n){float a=.5,s=0.;for(int i=0;i<n;i++){s+=a*(vn(p)-.5);p=R2*p*2.03+17.3;a*=.5;}return s;}
// ---- shapes
float rbox(vec3 p,vec3 b,float r){vec3 q=abs(p)-b+r;return length(max(q,0.))+min(max(q.x,max(q.y,q.z)),0.)-r;}
float rrect(vec2 p,vec2 b,float r){vec2 q=abs(p)-b+r;return length(max(q,0.))+min(max(q.x,q.y),0.)-r;}
float ext(float d,float z,float h,float r){vec2 q=vec2(d,abs(z)-h)+r;return length(max(q,0.))+min(max(q.x,q.y),0.)-r;}
const float ZB=5.5; // the board stands on a smaller back box, so that the trunking runs in behind it
const float BT=9.,FT=17.;  // front of the board, front of a switch frame
const float AX=8.,TI=.18,BE=.10; // rocker axis height, tilt and bend
vec3 rockLocal(vec3 p,float t){float a=t*TI,c=cos(a),s=sin(a);p.z-=AX;return vec3(p.x,c*p.y+s*p.z,-s*p.y+c*p.z);}
float rocker(vec3 p,float t,vec2 half_){
  vec3 q=rockLocal(p,t);
  float ay=sqrt(q.y*q.y+9.);
  float f=(q.z-(7.6+(ay-3.)*BE))*.995;              // front, bent like a piano key
  float e=length(vec2(q.y,q.z))-half_.y;            // ends turn about the axis
  float w=abs(q.x)-half_.x;
  float r=1.7;vec3 k=vec3(w,f,e)+r;
  return max(length(max(k,0.))+min(max(k.x,max(k.y,k.z)),0.)-r,-q.z-6.);
}
vec2 un(vec2 a,vec2 b){return a.x<b.x?a:b;}
// no two switches sit quite alike
float sway(float id){return id<-.5?.055:id<.5?-.03:.10;}
vec2 tw(vec2 m,float id){float a=id<-.5?.0055:id<.5?-.0035:-.0065;return vec2(m.x+a*m.y,m.y-a*m.x)+vec2(id<-.5?.12:-.1,0.);}
// materials: 1 bakelite 2 ivory frame 3 rocker 4 brass 5 label 6 painted conduit 7 dark inside
float modId(float x){return clamp(floor(x/uBoard.z+.5),-1.,1.);}
vec2 screwP(int i){return vec2(i%2==0?-1.:1.,i<2?1.:-1.)*(uBoard.xy-vec2(10.2,10.2));}
float screw(vec2 q,float z,float an,float r){
  float c=cos(an),s=sin(an);q=mat2(c,-s,s,c)*q;
  float R=r*1.5;float d=max(length(vec3(q,z+R-r*.55))-R,length(q)-r);
  d=max(d,-z-.5);
  return max(d,-max(abs(q.x)-.46,-(z-r*.55+2.3)));
}
float LZ(){return 66.;}
vec2 map(vec3 w){
  if(uPlain>1.5)return vec2(1e5,0.);
  vec3 p=w-vec3(0.,0.,ZB);
  vec2 r=vec2(1e5,0.);
  float bd=ext(rrect(p.xy,uBoard.xy,9.),p.z-BT*.5-1.,BT*.5-1.,2.4);
  // a moulded step round the edge
  float g=abs(rrect(p.xy,uBoard.xy-5.2,5.))-.45;
  float id=modId(p.x);vec2 m=vec2(p.x-id*uBoard.z,p.y-uMod.z);
  float hole=uPlain>.5?1e4:rrect(m,uMod.xy-vec2(1.,1.),2.);
  bd=max(bd,-max(g,-(p.z-BT+.5)));
  r=un(r,vec2(max(bd,-max(hole,2.7-p.z)),1.));
  if(uPlain<.5){
  float o=rrect(m,uMod.xy,3.2);
  float fr=ext(o,p.z-FT*.5,FT*.5,1.5);
  vec2 rh=uMod.xy-vec2(5.4,7.);
  float ho=rrect(m,rh+.75,1.6);
  vec2 k=vec2(-ho,p.z-FT)+.9;float cut=length(max(k,0.))+min(max(k.x,k.y),0.)-.9;
  fr=max(fr,cut);
  r=un(r,vec2(fr,2.));
  if(m.y<uMod.y+20.&&m.y>-uMod.y-20.){
    float t=id<-.5?uTilt.x:id<.5?uTilt.y:uTilt.z;
    r=un(r,vec2(rocker(vec3(tw(m,id),p.z),t+sway(id),rh),3.));
  }
  r=un(r,vec2(max(ho-.5,abs(p.z-3.)-.4),7.));
  // engraved label plates
  vec2 l=vec2(m.x,p.y-uMod.w);
  r=un(r,vec2(ext(rrect(l,vec2(uMod.x,6.3),.8),p.z-BT-.6,.8,.3),5.));
  // two brass pins hold each label
  vec2 pn=vec2(abs(l.x)-uMod.x+2.1,l.y);r=un(r,vec2(max(length(vec3(pn,p.z-BT-.7))-1.15,-(p.z-BT-1.)),4.));
  }
  // the lamps: a bakelite holder on the wall and an opal glass globe, over each switch
  {float x=w.x-id*uBoard.z;vec2 q=vec2(x,w.y-uLamp.x);float l=length(q);
    float h=ext(l-uLamp.y*.80,w.z-4.,4.,1.6);h=min(h,ext(l-uLamp.y*.60,w.z-12.,9.,2.2));
    h=min(h,ext(l-uLamp.y*.34,w.z-20.,18.,1.5));
    h=max(h,-max(abs(l-uLamp.y*.70)-.35,-(w.z-7.6)));
    r=un(r,vec2(h,1.));
    r=un(r,vec2(length(vec3(q,w.z-LZ()))-uLamp.y,8.));}
  // back box
  r=un(r,vec2(ext(rrect(p.xy,uBoard.xy-6.,6.),w.z-4.,4.,.8),7.));
  // brass screws
  vec2 sp=vec2(p.x<0.?-1.:1.,p.y<0.?-1.:1.)*(uBoard.xy-10.2);
  float an=p.x<0.?(p.y<0.?.35:1.9):(p.y<0.?2.6:.95);
  r=un(r,vec2(screw(p.xy-sp,p.z-BT,an,4.),4.));
  if(uBoard.w!=0.){
    float x=abs(w.x-id*uBoard.z);
    float c=ext(x-4.6,w.z-2.6,3.1,1.2),b=ext(x-5.2,w.z-1.,1.8,.5);
    float y=max(uBoard.y-8.-p.y,p.y-uLamp.x);
    r=un(r,vec2(max(min(c,b),y),6.));
  }
  return r;
}
const float TOP=106.;
bool hitS(vec3 o,vec3 d,out float t,out float m){
  t=0.;if(o.z>TOP){if(d.z>=0.)return false;t=(TOP-o.z)/d.z;}
  float tw=d.z<0.?-o.z/d.z:1e9;float te=d.z>0.?(TOP-o.z)/d.z:tw;
  for(int i=0;i<220;i++){
    vec2 h=map(o+d*t);
    if(h.x<.0025+t*1e-6){m=h.y;return true;}
    t+=h.x*.8;if(t>te)break;
  }
  if(d.z<0.){t=tw;m=0.;return true;}
  return false;
}
bool occ(vec3 o,vec3 d){float t,m;return hitS(o,d,t,m);}
vec3 nrm(vec3 p){vec2 e=vec2(.012,-.012);return normalize(e.xyy*map(p+e.xyy).x+e.yyx*map(p+e.yyx).x+e.yxy*map(p+e.yxy).x+e.xxx*map(p+e.xxx).x);}
// ---- wall
float wallH(vec2 p){
  float h=fbm(p/150.,3)*5.;                          // a hand-floated wall is never flat
  h+=fbm(p*vec2(1.,.55)/26.,3)*.62;                   // trowel
  float br=fbm(vec2(p.x*.55+fbm(p/40.,2)*9.,p.y*.055),3); // brush strokes, up and down
  h+=br*.17;
  h+=fbm(p/2.6,3)*.15;                               // grain
  // air bubbles left in the plaster, and a few drips and lumps of paint
  vec2 g=p/11.,c=floor(g);for(int y=-1;y<2;y++)for(int x=-1;x<2;x++){vec2 k=c+vec2(x,y);float w=h2(k+500.);
    if(w<.24){vec2 q=(k+vec2(h2(k+31.),h2(k+77.)))*11.-p;q*=vec2(1.,.8+.3*h2(k+9.));float r=.35+1.1*h2(k+3.)*h2(k+4.);float z=dot(q,q)/(r*r);if(z<9.)h+=(w<.15?-.2:.13)*r*exp(-z);}}
  return h;
}
void wallMat(vec2 p,inout vec3 n,out vec3 a){
  float e=.35,h=wallH(p);vec2 g=vec2(wallH(p+vec2(e,0))-h,wallH(p+vec2(0,e))-h)/e;
  n=normalize(vec3(-g*.62,1.));
  float v=fbm(p/210.+3.,4),s=fbm(vec2(p.x/5.,p.y/90.)+40.,3),f=fbm(p/1.3,2);
  a=vec3(.71,.355,.024)*(1.+v*.22+s*.10+f*.07);
  a=mix(a,a*vec3(1.05,1.12,1.6),smoothstep(.02,.25,fbm(p/70.+60.,3))*.45); // thin, chalky patches
  // years of hands round a switch
  float d=max(rrect(p,uBoard.xy,9.),0.);float hand=exp(-d*d/500.)*(.5+1.2*(fbm(p/17.,3)+.25));
  a*=mix(vec3(1.),vec3(.90,.87,.80),clamp(hand,0.,1.)*(uPlain>1.5?0.:.55));
}
// ---- light
const vec2 WS=vec2(430.,620.);
void winFrame(out vec3 n,out vec3 u,out vec3 v){n=normalize(-uWin);u=normalize(cross(vec3(0,1,0),n));v=cross(n,u);}
float pane(vec2 q){ // q in -1..1 : three by two panes with a wooden frame
  vec2 a=abs(q);if(a.x>1.||a.y>1.)return 0.;
  float bx=smoothstep(.035,.05,a.x),by=smoothstep(.022,.034,abs(a.y-.36));
  return bx*by*(.80+.25*q.y);
}
const vec3 SKY=vec3(.93,.97,1.02);
vec3 env(vec3 o,vec3 d,bool all){
  vec3 n,u,v;winFrame(n,u,v);
  float dn=dot(d,n);vec3 c=vec3(0.);
  if(dn<0.){float t=dot(uWin-o,n)/dn;vec3 q=o+d*t-uWin;float w=pane(vec2(dot(q,u),dot(q,v))/WS);if(all)c+=SKY*mix(vec3(1.),vec3(.70,.70,.95),uLamp.w)*uLight.x*w;if(w>0.)return c;}
  // the rest of the room: pale ceiling, lit wall opposite, dark floor
  vec3 room=mix(vec3(.30,.26,.21),vec3(1.05,1.0,.92),smoothstep(-.35,.75,d.y));
  room*=.65+.5*smoothstep(.7,-.7,d.x);
  return c+room*mix(vec3(1.),vec3(.74,.72,.92),uLamp.w)*uLight.z;
}
const vec3 SUND=normalize(vec3(-.86,.92,.86));
vec3 onb(vec3 n,vec3 l){float s=n.z>=0.?1.:-1.,a=-1./(s+n.z),b=n.x*n.y*a;return l.x*vec3(1.+s*n.x*n.x*a,s*b,-s*n.x)+l.y*vec3(b,s+n.y*n.y*a,-n.y)+l.z*n;}
const vec3 WARM=vec3(1.,.80,.50);
vec3 lamps(vec3 p,vec3 n){
  float k=uLit.x+uLit.y+uLit.z;if(k<.5)return vec3(0.);
  float u=rnd()*k;float id=u<uLit.x?-1.:u<uLit.x+uLit.y?0.:1.;
  vec3 L=vec3(id*uBoard.z,uLamp.x,LZ())-p;float d2=dot(L,L),R2_=uLamp.y*uLamp.y;if(d2<R2_*1.002)return vec3(0.);
  float cm=sqrt(1.-R2_/d2),ct=mix(cm,1.,rnd()),sn=sqrt(max(0.,1.-ct*ct)),f=2.*PI*rnd();
  vec3 d=onb(L/sqrt(d2),vec3(sn*cos(f),sn*sin(f),ct));float a=dot(n,d);if(a<=0.)return vec3(0.);
  float t,m;if(!hitS(p,d,t,m)||m<7.5||abs((p+d*t).x-id*uBoard.z)>uLamp.y+1.)return vec3(0.);
  return WARM*uLamp.z*a*2.*(1.-cm)*k;
}
vec3 direct(vec3 p,vec3 n){
  vec3 wn,u,v,c=vec3(0.);winFrame(wn,u,v);
  vec2 q=vec2(rnd(),rnd())*2.-1.;float e=pane(q);
  if(e>0.){vec3 L=uWin+u*q.x*WS.x+v*q.y*WS.y-p;float d2=dot(L,L);L/=sqrt(d2);float a=dot(n,L),b=-dot(wn,L);
    if(a>0.&&b>0.&&!occ(p,L))c+=SKY*mix(vec3(1.),vec3(.70,.70,.95),uLamp.w)*uLight.x*e*a*b*4.*WS.x*WS.y/(d2*PI);}
  if(uLight.y>0.){
    float r=.0125*sqrt(rnd()),f=2.*PI*rnd();vec3 L=normalize(onb(SUND,vec3(r*cos(f),r*sin(f),1.)));
    float a=dot(n,L);
    if(a>0.){ // the sun comes through a window two metres off, so its patch has soft edges
      float t=1700./dot(L,SUND);vec3 w=p+L*t;vec3 su=normalize(cross(vec3(0,1,0),SUND)),sv=cross(SUND,su);
      vec2 k=vec2(dot(w,su),dot(w,sv));k=(k-uSun.xy)/uSun.zw;
      vec2 ak=abs(k);float m=step(ak.x,1.)*step(ak.y,1.)*step(.045,ak.x)*step(.04,abs(k.y-.3));
      if(m>0.&&!occ(p,L))c+=vec3(1.,.88,.70)*uLight.y*a*m/PI;}
  }
  return c;
}
float luma(vec3 c){return dot(c,vec3(.2126,.7152,.0722));}
bool hitObj;
vec3 trace(vec3 o,vec3 d){
  vec3 T=vec3(1.),C=vec3(0.);bool all=true;
  for(int b=0;b<7;b++){
    float t,m;if(!hitS(o,d,t,m)){vec3 e=env(o,d,all);C+=T*(b==0?e:min(e,vec3(12.)));break;}
    if(b==0)hitObj=m>.5;
    bool lit=false;if(m>7.5){float i=modId((o+d*t).x);lit=(i<-.5?uLit.x:i<.5?uLit.y:uLit.z)>.5;}
    vec3 p=o+d*t,n,a=vec3(.5),f0=vec3(.04);float ro=.3;bool metal=false,coat=true;
    if(m<.5){n=vec3(0,0,1);wallMat(p.xy,n,a);coat=false;p.z=0.;}
    else{
      n=nrm(p);vec3 gn=n;
      if(m<1.5){ // bakelite: brown-black, swirled, polished and handled
        vec2 q=p.xy/9.;q+=vec2(fbm(q*.6,3),fbm(q*.6+9.,3))*6.;float s=fbm(q*vec2(.7,1.6),4);
        a=mix(vec3(.030,.0135,.0085),vec3(.115,.040,.018),smoothstep(.0,.36,s)*(uPlain>.5?.36:.55));
        ro=.36+.12*smoothstep(-.1,.3,fbm(p.xy/22.,4))+.05*fbm(p.xy/1.5,2);
        n=normalize(n+.006*vec3(fbm(p.xy/6.,2),fbm(p.xy/6.+33.,2),0.));
      }else if(m<3.5){ // urea, once white
        a=vec3(.80,.735,.585);
        a*=1.+.06*fbm(p.xy/19.+m*5.,3);
        ro=.20+.12*fbm(p.xy/14.+5.,3);
        if(m>2.5){
          float id=modId(p.x),tl=id<-.5?uTilt.x:id<.5?uTilt.y:uTilt.z;
          vec2 rh=uMod.xy-vec2(5.4,7.);
          vec3 q=rockLocal(vec3(tw(vec2(p.x-id*uBoard.z,p.y-uMod.z),id),p.z-ZB),tl+sway(id));
          a=(id<-.5?vec3(.85,.775,.625):id<.5?vec3(.86,.805,.68):vec3(.845,.79,.67))*(1.+.05*fbm(q.xy/16.+id*7.,3));
          vec2 fg=(q.xy-vec2(id*1.7+.8,-22.))/vec2(12.,13.);float use=exp(-dot(fg,fg))*(id<-.5?.55:id<.5?1.:.35);
          a*=mix(vec3(1.),vec3(.955,.93,.875),use*(.75+.9*fbm(q.xy/7.+3.*id,3)));   // years of thumbs
          float scr=smoothstep(.30,.36,fbm(vec2(q.x*.5+q.y*.9,q.y*.05-q.x*.06)+id*31.,3))*use;a*=1.-.05*scr;
          ro=.17+.10*fbm(q.xy/11.+id*3.,3)-.05*use;
          // the plum band: moulded in, across the top end and over its edge
          float e=rh.y-q.y;
          if(e<2.7){a=vec3(.205,.045,.275);ro=.2;}
          n=normalize(n+.004*vec3(fbm(q.xy/5.,2),fbm(q.xy/5.+21.,2),0.));
        }
      }else if(m<4.5){ // brass, tarnished
        metal=true;f0=vec3(.80,.56,.27);ro=.30+.25*fbm(p.xy/1.6,3);
        float sc=fbm(vec2(p.x*3.,p.y*.7),3);n=normalize(n+vec3(.05*sc,.03*sc,0.));f0*=.85+.4*fbm(p.xy/2.2+8.,3);
        if(p.z<ZB+BT+1.2&&p.z>ZB+BT-.2&&length(vec2(abs(p.x),abs(p.y))-uBoard.xy+10.2)<4.5&&gn.z>.5)f0*=.12; // dirt in the slot
      }else if(m<5.5){
        float id=modId(p.x);vec2 q=vec2(p.x-id*uBoard.z,p.y-uMod.w)/vec2(uMod.x,6.3)*.5+.5;
        vec4 x=textureLod(uLab,vec2((q.x+id+1.)/3.,q.y),0.);
        float ink=gn.z>.8?x.r:0.;
        a=mix(vec3(.79,.75,.635),vec3(.020,.015,.014),ink);a*=1.+.05*fbm(p.xy/8.,3);ro=.30;
        if(gn.z>.8){vec2 px=vec2(2./3072.,2./uCapMm),c=vec2((q.x+id+1.)/3.,q.y);
          float gx=textureLod(uLab,c+vec2(px.x,0.),0.).g-textureLod(uLab,c-vec2(px.x,0.),0.).g,gy=textureLod(uLab,c+vec2(0.,px.y),0.).g-textureLod(uLab,c-vec2(0.,px.y),0.).g;
          n=normalize(n+vec3(gx,gy,0.)*2.6);ro=mix(ro,.55,ink);}
      }else if(m<6.5){vec3 w=vec3(0,0,1);wallMat(p.xy+vec2(300.,p.z),w,a);n=normalize(n+vec3(w.xy,0.)*.7);coat=false;}
      else if(m>7.5){ // opal glass; when lit it glows a little less towards its edge
        if(lit){float c=clamp(-dot(gn,d),0.,1.);if(all)C+=T*mix(WARM,vec3(1.,.90,.70),c*c)*uLamp.z*(b==0?.10+.17*c*c:1.);break;}
        a=vec3(.80,.79,.75);ro=.09;
      }
      else{a=vec3(.02);coat=false;}
      p+=gn*.06;
    }
    if(m<.5)p.z+=.02;
    if(dot(n,d)>-.02)n=normalize(n-d*(dot(n,d)+.02));
    float cv=clamp(-dot(n,d),.02,1.);
    vec3 F=f0+(1.-f0)*pow(1.-cv,5.);float Fl=luma(F);
    float ps=metal?1.:coat?clamp(Fl/(Fl+(1.-Fl)*luma(a)),.18,.85):0.;
    if(rnd()<ps){
      float al=ro*ro,x=rnd(),f=2.*PI*rnd();float ct=sqrt((1.-x)/(1.+(al*al-1.)*x)),s=sqrt(1.-ct*ct);
      vec3 h=onb(n,vec3(s*cos(f),s*sin(f),ct));vec3 l=reflect(d,h);
      float nl=dot(n,l);if(nl<=0.)break;
      float vh=max(-dot(d,h),1e-3);vec3 Fh=f0+(1.-f0)*pow(max(1.-vh,0.),5.);
      float k=al*.5,G=(nl/(nl*(1.-k)+k))*(cv/(cv*(1.-k)+k));
      T*=Fh*G*vh/(cv*max(ct,1e-3))/ps;d=l;all=true;
    }else{
      T*=a*(coat?1.-Fl:1.)/(1.-ps);
      C+=T*(direct(p,n)+lamps(p,n));
      float x=rnd(),f=2.*PI*rnd(),s=sqrt(x);d=onb(n,vec3(s*cos(f),s*sin(f),sqrt(1.-x)));all=false;
    }
    o=p;
    if(b>2){float q=min(max(T.r,max(T.g,T.b)),.95);if(rnd()>q)break;T/=q;}
  }
  return C;
}
void main(){
  vec2 px=floor(gl_FragCoord.xy)+uOff;
  st=uint(px.x)*1973u+uint(px.y)*9277u*7919u+uint(uSeed)*26699u*31337u+1u;rnd();rnd();
  O=W=vec4(0.);
  for(int i=0;i<uSpp;i++){
    float r=sqrt(-2.*log(max(rnd(),1e-6)))*.42,f=2.*PI*rnd();
    vec2 u=(px+.5+r*vec2(cos(f),sin(f)))/uRes;
    vec3 w=vec3(uView.xy+u*uView.zw,0.);
    vec3 c=trace(uCam,normalize(w-uCam));
    if(!(c.r+c.g+c.b<1e4))c=vec3(0.);
    c=min(c,vec3(25.));if(hitObj)O+=vec4(c,1.);else W+=vec4(c,1.);
  }
}
