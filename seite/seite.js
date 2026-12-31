"use strict";
const $=(s,e=document)=>e.querySelector(s),$$=(s,e=document)=>[...e.querySelectorAll(s)];
const REPO=document.currentScript.dataset.repo,PAGE=`https://github.com/${REPO}/releases`;
const EN=document.documentElement.lang==="en",L=EN?"en-GB":"de",tr=(de,en)=>EN?en:de;
const calm=matchMedia("(prefers-reduced-motion:reduce)");
const el=(tag,props={},...kids)=>{const e=Object.assign(document.createElement(tag),props);e.append(...kids);return e};

/* System erkennen. Android nennt sich auch Linux, deshalb zuerst die Geräte aussortieren, auf denen nichts läuft. */
const OS=(()=>{const u=navigator.userAgent,p=navigator.userAgentData?.platform??"";
  if(navigator.userAgentData?.mobile||/Android|iPhone|iPad|iPod|Mobile|CrOS/i.test(u))return null;
  if(p==="Windows"||/Windows NT/.test(u))return "windows";
  if(p==="Linux"||/Linux/.test(u))return "linux";
  return null})();

/* Releases von GitHub. Ein Tag heißt zum Beispiel client-v0.1.0-alpha. */
const KINDS=[["client","windows",/-setup\.exe$/,"Windows"],["client","appimage",/\.AppImage$/,"Linux (AppImage)"],["client","deb",/\.deb$/,"Debian, Ubuntu (.deb)"],
  ["server","linux",/^psychose-server-linux-x64\.tar\.gz$/,"Linux"],["server","windows",/^psychose-server-windows-x64\.zip$/,"Windows"]];
const later=(a,b)=>{for(let i=0;i<3;i++)if(a.num[i]!==b.num[i])return b.num[i]-a.num[i];return b.time-a.time};
const parse=list=>list.flatMap(r=>{const m=/^(client|server)-v((\d+)\.(\d+)\.(\d+))(?:-(.+))?$/.exec(r.tag_name);if(!m||r.draft)return [];
  const files=KINDS.filter(k=>k[0]===m[1]).flatMap(([,kind,test,label])=>r.assets.filter(a=>test.test(a.name)&&a.browser_download_url.startsWith(PAGE+"/download/")).slice(0,1).map(a=>({kind,label,name:a.name,url:a.browser_download_url,size:a.size})));
  return [{side:m[1],version:m[2],num:[m[3],m[4],m[5]].map(Number),stage:m[6]?m[6][0].toUpperCase()+m[6].slice(1):"",time:Date.parse(r.published_at),notes:r.body_html??"",files}]}).sort(later);
/* GitHub erlaubt 60 Abfragen pro Stunde, deshalb merkt sich der Tab die Antwort zehn Minuten lang. */
const releases=(async()=>{const KEY="releases";
  try{const c=JSON.parse(sessionStorage.getItem(KEY));if(c&&Date.now()-c.at<6e5)return parse(c.list)}catch{/* neu laden */}
  const r=await fetch(`https://api.github.com/repos/${REPO}/releases?per_page=100`,{headers:{Accept:"application/vnd.github.html+json"}});
  if(!r.ok)throw new Error(`GitHub: ${r.status}`);
  const list=(await r.json()).map(({tag_name,draft,published_at,body_html,assets})=>({tag_name,draft,published_at,body_html,assets:assets.map(({name,browser_download_url,size})=>({name,browser_download_url,size}))}));
  try{sessionStorage.setItem(KEY,JSON.stringify({at:Date.now(),list}))}catch{/* geht auch ohne */}
  return parse(list)})();
releases.catch(()=>{});
const newest=(all,side,kind)=>{for(const r of all){const f=r.side===side&&r.files.find(f=>f.kind===kind);if(f)return {...f,r}}return null};
const size=n=>n>=1e6?`${(n/1e6).toLocaleString(L,{maximumFractionDigits:n<1e7?1:0})} MB`:`${Math.ceil(n/1e3)} KB`;
const name=r=>`Version ${r.version}${r.stage?` ${r.stage}`:""}`;
const FAIL=tr("GitHub antwortet gerade nicht. Du kannst die Dateien aber auch direkt dort herunterladen: ","GitHub isn’t responding right now. You can also download the files directly there: ");
const failed=text=>[text,el("a",{href:PAGE,textContent:tr("Releases auf GitHub","Releases on GitHub")})];

/* Auswahl mit wandernder Markierung */
const segment=(box,pick)=>{const pill=el("i",{className:"pill"}),all=$$("button",box);box.prepend(pill);let now;
  const place=()=>{if(now){pill.style.width=now.offsetWidth+"px";pill.style.transform=`translateX(${now.offsetLeft}px)`}};
  const set=(b,quiet)=>{now=b;all.forEach(x=>x.setAttribute("aria-pressed",x===b));place();if(!quiet)pill.classList.add("on")};
  all.forEach(b=>b.addEventListener("click",()=>{set(b);pick(b)}));new ResizeObserver(place).observe(box);return set};

/* Startseite: Downloads */
const boxes=$$(".dl article");
if(boxes.length){
  const start={client:OS==="linux"?"appimage":"windows",server:OS==="windows"?"windows":"linux"};
  let all=null;
  const show=(box,kind)=>{const side=box.dataset.side,a=$(".btn",box),f=all&&newest(all,side,kind);
    $$(".hint",box).forEach(h=>h.hidden=h.dataset.for!==kind);
    a.href=f?f.url:PAGE;$("span",a).textContent=f?tr("Herunterladen","Download"):tr("Auf GitHub ansehen","View on GitHub");
    $(".file",box).textContent=f?`${name(f.r)}, ${size(f.size)}, ${f.name}`:all?tr("Dafür gibt es noch keine Datei.","There’s no file for this yet."):""};
  boxes.forEach(box=>{const set=segment($(".seg",box),b=>{box.dataset.kind=b.dataset.kind;show(box,b.dataset.kind)});
    box.dataset.kind=start[box.dataset.side];set($(`[data-kind=${box.dataset.kind}]`,box),true);show(box,box.dataset.kind)});
  const c=$("#hero-client"),s=$("#hero-server"),note=$("#hero-note"),label={windows:"Windows",linux:"Linux"}[OS];
  if(label){$("span",c).textContent=tr(`App für ${label} laden`,`Get the app for ${label}`);$("span",s).textContent=tr(`Server für ${label} laden`,`Get the server for ${label}`)}
  else note.firstChild.textContent=tr("Die App gibt es für Windows und Linux, also öffne die Seite am besten auf deinem PC. ","The app is for Windows and Linux, so it’s best to open this page on your PC. ");
  releases.then(list=>{all=list;boxes.forEach(b=>show(b,b.dataset.kind));
    if(!list.some(r=>r.files.length)){const m=$("#dl-msg");m.textContent=tr("Die erste Version ist noch nicht draußen, schau einfach später noch mal vorbei.","The first version isn’t out yet, so just check back later.");m.hidden=false;return}
    if(!label)return;
    const f=newest(list,"client",start.client),g=newest(list,"server",start.server);
    if(f){c.href=f.url;note.firstChild.textContent=`${name(f.r)}, ${size(f.size)}. `}
    if(g)s.href=g.url;
  }).catch(()=>{const m=$("#dl-msg");m.replaceChildren(...failed(FAIL));m.hidden=false});
}

/* Startseite: Bilder. Das Scrollen übernimmt der Browser, die Reiter folgen nur. */
const rail=$("#rail");
if(rail){const tabs=$$("#tabs button"),figs=$$("figure",rail),text=$("#shot-text");let at=0,goal=null;
  const mid=f=>f.offsetLeft+f.offsetWidth/2-rail.clientWidth/2;
  const set=segment($("#tabs"),b=>{goal=tabs.indexOf(b);mark(goal);rail.scrollTo({left:mid(figs[goal]),behavior:calm.matches?"auto":"smooth"})});
  const mark=i=>{at=i;set(tabs[i]);text.textContent=tabs[i].dataset.t;const t=$("#tabs");t.scrollLeft=tabs[i].offsetLeft-(t.clientWidth-tabs[i].offsetWidth)/2};
  // Nach einem Klick zählt das Ziel, bis es erreicht ist oder jemand selbst scrollt
  for(const n of ["pointerdown","wheel"])rail.addEventListener(n,()=>{goal=null},{passive:true});
  set(tabs[0],true);
  let wait=0;rail.addEventListener("scroll",()=>{if(!wait)wait=requestAnimationFrame(()=>{wait=0;
    const i=figs.reduce((b,f,i)=>Math.abs(mid(f)-rail.scrollLeft)<Math.abs(mid(figs[b])-rail.scrollLeft)?i:b,0);if(goal!==null){if(Math.abs(mid(figs[goal])-rail.scrollLeft)<2)goal=null}else if(i!==at)mark(i)})},{passive:true});
  rail.addEventListener("keydown",e=>{const d={ArrowRight:1,ArrowLeft:-1}[e.key];if(d&&tabs[at+d]){e.preventDefault();tabs[at+d].click()}});
}
const flow=$("#flow");
if(flow)new IntersectionObserver(([e])=>flow.classList.toggle("on",e.isIntersecting),{threshold:.3}).observe(flow);

/* Das Gesicht aus dem Icon, gebaut aus Blöcken. Jeder Block hängt an zwei Federn (x und y),
   deshalb lässt sich jede Bewegung mittendrin umlenken. Steht alles still, rechnet nichts. */
const face=$("#face");
if(face){const g=face.getContext("2d"),MAP=[".####.","######","#o##o#","######",".#oo#.","..##.."],N=12,blocks=[];
  let W=0,u=0,ox=0,oy=0,ptr=null,run=0,last=0,seen=true,built=false,t0=0,bounce=1;
  const rnd=(n=>()=>(n=n*16807%2147483647)/2147483647)(4711);
  for(let y=0;y<N;y++)for(let x=0;x<N;x++){const c=MAP[y>>1][x>>1];if(c===".")continue;
    const v=rnd(),d=c==="o";blocks.push({x,y,dx:(rnd()-.5)*14,dy:9+rnd()*9,vx:0,vy:0,wait:(N-1-y)*.05+rnd()*.12,
      fill:d?`hsl(176 47% ${9+v*4}%)`:`hsl(172 ${44+v*6}% ${70+v*8}%)`,top:d?"hsl(176 40% 17%)":"hsl(170 60% 87%)"})}
  const draw=()=>{g.clearRect(0,0,W,W);const s=u*.94;for(const b of blocks){const a=built?1:Math.min(1,Math.max(0,(t0-b.wait)*5));if(!a)continue;
      const X=ox+(b.x+b.dx)*u,Y=oy+(b.y+b.dy)*u;g.globalAlpha=a;g.fillStyle=b.fill;g.fillRect(X,Y,s,s);g.fillStyle=b.top;g.fillRect(X,Y,s,u*.1)}g.globalAlpha=1};
  const step=h=>{const w=2*Math.PI/(built?.4:.62),k=w*w,c=2*w*bounce;let move=0;
    for(const b of blocks){if(!built&&t0<b.wait)  {move=1;continue}
      let tx=0,ty=0;if(ptr&&built){const X=b.x+.5-ptr.x,Y=b.y+.5-ptr.y,d=Math.hypot(X,Y)||.01,f=Math.max(0,1-d/3.4);tx=X/d*f*f*2.6;ty=Y/d*f*f*2.6}
      b.vx+=(k*(tx-b.dx)-c*b.vx)*h;b.vy+=(k*(ty-b.dy)-c*b.vy)*h;b.dx+=b.vx*h;b.dy+=b.vy*h;
      if(Math.abs(tx-b.dx)+Math.abs(ty-b.dy)>.004||Math.abs(b.vx)+Math.abs(b.vy)>.02)move=1}
    return move};
  const tick=now=>{run=0;let dt=last?Math.min(.04,(now-last)/1000):1/60,move=1;last=now;while(dt>0){const h=Math.min(dt,1/240);t0+=h;move=step(h);dt-=h}
    if(!move)built=true;draw();if(move&&seen)wake()};
  const wake=()=>{if(!run&&seen&&!calm.matches)run=requestAnimationFrame(tick)};
  const go=()=>{if(!run)last=0;wake()};
  const still=()=>{built=true;blocks.forEach(b=>{b.dx=b.dy=b.vx=b.vy=0});draw()};
  new ResizeObserver(()=>{const r=Math.min(2,devicePixelRatio||1);W=Math.round(face.clientWidth*r);face.width=face.height=W;u=W*.74/N;ox=(W-N*u)/2;oy=(W-N*u)/2;calm.matches?still():(draw(),go())}).observe(face);
  new IntersectionObserver(([e])=>{seen=e.isIntersecting;if(seen)go()}).observe(face);
  calm.addEventListener("change",()=>calm.matches?still():go());
  const at=e=>{const r=face.getBoundingClientRect(),k=W/r.width;return {x:((e.clientX-r.left)*k-ox)/u,y:((e.clientY-r.top)*k-oy)/u}};
  face.addEventListener("pointermove",e=>{ptr=at(e);bounce=1;go()});
  for(const n of ["pointerleave","pointercancel"])face.addEventListener(n,()=>{ptr=null;go()});
  face.addEventListener("pointerup",e=>{if(e.pointerType!=="mouse"){ptr=null;go()}});
  // Ein Klick gibt Schwung, nur dann federn die Blöcke nach
  face.addEventListener("pointerdown",e=>{if(calm.matches)return;const p=at(e);built=true;bounce=.62;for(const b of blocks){const X=b.x+.5-p.x,Y=b.y+.5-p.y,d=Math.hypot(X,Y)||.01,f=95/(1+d*.6);b.vx+=X/d*f;b.vy+=Y/d*f}go()});
}

/* Versionen */
const list=$("#list");
if(list){const day=new Intl.DateTimeFormat(L,{dateStyle:"long"});
  /* Den Text bereitet GitHub auf. Trotzdem kommt nur durch, was auf dieser Liste steht. */
  const OK=new Set("P BR STRONG EM CODE PRE UL OL LI H1 H2 H3 H4 TABLE THEAD TBODY TR TH TD A BLOCKQUOTE HR DEL".split(" "));
  const clean=(from,to)=>{for(const n of from.childNodes){if(n.nodeType===3)to.append(n.data);else if(n.nodeType===1&&!/^(SCRIPT|STYLE|TEMPLATE|SVG)$/i.test(n.tagName)){
      if(!OK.has(n.tagName)){clean(n,to);continue}
      const e=document.createElement(/^H\d$/.test(n.tagName)?"h3":n.tagName);if(n.tagName==="A"&&/^https:\/\//.test(n.getAttribute("href")??""))e.href=n.href;clean(n,e);to.append(e)}}return to};
  const entry=(r,top)=>{const s=el("article",{className:"rel"},el("h2",{},`${r.side==="client"?"App":"Server"} ${r.version}`));
    if(r.stage)$("h2",s).append(el("span",{className:"tag",textContent:r.stage}));if(top)$("h2",s).append(el("span",{className:"tag new",textContent:tr("Neueste","Newest")}));
    s.append(el("p",{className:"soft small",textContent:day.format(r.time)}),
      el("p",{},el("a",{className:"more",href:`aenderungen.html#${r.side==="client"?"app":"server"}-${r.version.replaceAll(".","-")}`,textContent:tr("Änderungen","Changelog")})),
      r.files.length?el("div",{className:"row"},...r.files.map(f=>el("a",{className:"btn",href:f.url},f.label,el("small",{textContent:size(f.size)})))):el("p",{className:"soft",textContent:tr("Die Dateien werden gerade gebaut.","The files are being built right now.")}));
    if(r.notes)s.append(el("details",{},el("summary",{textContent:tr("Änderungen und Hinweise","Changelog and notes")}),clean(new DOMParser().parseFromString(r.notes,"text/html").body,el("div",{className:"prose",lang:"de"}))));
    return s};
  const top=(all,r)=>all.find(x=>x.side===r.side&&x.files.length)===r;
  let all=[];const draw=side=>{const some=all.filter(r=>!side||r.side===side);list.replaceChildren(...some.length?some.map(r=>entry(r,top(all,r))):[el("p",{className:"msg",textContent:tr("Hier gibt es noch keine Version.","There’s no version here yet.")})])};
  let side="";const box=$("#filter");segment(box,b=>{side=b.dataset.kind;if(ready)draw(side)})($("button",box),true);let ready=false;
  releases.then(x=>{all=x;ready=true;draw(side)}).catch(()=>list.replaceChildren(el("p",{className:"msg"},...failed(FAIL))));
}

/* Doku: Wo bin ich gerade? */
const toc=$$("#toc a");
if(toc.length){const heads=toc.map(a=>document.getElementById(decodeURIComponent(a.hash.slice(1))));
  const mark=()=>{const end=innerHeight+scrollY>=document.documentElement.scrollHeight-4;let i=end?heads.length-1:heads.findLastIndex(h=>h.getBoundingClientRect().top<175);
    toc.forEach((a,k)=>k===i?a.setAttribute("aria-current","true"):a.removeAttribute("aria-current"))};
  addEventListener("scroll",mark,{passive:true});mark()}
