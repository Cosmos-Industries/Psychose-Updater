const $=(s,r=document)=>r.querySelector(s), main=$("#main");
const esc=s=>String(s??"").replace(/[&<>"']/g,c=>`&#${c.charCodeAt(0)};`);
const calm=matchMedia("(prefers-reduced-motion:reduce)");
const WORD={add:"Neu",change:"Aktualisiert",remove:"Entfernt"}, SIDE={both:"Client und Server",client:"Nur Client",server:"Nur Server"};
// id, Name, Farbton, Farbstärke
const THEMES=[["kupfer","Kupfer",178,.6],["violett","Violett",298,1.1],["blau","Blau",255,1.1],["gruen","Grün",148,1],["rot","Rot",24,1.15],["orange","Orange",55,.85],["pink","Pink",350,1.1],["graphit","Graphit",260,0]];

/* Verbindung zum Updater. Im Browser ohne App antwortet demo.js mit Beispieldaten nach demselben Muster. */
const T=window.__TAURI__;
const api=T?{
  call:(name,args={})=>T.core.invoke("api",{name,args}),
  pick:what=>T.core.invoke("pick",{what}),
  show:(path,open=false)=>T.core.invoke("show",{path,open}),
  updateApp:()=>T.core.invoke("update_app"),
  listen:f=>T.event.listen("psychose",e=>f(e.payload)),
  drop:f=>{for(const [n,k] of [["enter","over"],["leave","out"],["drop","drop"]])T.event.listen(`tauri://drag-${n}`,e=>f(k,e.payload?.paths??[]))}
}:demoApi();

const store=(k,v)=>{try{if(v===undefined)return JSON.parse(localStorage.getItem(k)||"null");localStorage.setItem(k,JSON.stringify(v))}catch{return null}};
/* D ist der letzte Stand des Updaters, S nur das, was der Nutzer gerade in der Anzeige macht. */
let D=null;
const S={role:"player",view:"home",picked:null,theme:"kupfer",mode:"system",q:"",side:"all",cat:"Alle",sort:"cat",naming:false,
  mods:[],history:[],myCats:store("kategorien")||{},extraCats:store("eigene-kategorien")||[],admin:null,appInfo:null,cmp:null,cmpErr:"",topic:"Alle",reports:null,server:null,notes:"",version:"",invite:"",inviteErr:"",
  /* Admin: Art des Speicherorts (null = wie gespeichert), Eingaben ohne Speichern, Weg zum Veröffentlichen */
  kind:null,conf:{},test:null,mirroring:false,way:store("weg")==="instance"?"instance":"mrpack",mr:null,mrFile:"",mrErr:""};
/* Beim Wechsel des Admins nichts Altes stehen lassen */
const resetAdmin=()=>Object.assign(S,{admin:null,appInfo:null,cmp:null,cmpErr:"",reports:null,kind:null,conf:{},test:null,mr:null,mrFile:"",mrErr:"",notes:"",version:""});

/* Aussehen: wird gespeichert, "system" folgt dem Betriebssystem */
const dark=matchMedia("(prefers-color-scheme:dark)");
try{Object.assign(S,JSON.parse(localStorage.getItem("look")||"{}"))}catch{}
if(!THEMES.some(t=>t[0]===S.theme))S.theme="kupfer"; if(!["system","light","dark"].includes(S.mode))S.mode="system";
function look(save){
  const [,,h,c]=THEMES.find(t=>t[0]===S.theme),r=document.documentElement;
  r.style.setProperty("--h",h);r.style.setProperty("--c",c);r.dataset.mode=S.mode==="system"?(dark.matches?"dark":"light"):S.mode;
  if(save)try{localStorage.setItem("look",JSON.stringify({theme:S.theme,mode:S.mode}))}catch{}
}
dark.addEventListener("change",()=>look()); look();

/* Kritisch gedämpfte Feder: startet immer beim aktuellen Wert und behält ihr Tempo. */
function spring(apply,response=.35){
  let x=0,v=0,to=0,raf=0,last=0; const w=2*Math.PI/response;
  const tick=t=>{const dt=Math.min((t-last)/1000,1/30);last=t;
    const d=x-to,e=Math.exp(-w*dt),k=(v+w*d)*dt; x=to+(d+k)*e; v=(v-w*k)*e;
    if(Math.abs(x-to)<.001&&Math.abs(v)<.001){x=to;v=0;raf=0;apply(x);return}
    apply(x);raf=requestAnimationFrame(tick)};
  return {get x(){return x},set(n,jump,vel){to=n;if(vel!==undefined)v=vel;if(jump||calm.matches){cancelAnimationFrame(raf);raf=0;x=n;v=0;apply(x)}else if(!raf){last=performance.now();raf=requestAnimationFrame(tick)}}};
}
/* Pixelzeichen aus dem Namen, Platzhalter für die echten Mod-Icons */
function glyph(name){
  let h=2166136261;for(const c of name)h=Math.imul(h^c.charCodeAt(0),16777619);h>>>=0;
  const hue=h%360;let r="";
  for(let y=0;y<5;y++)for(let x=0;x<3;x++)if((h>>>(y*3+x+5))&1)for(const c of new Set([x,4-x]))r+=`<rect x="${c+1}" y="${y+1}" width="1.02" height="1.02"/>`;
  return `<span class="glyph" aria-hidden="true"><svg viewBox="0 0 7 7"><rect width="7" height="7" fill="hsl(${hue} 28% 34%)"/><g fill="hsl(${hue} 48% 78%)">${r}</g></svg></span>`;
}
const logo=`<svg viewBox="0 0 8 8" aria-hidden="true"><path style="fill:oklch(.42 calc(.12*var(--c)) var(--h))" d="M0 0h8v8H0z"/><path style="fill:oklch(.84 calc(.12*var(--c)) var(--h))" d="M2 1h4v1h1v3H6v1H5v1H3V6H2V5H1V2h1z"/><path style="fill:oklch(.24 calc(.06*var(--c)) var(--h))" d="M2 3h1v1H2zM5 3h1v1H5zM3 5h2v1H3z"/></svg>`;
$("#brand").innerHTML=logo; const pack=`<span class="glyph">${logo}</span>`;


/* ---------- Texte ---------- */
const clock=t=>new Date(t*1000).toLocaleTimeString("de",{hour:"2-digit",minute:"2-digit"});
const day=t=>new Date(t*1000).toLocaleDateString("de",{day:"numeric",month:"long",year:"numeric"});
const when=t=>day(t)===day(Date.now()/1000)?`heute um ${clock(t)}`:`am ${day(t)} um ${clock(t)}`;
const mb=n=>(n/1e6).toLocaleString("de",{maximumFractionDigits:1})+" MB";
const used=()=>D.launchers.filter(l=>l.used), std=()=>used().find(l=>l.default);
const zone=a=>a.game.zone||Intl.DateTimeFormat().resolvedOptions().timeZone;
const isSetup=()=>S.role==="player"&&(!D.source||!used().length);
const DOES={instance:"Legt eine eigene Instanz „Psychose“ an.",profile:"Installiert NeoForge und legt ein eigenes Profil „Psychose“ an.",import:"Du importierst einmal eine kleine Datei, danach läuft alles von selbst.",folder:"Eigener Spielordner."};

/* ---------- Navigation und Statuszeile ---------- */
const VIEWS={player:[["home","Übersicht"],["mods","Mods"],["log","Änderungen"],["history","Verlauf"],["settings","Einstellungen"]],admin:[["publish","Veröffentlichen"],["mods","Mods"],["reports","Berichte"],["place","Speicherort"]]};
const pill=spring(y=>{const p=$(".pill");if(p)p.style.transform=`translateY(${y}px)`});
async function go(view){S.view=view;S.q="";await load();draw(true);askServer();main.scrollTop=0;main.focus({preventScroll:true})}
let navHtml="";
function nav(){
  const list=isSetup()?[["setup","Einrichtung"],["history","Verlauf"]]:VIEWS[S.role].filter(v=>!(S.role==="admin"&&(S.admin?.release||S.way==="mrpack")&&v[0]==="mods")),bad=D.problems.length+used().filter(l=>l.hint).length;
  const count={home:bad,publish:found()?.changes?.length||0,reports:S.reports?.list?.length||0};
  const h=`<span class="pill"></span>`+list.map(([id,n])=>`<button data-go="${id}" ${id===S.view?'aria-current="page"':""}>${n}${count[id]?`<span class="count">${count[id]}</span>`:""}</button>`).join("");
  if(h!==navHtml){navHtml=h;$("#nav").innerHTML=h;const b=$("[aria-current]",$("#nav"));if(b)pill.set(b.offsetTop);$(".pill").hidden=!b}
  $(".leave").hidden=S.role!=="admin";
}
/* Immer sichtbar: was der Updater gerade tut, zuletzt getan hat und als Nächstes tut. */
function status(){
  const j=D.job,e=$("#status");let kind="ok",a,b;
  if(j){kind="busy";a=j.title;b=j.step}
  else if(D.waiting){kind="wait";a=`Version ${D.waiting} wartet`;b="Wird installiert, sobald du Minecraft schließt"}
  else if(D.offline){kind="wait";a="Keine Verbindung";b=`Nächster Versuch um ${clock(D.next)}`}
  else if(D.problems.some(p=>!p.sent)){kind="bad";a="Es gibt ein Problem";b=D.problems[0].title}
  else if(!D.source){kind="wait";a="Noch nicht verbunden";b="Der Updater wartet auf deine Einladung"}
  else if(D.pending.length){kind="wait";a="Wartet auf den Import";b=`Im ${D.pending[0].name}`}
  else if(std()?.mismatch){kind="wait";a="Passt nicht zum Server";b="Einzelspieler geht trotzdem"}
  else if(!used().length){kind="wait";a="Bereit zum Einrichten";b="Wähle deine Launcher"}
  else{a="Alles aktuell";b=D.checked?`Geprüft um ${clock(D.checked)}, wieder um ${clock(D.next)}`:"Wird gleich geprüft"}
  e.dataset.kind=kind;$("b",e).textContent=a;$("small",e).textContent=b;
  const p=j&&j.total?j.done/j.total:0;$("i",e).style.transform=`scaleX(${p})`;
}
const bar=spring(x=>{const e=$("#hero .bar i");if(e)e.style.transform=`scaleX(${x})`},.6);
function step(){
  const j=D.job;status();if(!j)return;
  bar.set(j.total?j.done/j.total:0);
  const e=$("#step");if(e){e.textContent=j.step;$("#hero .bar").setAttribute("aria-valuenow",j.total?Math.round(j.done/j.total*100):0)}
  const l=$("#live-steps");if(l){l.insertAdjacentHTML("beforeend",`<li>${esc(j.step)}</li>`);l.scrollTop=l.scrollHeight}
}

/* ---------- Bausteine ---------- */
const btn=(act,label,data={},cls="")=>`<button class="btn ${cls}" data-act="${act}" ${Object.entries(data).map(([k,v])=>`data-${k}="${esc(v)}"`).join(" ")}>${esc(label)}</button>`;
const changes=items=>`<ul>${items.map(c=>`<li><span class="tag ${c.kind}">${WORD[c.kind]}</span><span>${esc(c.text)}</span></li>`).join("")}</ul>`;
const release=r=>`<article class="log"><h2>Version ${esc(r.version)}<span class="small soft">${r.time?day(r.time):""}</span></h2>${r.notes?`<p>${esc(r.notes)}</p>`:""}${changes(r.changes)}</article>`;
const seg=(key,opts,val=S[key],label="",cls="")=>`<div class="seg ${cls}" role="group" ${label?`aria-label="${label}"`:""}>${opts.map(([v,n])=>`<button type="button" data-pick="${key}" data-val="${v}" aria-pressed="${val===v}">${n}</button>`).join("")}</div>`;
const themes=()=>`<div class="list"><div class="item"><span class="grow"><h3>Helligkeit</h3></span>${seg("mode",[["system","System"],["light","Hell"],["dark","Dunkel"]])}</div>
  <div class="item" style="padding:0"><div class="themes" role="radiogroup" aria-label="Farbe">${THEMES.map(([id,n,h,c])=>`<label class="theme"><input class="sr" type="radio" name="theme" value="${id}" ${S.theme===id?"checked":""}><i style="--h:${h};--c:${c}"></i>${n}</label>`).join("")}</div></div></div>`;
const progress=()=>`<h1>${esc(D.job.title)}</h1><div class="bar" role="progressbar" aria-label="${esc(D.job.title)}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="0"><i style="transform:scaleX(${bar.x})"></i></div><p class="soft num" id="step">${esc(D.job.step)}</p><div class="row-btn"><button class="btn" data-go="history">Alle Schritte ansehen</button></div>`;
const hero=(h,p,b)=>`<div class="hero">${pack}<div id="hero">${D.job?progress():`<h1>${h}</h1><p class="sub">${p}</p><div class="row-btn">${b}</div>`}</div></div>`;
/* Karten für alles, was gerade Aufmerksamkeit braucht */
const FIX={repair:"Dateien reparieren",rollback:"Vorherige Version",disable:"Mod ausschalten"};
const problems=()=>D.problems.map(p=>`<div class="card bad"><h2>${esc(p.title)}</h2><p>${esc(p.cause)} ${esc(p.help)}</p><p class="small soft">${[p.launcher,when(p.time)].filter(Boolean).map(esc).join(", ")}</p>
  ${p.detail&&p.detail!==p.cause?`<details><summary>Technische Meldung</summary><p class="small mono">${esc(p.detail)}</p></details>`:""}
  <div class="row-btn">${p.fix?btn("fix",FIX[p.fix.do],{id:p.id},"main"):""}${p.sent?`<span class="tag add">Bericht gesendet</span>`:btn("report",p.harmless?"Trotzdem melden":"Fehler melden",{id:p.id},p.fix||p.harmless?"":"main")}${btn("dismiss","Ausblenden",{id:p.id})}</div></div>`).join("");
/* Minecraft-Server: Status und nächster Neustart in der Zeit des Spielers */
const nextRestart=g=>{
  if(!g.restarts.length)return null;
  // Uhrzeit in der Zone des Servers, der Abstand gilt dann überall
  let p;try{p=new Intl.DateTimeFormat("de",{hour:"2-digit",minute:"2-digit",hourCycle:"h23",timeZone:g.zone||undefined}).formatToParts()}catch{return null}
  const at=k=>+p.find(x=>x.type===k).value,now=at("hour")*60+at("minute");
  const left=g.restarts.map(t=>{const [h,m]=t.split(":");return (h*60+ +m-now+1440)%1440});
  return {left:Math.min(...left),since:Math.min(...left.map(l=>(1440-l)%1440))};
};
const span=m=>m<1?"jetzt":m<60?`in ${m} Min.`:`in ${Math.floor(m/60)} Std.${m%60?` ${m%60} Min.`:""}`;
const gameServer=()=>{
  const g=S.server;if(!g)return "";
  const s=g.status,r=nextRestart(g),again=!s&&r&&r.since<10;
  const state=g.loading?["wait","Wird abgefragt"]:s?["ok",`Online, ${s.online} von ${s.max} Spielern`]:again?["busy","Startet gerade neu"]:["bad","Nicht erreichbar"];
  return `<section class="sec"><h2>Server</h2><div class="list"><div class="item"><span class="dot" data-kind="${state[0]}"></span><span class="grow"><h3>${state[1]}</h3><p>${esc(g.address)}${s?.names.length?`, dabei: ${s.names.map(esc).join(", ")}`:""}</p></span>${btn("copy","Adresse kopieren",{text:g.address})}</div>
  ${r?`<div class="item"><span class="grow"><h3>Nächster Neustart ${span(r.left)}</h3><p>Täglich um ${g.restarts.join(", ")} Uhr${g.zone&&g.zone!==Intl.DateTimeFormat().resolvedOptions().timeZone?` (${esc(g.zone)})`:""}. Dabei holt sich der Server auch neue Mods.</p></span></div>`:""}</div></section>`;
};
/* Läuft neben der Anzeige her, ein Server ohne Antwort hält nichts auf. */
let asking=false;
async function askServer(){
  if(asking||S.view!=="home"||document.hidden)return;asking=true;
  try{S.server=await api.call("server");if(S.view==="home")draw()}catch{/* der nächste Versuch folgt */}finally{asking=false}
}
const appUpdate=()=>{const a=D.app_update;if(!a)return "";
  if(a.file&&a.ask)return `<div class="card"><h2>Neue Version der App: ${esc(a.version)}</h2><p>${a.failed?"Beim letzten Mal hat es nicht geklappt. ":""}Sie ist schon geladen. Zum Installieren fragt Linux nach deinem Passwort.</p><div class="row-btn">${btn("appNow","Jetzt installieren",{},"main")}</div></div>`;
  return a.file&&!a.failed?`<p class="note">Neue Version der App (${esc(a.version)}) ist geladen und wird installiert, sobald du das Fenster schließt. ${btn("appNow","Jetzt neu starten")}</p>`:
    `<div class="card warn"><h2>Neue Version der App: ${esc(a.version)}</h2><p>${a.file?"Die Installation hat beim letzten Mal nicht geklappt. Versuche es noch einmal oder lade die Datei selbst.":"Diese Installation kann sich nicht selbst erneuern. Lade die Datei bitte selbst."}</p><div class="row-btn">${a.file?btn("appNow","Noch einmal versuchen",{},"main"):""}${btn("copy","Link kopieren",{text:a.url})}</div></div>`};
const server=()=>{const l=std();return l?.mismatch?`<div class="card warn"><h2>Deine Mods passen nicht zum Server</h2><p>${esc(l.mismatch)}</p><div class="row-btn">${/Der Server braucht/.test(l.mismatch)?btn("check","Erneut prüfen"):btn("repair","Jetzt aktualisieren",{},"main")}</div></div>`:""};
const hints=()=>used().filter(l=>l.hint).map(l=>`<div class="card"><h2>${esc(l.name)} braucht kurz dich</h2><p>${esc(l.hint)}</p><div class="row-btn">${btn("open",`${l.name} öffnen`,{kind:l.kind})}</div></div>`).join("");
const pending=()=>D.pending.map(p=>`<div class="card"><h2>Noch ein Schritt im ${esc(p.name)}</h2><p>Wähle dort „Importieren“ und dann diese Datei. Sobald das geschehen ist, macht der Updater von selbst weiter${p.moving?" und schließt den Umzug ab":""}.</p>
  <p class="small mono">${esc(p.file)}</p><div class="row-btn">${btn("open",`${p.name} öffnen`,{kind:p.kind},"main")}${btn("show","Datei zeigen",{path:p.file})}${btn("cancelImport","Abbrechen",{id:p.id})}</div></div>`).join("");
const setupLabel=()=>{const n=S.picked.size,l=D.launchers.find(l=>S.picked.has(l.id));return n===1&&l?`Im ${l.name} einrichten`:n?`In ${n} Launchern einrichten`:"Launcher auswählen"};
const pickLaunchers=()=>`<div class="list">${D.launchers.filter(l=>!l.used&&!D.pending.some(p=>p.kind===l.kind)).map(l=>`<label class="item">${glyph(l.name)}<span class="grow"><h3>${esc(l.name)}</h3><p>${DOES[l.how]}</p></span><input type="checkbox" data-pickl="${l.id}" ${S.picked.has(l.id)?"checked":""}></label>`).join("")}</div>`;
const manageLaunchers=()=>{const many=D.launchers.length>1;return `<div class="list launchers">${D.launchers.map(l=>`<div class="item">${glyph(l.name)}<span class="grow"><h3>${esc(l.name)}</h3><p>${!l.used?`Gefunden, noch nicht eingerichtet. ${DOES[l.how]}`:`${l.default&&used().length>1?"Standard für „Spielen“. ":""}${l.found?`Version ${esc(l.version||"unbekannt")}${l.mismatch?", passt nicht zum Server":""}. Die Starthilfe sucht vor jedem Spielstart nach Updates.`:"Der Ordner ist nicht mehr da."}`}</p>${l.used?`<p class="mono">${esc(l.dir)}</p>`:""}</span>
  <span class="acts">${!l.used?btn("addl","Einrichten",{id:l.id}):(l.default?"":btn("std","Als Standard",{id:l.id}))+(many&&l.found?btn("move","Umziehen",{id:l.id}):"")+(l.found?btn("show","Ordner öffnen",{path:l.dir}):"")+btn("dropl","Nicht mehr nutzen",{id:l.id})}</span></div>`).join("")}</div>`};
const sw=(key,title,info)=>`<label class="item"><span class="grow"><h3>${title}</h3><p>${info}</p></span><input class="sw" type="checkbox" role="switch" data-set="${key}" ${D.settings[key]?"checked":""}></label>`;
/* Was noch nicht gespeichert ist, steht in S.conf und übersteht jedes neue Zeichnen */
const field=(k,label,info,val,extra="",id=`f-${k}`,after="")=>`<div class="item field"><label class="grow" for="${id}"><h3>${label}</h3>${info?`<p>${info}</p>`:""}</label><input id="${id}" data-conf="${k}" data-saved="${esc(val)}" type="text" value="${esc(S.conf[id]??val)}" autocomplete="off" spellcheck="false" ${extra}>${after}</div>`;
/* Art des Speicherorts, so wie er gespeichert ist */
const kindOf=a=>a.release?"gh":a.folder?"dir":!a.to||/^(github:|https:\/\/github\.com\/)/.test(a.to)?"gh":"web";
/* Das Ergebnis des gewählten Wegs */
const found=()=>S.way==="mrpack"?S.mr:S.cmp;
const head=(h,p)=>`<div class="head"><div><h1>${h}</h1><p class="sub">${p}</p></div></div>`;
/* Gefundene Änderungen, Notiz und Version, für beide Wege gleich */
function result(c,since,top){
  const gone=c.changes.filter(x=>x.kind==="remove").length,n=c.changes.length;
  return head(n===1?"Eine Änderung gefunden":n?`${n} Änderungen gefunden`:"Neue Version bereit",`${since} Hochgeladen ${c.files===1?"wird eine Datei":`werden ${c.files} Dateien`}, ${mb(c.bytes)}.`)+top+
    (n?`<div class="list" style="margin-top:1rem">${c.changes.map(x=>`<div class="item">${glyph(x.text.split(" ")[0])}<span class="grow"><h3>${esc(x.text)}</h3></span><span class="tag ${x.kind}">${WORD[x.kind]}</span></div>`).join("")}</div>`:"")+
    `${c.warnings.map(w=>`<p class="note">${esc(w)}</p>`).join("")}${gone?`<p class="note"><b>Etwas wird entfernt.</b> Bei Mods für die Weltgenerierung vorher auf dem Testserver prüfen und ein Backup machen.</p>`:""}
    <section class="sec"><h2><label for="notes">Was sollen die Spieler wissen?</label></h2><textarea id="notes">${esc(S.notes)}</textarea><p class="small soft">Die Liste der Änderungen wird automatisch angehängt.</p></section>
    <div class="row-btn"><label for="version">Version</label><input type="text" id="version" size="8" value="${esc(S.version)}">${btn("publish","Veröffentlichen",{},"main")}</div>`;
}

const PAGE={
  setup(){
    if(!D.source)return hero("Modpack verbinden","Füge die Einladung ein, die du vom Admin bekommen hast. Mehr musst du nicht eintragen.",`<form id="invite" class="invite"><input type="text" id="inv" value="${esc(S.invite)}" placeholder="Einladungscode oder Einladung" aria-label="Einladung" aria-describedby="inve" autocomplete="off" spellcheck="false"><button class="btn main">Verbinden</button></form>`)+`<p class="remove" id="inve" role="alert">${esc(S.inviteErr)}</p>${problems()}`;
    const free=D.launchers.filter(l=>!l.used&&!D.pending.some(p=>p.kind===l.kind));
    return hero("Psychose einrichten",`Version ${esc(D.pack?.version||"")} steht bereit. Deine anderen Welten und Modpacks bleiben unberührt.`,`<button class="btn main" data-act="install" ${S.picked.size?"":"disabled"}>${esc(setupLabel())}</button>`+btn("adopt","Eigenen Ordner wählen"))+
      (D.job?"":problems()+pending()+(free.length?`<section class="sec"><h2>${free.length===1?"Ein Launcher gefunden":"In welchem Launcher möchtest du spielen?"}</h2>${free.length>1?`<p class="soft">${free.length} Launcher gefunden. Du kannst später jederzeit umziehen.</p>`:""}${pickLaunchers()}</section>`:D.pending.length?"":`<p class="note">Kein Launcher gefunden. Installiere zuerst einen, zum Beispiel Prism, oder wähle deinen Spielordner selbst aus.</p>`));
  },
  home(){
    const s=std(),r=D.pack?.changelog[0],multi=used().length>1;
    const play=`<button class="btn main" data-act="play">Spielen</button>${multi?`<select data-sel="default" aria-label="Starten in">${used().map(l=>`<option value="${l.id}" ${l.default?"selected":""}>${esc(l.name)}</option>`).join("")}</select>`:""}`;
    const v=esc(s.version||"unbekannt");
    const top=D.waiting?hero("Update wartet auf Spielende",`Version ${esc(D.waiting)} wird installiert, sobald du Minecraft schließt.`,""):
      D.offline?hero("Du kannst spielen",`Version ${v} ist installiert. ${esc(D.offline)}`,play+btn("check","Erneut prüfen")):
      hero("Bereit zum Spielen",`Version ${v} ist installiert und startet im ${esc(s.name)}. ${s.skipped?"Du bist zurückgegangen, das nächste Update kommt wieder automatisch.":"Updates kommen automatisch."}`,play);
    return top+appUpdate()+gameServer()+server()+problems()+hints()+pending()+(r?`<section class="sec"><h2>Zuletzt geändert</h2>${release(r)}</section>`:"");
  },
  mods:()=>`<div class="head"><div><h1>Mods</h1><p class="sub">${S.role==="admin"?"Kategorien gelten für alle Spieler, ab der nächsten Veröffentlichung.":"Mods aus dem Pack bleiben automatisch aktuell. Eigene Mods fasst der Updater nie an."}</p></div></div>
    <div class="tools"><input type="search" id="q" placeholder="Mods suchen" aria-label="Mods suchen" value="${esc(S.q)}">${seg("side",[["all","Alle"],["client","Client"],["server","Server"]])}
    <select data-sel="sort" aria-label="Sortierung">${[["cat","Nach Kategorie"],["name","Nach Name"],["size","Nach Größe"]].map(([v,n])=>`<option value="${v}" ${S.sort===v?"selected":""}>${n}</option>`).join("")}</select></div>
    <div class="chips" id="chips"></div><div id="mods"></div>
    <section class="sec"><h2>${S.role==="admin"?"Mod zum Pack hinzufügen":"Eigene Mod hinzufügen"}</h2><div class="drop" id="drop"><span class="soft">JAR-Datei hierher ziehen${S.role==="admin"?", sie kommt in deine Instanz":""}</span>${btn("pickJar","Datei wählen")}</div></section>`,
  log:()=>`<div class="head"><h1>Änderungen</h1></div>${D.pack?.changelog.map(release).join("")||`<p class="empty">Noch keine Version geladen.</p>`}`,
  history(){
    const j=D.job,days=[...new Set(S.history.map(e=>day(e.time)))];
    return `<div class="head"><div><h1>Verlauf</h1><p class="sub">Alles, was der Updater auf deinem Computer gemacht hat.</p></div>${btn("check","Jetzt prüfen")}</div>
    ${j?`<div class="card"><h2>Läuft gerade: ${esc(j.title)}</h2><ol class="steps num" id="live-steps" tabindex="0" aria-label="Schritte">${j.steps.map(s=>`<li>${esc(s)}</li>`).join("")}</ol></div>`:""}
    ${days.map(d=>`<div class="group"><h2>${d}</h2></div><div class="list">${S.history.filter(e=>day(e.time)===d).map(e=>`<details class="item event"><summary><span class="soft num">${clock(e.time)}</span><span class="grow"><h3 class="${e.error?"remove":""}">${esc(e.title)}</h3><p>${esc(e.launcher)}${e.lines.length?`${e.launcher?", ":""}${e.lines.length===1?"eine Einzelheit":`${e.lines.length} Einzelheiten`}`:""}</p></span></summary><ul class="small">${e.lines.map(l=>`<li>${esc(l)}</li>`).join("")}</ul></details>`).join("")}</div>`).join("")||`<p class="empty">Noch nichts passiert.</p>`}`;
  },
  settings(){const prev=std().previous,back=used().some(l=>l.skipped);
    return `<div class="head"><h1>Einstellungen</h1></div><section><h2 style="margin-bottom:.75rem">Aussehen</h2>${themes()}</section>
    <section class="sec"><h2>Launcher</h2>${manageLaunchers()}<p class="small soft" style="margin-top:.6rem">Mods werden nur einmal geladen und überall aktuell gehalten. Welten gehören zum jeweiligen Launcher.</p><div class="row-btn">${btn("adopt","Eigenen Ordner hinzufügen")}</div></section>
    <section class="sec"><h2>Updates</h2><div class="list">${sw("background","Im Hintergrund aktuell halten","Startet mit dem Computer und prüft alle 30 Minuten. Ausgeschaltet beendet sich die App beim Schließen, dann wird vor jedem Spielstart geprüft.")}${sw("notify","Benachrichtigen","Nach jedem Update und wenn etwas nicht klappt.")}</div></section>
    <section class="sec"><h2>Hilfe</h2><div class="list"><div class="item"><span class="grow"><h3>Feedback geben</h3><p>Ein Wunsch, ein Lob oder etwas, das nicht klappt. Geht direkt an den Admin.</p></span>${btn("feedback","Schreiben")}</div><div class="item"><span class="grow"><h3>Dateien reparieren</h3><p>Prüft alle Dateien des Packs und lädt beschädigte neu.</p></span>${btn("repair","Reparieren")}</div>
    ${back||prev?`<div class="item"><span class="grow"><h3>Vorherige Version</h3><p>${back?`Version ${esc(std().version)} bleibt, bis eine neuere erscheint.`:`Zurück zu ${esc(prev)}. Auf den Server kommst du damit vielleicht nicht.`}</p></span>${back?btn("repair","Neueste Version"):btn("rollback",`Zurück zu ${prev}`)}</div>`:""}
    <div class="item"><span class="grow"><h3>Modpack</h3><p class="mono">${esc(D.source)}</p></span>${btn("source","Ändern")}</div></div></section><button class="ver" data-act="ver">Psychose Updater ${esc(D.app)}</button>`},
  publish(){
    const a=S.admin,c=S.cmp;if(!a)return `<p class="empty">Lädt</p>`;
    const src=a.sources.find(s=>s.dir===a.source);
    const from=`<div class="list"><div class="item"><span class="grow"><h3><label for="src">Quelle</label></h3><p class="mono">${esc(a.source||"Keine Instanz mit Mods gefunden")}</p></span><select id="src" data-sel="source">${a.sources.map(s=>`<option value="${esc(s.dir)}" ${s.dir===a.source?"selected":""}>${esc(s.name)}, ${esc(s.launcher)}, ${s.mods} Mods</option>`).join("")}${a.source&&!src?`<option selected>Eigener Ordner</option>`:""}</select>${btn("srcFolder","Anderer Ordner")}</div></div>`;
    if(D.job)return hero("","","");
    if(a.release)return head("Neue Version herausgeben",`Aktuell ist ${D.pack?`Version ${esc(D.pack.version)}`:"noch nichts geladen"}.`)+`<ol class="howto"><li>Modpack im Launcher als <b>.mrpack</b> exportieren, zum Beispiel in Prism oder der Modrinth App. Mods, config und die Serverliste <span class="mono">servers.dat</span> mit auswählen.</li><li>Auf GitHub ein neues Release anlegen und die Datei anhängen. Der Text dort ist der Changelog.</li><li>Fertig. Alle Apps holen sich das neueste Release, auch Alpha und Beta. Der Server beim nächsten Neustart.</li></ol>${a.unknown?.length?`<p class="note"><b>Nicht bei Modrinth veröffentlicht:</b> ${esc(a.unknown.join(", "))}. Mods sind Programme und laufen bei allen Spielern. Liefere sie nur mit, wenn du der Quelle vertraust.</p>`:""}<p class="note">Das Repo ist öffentlich. Prüfe vorher, dass in den Configs keine Passwörter oder Tokens stehen.</p><div class="row-btn">${btn("copy","Adresse für neue Releases kopieren",{text:`https://github.com/${a.to.replace(/^release:|^https:\/\/github\.com\/|\/releases$/g,"")}/releases/new`},"main")}${btn("check","Jetzt prüfen")}</div>`;
    const mr=S.way==="mrpack",ways=seg("way",[["mrpack",".mrpack-Datei (empfohlen)"],["instance","Aus einer Instanz"]],S.way,"Weg zum Veröffentlichen","big ways");
    if(!a.to||!(a.token||a.folder))return head("Fast fertig",`Trage noch ein, wo das Modpack liegen soll. ${mr?"Danach kannst du deine .mrpack hochladen.":"Danach vergleicht der Updater von selbst."}`)+ways+(mr?"":from)+`<div class="row-btn"><button class="btn main" data-go="place">Speicherort eintragen</button></div>`;
    const now=D.pack?`Version ${esc(D.pack.version)}`:"noch nichts";
    if(mr){
      const file=`<div class="list"><div class="item"><span class="grow"><h3>Gewählte Datei</h3><p class="mono">${esc(S.mrFile)}</p></span><span class="acts">${btn("packAgain","Neu prüfen")}${btn("pickPack","Andere Datei")}</span></div></div>`,m=S.mr;
      if(S.mrErr)return ways+head("Das hat nicht geklappt",esc(S.mrErr))+file;
      if(!m)return ways+(S.mrFile?head("Prüfe die Datei","")+file:head("Neue Version herausgeben",`Aktuell ist ${now} veröffentlicht.`)+
        `<ol class="howto"><li>Modpack im Launcher als <b>.mrpack</b> exportieren, zum Beispiel in Prism oder der Modrinth App. Mods, config und die Serverliste <span class="mono">servers.dat</span> mit auswählen.</li><li>Die Datei hier wählen. Du siehst zuerst alle Änderungen.</li><li>Veröffentlichen. Alle Apps und der Server holen sich die neue Version.</li></ol><div class="row-btn">${btn("pickPack",".mrpack-Datei wählen",{},"main")}</div>`);
      if(m.unchanged)return ways+head("Alles veröffentlicht",`Diese Datei entspricht genau der aktuellen ${now}.`)+file;
      return ways+result(m,m.previous?`Verglichen mit Version ${esc(m.previous)}.`:"Erste Veröffentlichung.",file);
    }
    if(S.cmpErr)return ways+head("Vergleich hat nicht geklappt",esc(S.cmpErr))+from+`<div class="row-btn">${btn("compare","Noch einmal",{},"main")}</div>`;
    if(!c)return ways+head("Vergleiche","")+from;
    if(c.unknown)return ways+head(c.unknown.length===1?"Eine Mod ist unbekannt":`${c.unknown.length} Mods sind unbekannt`,"Diese Dateien gibt es nicht bei Modrinth. Entscheide einmal, der Updater merkt es sich auch für neue Versionen.")+`<div class="list">${c.unknown.map(f=>`<div class="item">${glyph(f)}<span class="grow"><h3>${esc(f)}</h3></span><span class="acts">${btn("rule","Nicht mitliefern",{file:f,do:"ignore"})}${btn("rule","Link angeben",{file:f,do:"url"})}${btn("rule","Selbst hochladen",{file:f,do:"host"})}</span></div>`).join("")}</div><p class="small soft" style="margin-top:.6rem">Selbst hochladen nur, wenn der Autor es erlaubt.</p><section class="sec">${from}</section>`;
    if(c.unchanged)return ways+head("Alles veröffentlicht",`Deine Instanz entspricht genau der aktuellen ${now}.`)+from+`<div class="row-btn">${btn("compare","Noch einmal vergleichen")}</div>`;
    return ways+result(c,c.previous?`Verglichen mit Version ${esc(c.previous)}.`:"Erste Veröffentlichung.",from);
  },
  reports(){
    const r=S.reports;if(!r)return `<p class="empty">Lädt</p>`;
    return `<div class="head"><div><h1>Berichte</h1><p class="sub">Feedback und Fehlerberichte, die Spieler dir geschickt haben. Zugangsdaten und Benutzernamen sind schon entfernt.</p></div></div>`+
      (r.err?`<p class="note">${esc(r.err)}</p>`:r.off?`<p class="note">Trage unter Speicherort die Adresse eures Minecraft-Servers ein und führe dort den Update-Befehl aus. Danach kommen Berichte über den Minecraft-Port an. Bis dahin bekommen Spieler eine Datei, die sie dir selbst schicken können.</p>`:
      r.list.length?topics(r.list)+`<div class="list">${r.list.filter(x=>S.topic==="Alle"||topicOf(x)===S.topic).map(x=>`<div class="item"><span class="grow"><h3>${esc(x.title)}</h3><p>${esc([x.from,when(x.time),x.cause].filter(Boolean).join(", "))}</p></span><span class="acts">${btn("readReport","Ansehen",{id:x.id})}${btn("doneReport","Erledigt",{id:x.id})}</span></div>`).join("")}</div>`:`<p class="empty">Keine offenen Berichte.</p>`);
  },
  place(){
    const a=S.admin;if(!a)return `<p class="empty">Lädt</p>`;
    const copy=(t,h,p)=>`<div class="item"><span class="grow"><h3>${h}</h3><p>${p}</p><p class="mono">${esc(t)}</p></span>${btn("copy","Kopieren",{text:t})}</div>`;
    const was=kindOf(a),kind=S.kind||was,same=kind===was;
    /* Jede Art hat eigene Felder, sonst wandert eine alte Adresse mit */
    const to=same?(kind==="gh"?a.to.replace(/^release:(?!.*:\/\/)/,""):a.to):"",stored=same&&a.token;
    const full=kind!=="gh"||(same&&!!a.to&&!a.release);
    const secret=(label,info)=>field("token",label,stored?"Ist gespeichert und mit deinem Code verschlüsselt.":info,"",`type="password" placeholder="${stored?"Unverändert":""}"`,`f-token-${kind}`);
    const addr=(label,info,hint)=>field("to",label,info,to,`placeholder="${hint}"`,`f-to-${kind}`);
    const place=kind==="gh"?addr("Adresse","besitzer/repo: Das Modpack liegt als Release auf GitHub. Mit github:besitzer/repo lädt die App selbst hoch.","besitzer/repo")+secret("Zugang",full?"GitHub-Token mit Schreibrecht.":"GitHub-Token mit Schreibrecht. Nur nötig, um Pakete der App zu verteilen."):
      kind==="web"?addr("Adresse","Unter dieser Adresse läuft „psychose serve“.","https://pack.example.de")+secret("Zugangstoken","Der Wert von PSYCHOSE_TOKEN, mit dem „psychose serve“ läuft."):
      addr("Öffentliche Adresse","Unter ihr ist der Inhalt des Ordners erreichbar.","https://example.de/pack")+field("folder","Ordner","Hier legt die App alle Dateien ab.",a.folder||"","","f-folder",`<button class="btn" type="button" data-act="pickDir">Ordner wählen</button>`);
    const help={gh:"Du brauchst nichts als ein öffentliches Repo auf GitHub.",web:"Das kann jeder Server sein. Er muss nicht der Minecraft-Server sein, er steht für sich, so wie GitHub.",dir:"Für jeden Webserver, Webspace oder ein NAS. Er muss nicht der Minecraft-Server sein. Lade nach jedem Veröffentlichen den Inhalt des Ordners dorthin hoch, <b>latest.json zuletzt</b>. Ist der Ordner schon der Webordner, entfällt das."}[kind];
    const t=S.test;
    return `<div class="head"><div><h1>Speicherort</h1><p class="sub">Von hier laden alle Spieler und der Server das Modpack.</p></div></div>
    ${a.invite?`<div class="list">${a.preset?copy(a.preset.code,"Einladungscode",`Gilt nur für Apps mit dieser Config-Datei: ${esc(a.preset.file)}`):""}<div class="item"><span class="grow"><h3>${a.preset?"Neuer Code":"Kurzer Einladungscode"}</h3><p>${a.preset?"Erzeugt Code und Config-Datei neu. Neue Spieler brauchen dann auch die neue Datei.":"Erzeugt einen Code und eine verschlüsselte Config-Datei. Sie kommt neben das Programm oder fest in die App."}</p></span>${btn("preset","Erzeugen")}</div>${copy(a.invite,a.preset?"Lange Einladung":"Einladung für Spieler","Funktioniert mit jeder App, auch ohne Config-Datei.")}${copy(a.server,"Befehl für den Minecraft-Server","Vor dem Serverstart ausführen. Gleicht die Mods ab und richtet den Empfang von Feedback und Fehlerberichten ein.")}</div>`:""}
    <form id="conf" novalidate><section class="sec"><h2>Wo liegt das Modpack?</h2>${seg("kind",[["gh","GitHub"],["web","Eigener Server"],["dir","Ordner / SFTP"]],kind,"Wo liegt das Modpack?","big")}
    <p class="soft help">${help}</p><div class="list">${place}</div>
    <div class="row-btn"><button class="btn main">Speichern</button><button class="btn" type="button" data-act="test" ${t?.busy||!a.to?"disabled":""}>${t?.busy?"Wird getestet":"Verbindung testen"}</button></div>
    <p class="small soft" id="unsaved" hidden>Speichere zuerst, getestet wird der gespeicherte Speicherort.</p>
    <div role="status">${t&&!t.busy?`<p class="result ${t.ok?"ok":"bad"}"><span aria-hidden="true">${t.ok?"✓":"✕"}</span><span><b>${t.ok?"Verbindung klappt.":"Verbindung klappt nicht."}</b> ${esc(t.text)}</span></p>`:""}</div></section>
    ${full?`<p class="note">„Inhalt“, „Minecraft-Server“ und „Eigener Server für Berichte“ gelten nur, wenn du aus der Instanz veröffentlichst. Bei einer .mrpack kommt das aus dem Pack, genau wie die Kategorien der Mods (<span class="mono">servers.dat</span>, <span class="mono">config/psychose-regeln.toml</span>).</p>
    <section class="sec"><h2>Inhalt</h2><div class="list">
    ${field("minecraft","Minecraft","",a.minecraft)}${field("neoforge","NeoForge","Wird aus dem Launcher übernommen, wenn möglich.",a.neoforge)}
    ${field("include","Mitliefern","Ordner neben den Mods, mit Komma getrennt.",a.include.join(", "))}${field("exclude","Nie mitliefern","",a.exclude.join(", "))}</div></section>
    <section class="sec"><h2>Minecraft-Server</h2><div class="list">
    ${field("game.address","Adresse","Kommt bei allen in die Serverliste. Mit Port, wenn er nicht 25565 ist. Die Adresse ist im Pack öffentlich lesbar.",a.game.address,'placeholder="mc.example.de"')}${field("game.name","Name","So heißt er in der Serverliste.",a.game.name,'placeholder="Psychose"')}
    ${field("game.restarts","Tägliche Neustarts",`Uhrzeiten mit Komma, zum Beispiel 04:00, 16:00. Zeitzone: ${esc(zone(a))}`,a.game.restarts.join(", "))}</div><p class="small soft" style="margin-top:.6rem">Gilt ab der nächsten Veröffentlichung.</p></section>
    <section class="sec"><h2>Eigener Server für Berichte</h2><div class="list">${field("reports","Server für Berichte","Normalerweise leer lassen: Berichte kommen über euren Minecraft-Server an. Nur mit „psychose serve“ ausfüllen.",a.reports||"")}
    ${field("reports_token","Zugang dafür","","",`type="password"`)}</div></section>
    <section class="sec"><h2>Discord</h2><div class="list">${field("discord","Webhook",a.discord?"Ist gespeichert. Jede neue Version wird dort gemeldet.":"Meldet jede neue Version in eurem Kanal. In Discord unter Kanal bearbeiten, Integrationen.","",`type="password" placeholder="${a.discord?"Unverändert":""}"`)}</div>${a.discord?`<div class="row-btn">${btn("discordOff","Discord abschalten").replace("<button",'<button type="button"')}</div>`:""}</section>
    <div class="row-btn"><button class="btn main">Speichern</button></div>`:""}</form>
    ${players(a,copy)}
    <p class="note"><b>Schlüssel sichern.</b> Ohne diese Datei und deinen Code kann niemand mehr Updates veröffentlichen: <span class="mono">${esc(a.key_file)}</span></p><div class="row-btn">${btn("show","Schlüssel zeigen",{path:a.key_file})}</div>`;
  }
};

/* App und Serverprogramm: Bei GitHub-Releases liegen sie schon dort, sonst lassen sie sich mitnehmen. */
function players(a,copy){
  const i=S.appInfo,names={windows:"Windows",linux:"Linux (AppImage)",deb:"Linux (deb)"},srv={linux:"Linux",windows:"Windows"};
  const links=(l,n,title,info)=>Object.entries(l||{}).filter(([,u])=>u).map(([os,u])=>copy(u,`${title} für ${n[os]||esc(os)}`,info)).join("");
  return `<section class="sec"><h2>App für die Spieler</h2><div class="list"><div class="item"><span class="grow"><h3>${i?.version?`Version ${esc(i.version)} ist verteilt`:"Neue Versionen kommen von selbst"}</h3><p>${a.release?"Normalerweise nichts zu tun: Alle Apps holen sich neue Versionen selbst von GitHub. Nur eigene Pakete wählst du hier.":"Apps und Server suchen neue Versionen bei GitHub und auf deinem Speicherort. Übernimmst du sie, braucht niemand mehr GitHub."} Als eigene Pakete gehen „-setup.exe“, „.AppImage“ und „.deb“.</p></span><span class="acts">${a.release?"":`<button class="btn" data-act="mirror" ${S.mirroring?"disabled":""}>${S.mirroring?"Wird übernommen":"Von GitHub übernehmen"}</button>`}${btn("appPublish","Dateien wählen")}</span></div>
  ${links(i?.links,names,"App","Zum Weitergeben an neue Spieler.")}
  ${i?.server?`<div class="item"><span class="grow"><h3>Serverprogramm Version ${esc(i.server)}</h3><p>Für den Minecraft-Server.</p></span></div>`:""}${links(i?.server_links,srv,"Serverprogramm","Auf dem Minecraft-Server herunterladen.")}</div></section>`;
}

/* Ersatz für die Systembenachrichtigung: lässt sich nach rechts wegwischen. */
function toast(title,text){
  $("#toasts").innerHTML=`<div class="toast">${pack}<div><h3>${esc(title)}</h3><p class="soft">${esc(text)}</p><div class="acts"><button class="btn" data-shut>Schließen</button></div></div></div>`;
  say(`${title}. ${text}`);
  const t=$(".toast"),out=innerWidth>500?420:innerWidth;let timer=0,grab=null,gone=false;
  const x=spring(v=>{t.style.transform=`translateX(${v}px)`;if(gone&&v>out-8)t.remove()},.38);
  const shut=v=>{gone=true;clearTimeout(timer);x.set(out,false,v)},wait=()=>{clearTimeout(timer);timer=setTimeout(shut,9000)};
  x.set(out,true);x.set(0);wait();
  t.onpointerenter=()=>clearTimeout(timer);t.onpointerleave=()=>{if(!gone&&!grab)wait()};
  t.addEventListener("focusin",()=>clearTimeout(timer));t.addEventListener("focusout",()=>{if(!gone)wait()});
  $("[data-shut]",t).onclick=()=>shut();
  t.onpointerdown=e=>{if(!e.target.closest("button"))grab={at:e.clientX-x.x,on:false,h:[[e.clientX,e.timeStamp]],from:e.clientX}};
  t.onpointermove=e=>{if(!grab)return;if(!grab.on){if(Math.abs(e.clientX-grab.from)<6)return;grab.on=true;t.setPointerCapture(e.pointerId)}
    grab.h.push([e.clientX,e.timeStamp]);grab.h=grab.h.slice(-5);const d=e.clientX-grab.at;x.set(d<0?d*140/(140-d*.55)*.55:d,true)};
  t.onpointerup=t.onpointercancel=()=>{const g=grab;grab=null;if(!g||!g.on)return;const a=g.h[0],b=g.h[g.h.length-1],v=(b[0]-a[0])/Math.max(1,b[1]-a[1])*1000;
    x.x+v*.2>out*.4?shut(v):(x.set(0,false,v),wait())};
}

/* ---------- Laden und Zeichnen ---------- */
async function load(){
  D=await api.call("state");
  if(!S.picked)S.picked=new Set(D.launchers.filter((l,_,a)=>!l.used&&a.length===1).map(l=>l.id));
  for(const id of S.picked)if(!D.launchers.some(l=>l.id===id&&!l.used))S.picked.delete(id);
  if(isSetup()&&S.view!=="history")S.view="setup"; else if(!isSetup()&&S.view==="setup")S.view="home";
  if(S.view==="mods")S.mods=await api.call("mods");
  if(S.view==="history")S.history=await api.call("history");
}
let last="";
/* Zeichnet nur neu, wenn sich etwas geändert hat, und behält Fokus, Cursor und Scrollposition. */
function draw(force){
  nav();status();
  const html=PAGE[S.view]();
  if(html===last&&!force){if(S.view==="mods")mods();return}
  const f=document.activeElement,key=f&&main.contains(f)?selector(f):"",sel=f?.selectionStart,open=[...main.querySelectorAll("details[open]")].map(d=>$("summary",d).textContent),fresh=force||!last;
  last=html;main.innerHTML=`<div class="page ${fresh?"in":""}">${html}</div>`;
  for(const d of main.querySelectorAll("details"))if(open.includes($("summary",d).textContent))d.open=true;
  if(S.view==="mods")mods();
  const n=key&&$(key,main);if(n&&n!==document.activeElement){n.focus({preventScroll:true});try{n.setSelectionRange(sel,sel)}catch{}}
  const l=$("#live-steps");if(l)l.scrollTop=l.scrollHeight;
  if(S.view==="place")unsaved();
  if(D.job)bar.set(D.job.total?D.job.done/D.job.total:0,true);
}
/* Der Test gilt dem gespeicherten Stand, mit offenen Eingaben wäre er irreführend */
function unsaved(){
  const f=$("#conf");if(!f)return;
  const dirty=(S.kind&&S.kind!==kindOf(S.admin))||[...f.querySelectorAll("[data-conf]")].some(i=>i.value!==i.dataset.saved);
  $("[data-act=test]",f).disabled=dirty||!S.admin.to||!!S.test?.busy;$("#unsaved",f).hidden=!dirty;
}
function selector(e){
  if(e.id)return `#${CSS.escape(e.id)}`;
  const d=Object.entries(e.dataset);return d.length?d.map(([k,v])=>`[data-${k}="${CSS.escape(v)}"]`).join(""):e.name?`[name="${e.name}"][value="${CSS.escape(e.value)}"]`:"";
}
let loading=null,again=false;
/* Viele Meldungen auf einmal führen nur zu einer Abfrage. */
function refresh(){
  if(loading){again=true;return loading}
  return loading=(async()=>{do{again=false;await load();draw();if(!S.server)askServer()}while(again)})().catch(fail).finally(()=>{loading=null;if(again)refresh()}); // eine Meldung kurz vor Schluss ginge sonst verloren
}
const say=t=>{$("#live").textContent="";requestAnimationFrame(()=>$("#live").textContent=t)};
const msg=e=>typeof e==="string"?e:e?.message||String(e);
function fail(e){toast("Das hat nicht geklappt",msg(e))}
/* Aufruf mit sofort sichtbarer Rückmeldung */
async function call(name,args,b){
  if(b)b.disabled=true;
  try{return await api.call(name,args)}finally{if(b)b.disabled=false;refresh()}
}

function mods(){
  const cat=m=>S.role==="admin"?m.adminCat||m.category:S.myCats[m.name]||m.category;
  const cats=["Alle",...new Set([...S.mods.map(cat),...S.extraCats])];
  $("#chips").innerHTML=cats.map(c=>`<button class="chip" data-cat="${esc(c)}" aria-pressed="${S.cat===c}">${esc(c)}</button>`).join("")+(S.naming?`<input type="text" id="newcat" maxlength="24" placeholder="Name, dann Enter" aria-label="Name der Kategorie">`:`<button class="chip" data-act="newcat">Neue Kategorie</button>`);
  const hit=S.mods.filter(m=>(S.role!=="admin"||!m.own)&&(S.side==="all"||m.side==="both"||m.side===S.side)&&(S.cat==="Alle"||cat(m)===S.cat)&&m.name.toLowerCase().includes(S.q.trim().toLowerCase()))
    .sort((a,b)=>S.sort==="size"?(b.size||0)-(a.size||0):S.sort==="cat"?cat(a).localeCompare(cat(b),"de")||a.name.localeCompare(b.name,"de"):a.name.localeCompare(b.name,"de"));
  const row=m=>{const i=S.mods.indexOf(m);return `<div class="item">${glyph(m.name)}<span class="grow"><h3>${esc(m.name)}</h3><p>${[m.version,m.own?"Deine Mod":SIDE[m.side],m.known===false?"nicht bei Modrinth":"",m.size?mb(m.size):m.side==="server"?"":m.on?"":"nicht geladen"].filter(Boolean).map(esc).join(", ")}</p></span>
    <select class="hide-s small" data-cats="${i}" aria-label="Kategorie von ${esc(m.name)}">${cats.slice(1).map(c=>`<option ${c===cat(m)?"selected":""}>${esc(c)}</option>`).join("")}</select>
    ${S.role==="admin"||!(m.own||m.optional)?"":`<input class="sw" type="checkbox" role="switch" data-mod="${i}" aria-label="${esc(m.name)} aktiv" ${m.on?"checked":""} ${D.job?"disabled":""}>`}</div>`};
  const groups=S.sort==="cat"?[...new Set(hit.map(cat))].map(c=>[c,hit.filter(m=>cat(m)===c)]):[[S.cat,hit]];
  $("#mods").innerHTML=hit.length?groups.map(([c,l])=>`<div class="group"><h2>${esc(c)}</h2><span class="soft num">${l.length}</span></div><div class="list">${l.map(row).join("")}</div>`).join(""):`<p class="empty">Keine Mod passt zu dieser Auswahl.</p>`;
}
async function addFiles(files){
  if(!files.length)return;
  try{const r=await call(S.role==="admin"?"admin_add":"own_add",{files});S.cmp=null;toast(r.added.length===1?"Mod hinzugefügt":`${r.added.length} Mods hinzugefügt`,r.warning||r.added.join(", "))}catch(e){fail(e)}
}

/* ---------- Dialoge ---------- */
function dialog(html,label){
  $("dialog")?.close();
  const d=document.createElement("dialog");d.setAttribute("aria-label",label);d.innerHTML=html;document.body.append(d);
  d.addEventListener("close",()=>d.remove());d.addEventListener("click",e=>{if(e.target.closest("[data-close]"))d.close()});
  d.showModal();return d;
}
const CLOSE=`<button class="btn" type="button" data-close>Abbrechen</button>`;
/* Zeigt den Bericht vor dem Senden vollständig an. */
async function reportDialog(id){
  const p=D.problems.find(p=>p.id===id);if(!p)return;
  const d=dialog(`<form><h2>Fehler melden</h2><p class="soft">${esc(p.title)}. Der Bericht geht erst an den Admin, wenn du auf Senden klickst.</p>
    <label class="stack">Dein Name (freiwillig)<input type="text" name="name" maxlength="40" value="${esc(store("name")||"")}"></label>
    <label class="stack">Was hast du gerade gemacht? (freiwillig)<textarea name="note" maxlength="2000"></textarea><span class="small soft num" id="left"></span></label>
    <details><summary>Genau das wird gesendet</summary><textarea class="mono small" id="preview" readonly aria-label="Inhalt des Berichts"></textarea></details>
    <p class="small soft">Zugangsdaten, dein Benutzername und IP-Adressen sind entfernt.</p><p class="remove" role="alert" id="rerr"></p>
    <div class="row-btn">${CLOSE}<button class="btn main">Senden</button></div></form>`,"Fehler melden");
  sender(d,f=>["report",{id,name:f.name.value,note:f.note.value}],{id},"Bericht gesendet","Danke, der Admin kann jetzt nachsehen.");
}
/* Feedback beginnt mit seiner Kategorie, alles andere sind Fehlerberichte */
const topicOf=x=>TOPICS.find(t=>(x.title||"").startsWith(`${t}, `))||"Fehler";
const topics=l=>{const have=["Alle",...new Set(l.map(topicOf))];if(!have.includes(S.topic))S.topic="Alle";
  return have.length<3?"":`<div class="chips">${have.map(t=>`<button class="chip" data-topic="${t}" aria-pressed="${S.topic===t}">${t}</button>`).join("")}</div>`};
const TOPICS=["Server","Modpack","Updater","Launcher","Sonstiges"];
const KINDS=[["wish","Wunsch"],["praise","Lob"],["problem","Problem"]];
function feedbackDialog(){
  const d=dialog(`<form><h2>Feedback geben</h2><label class="stack">Worum geht es?<select name="topic">${TOPICS.map(t=>`<option>${t}</option>`).join("")}</select></label><fieldset class="kinds"><legend class="sr">Art</legend>${KINDS.map(([v,n],i)=>`<label><input type="radio" name="kind" value="${v}" ${i?"":"checked"}>${n}</label>`).join("")}</fieldset>
    <label class="stack">Deine Nachricht<textarea name="note" maxlength="2000" required></textarea><span class="small soft num" id="left"></span></label>
    <label class="stack">Dein Name (freiwillig)<input type="text" name="name" maxlength="40" value="${esc(store("name")||"")}"></label>
    <label id="flog" hidden><input type="checkbox" name="log"> Log von Minecraft mitschicken, das hilft beim Suchen</label>
    <details><summary>Genau das wird gesendet</summary><textarea class="mono small" id="preview" readonly aria-label="Inhalt der Nachricht"></textarea></details>
    <p class="remove" role="alert" id="rerr"></p><div class="row-btn">${CLOSE}<button class="btn main">Senden</button></div></form>`,"Feedback geben");
  sender(d,f=>{const kind=f.kind.value;$("#flog",d).hidden=kind!=="problem";return ["feedback",{topic:f.topic.value,kind,name:f.name.value,note:f.note.value,log:f.log.checked}]},{},"Feedback gesendet","Danke, der Admin hat deine Nachricht.");
}
/* Vorschau halten und genau diesen Text senden */
function sender(d,ask,extra,title,thanks){
  const f=$("form",d),build=async()=>{const [cmd,a]=ask(f);return $("#preview",d).value=(await api.call(cmd,a)).text};
  const left=()=>$("#left",d).textContent=`${f.note.value.length} von ${f.note.maxLength} Zeichen`;left();
  let t=0;f.oninput=()=>{left();ask(f);clearTimeout(t);t=setTimeout(()=>build().catch(()=>{}),350)};
  f.onsubmit=async e=>{e.preventDefault();const b=$(".main",f);b.disabled=true;b.textContent="Wird gesendet";clearTimeout(t);store("name",f.name.value);
    try{
      const text=await build(),[cmd,a]=ask(f),r=await api.call(cmd,{...a,...extra,text});
      if(r.sent){d.close();toast(title,thanks)}
      else{d.innerHTML=`<h2>Nachricht liegt bereit</h2><p>${esc(r.why)} Schick dem Admin bitte diese Datei, zum Beispiel über Discord.</p><p class="small mono">${esc(r.file)}</p><div class="row-btn"><button class="btn" data-close>Schließen</button><button class="btn main" id="rshow">Datei zeigen</button></div>`;$("#rshow",d).onclick=()=>api.show(r.file).catch(fail)}
      refresh();
    }catch(x){$("#rerr",d).textContent=msg(x);b.disabled=false;b.textContent="Senden"}};
  build().catch(x=>$("#rerr",d).textContent=msg(x));
}
function moveDialog(from){
  const a=D.launchers.find(l=>l.id===from),opt=(k,t,i,on=true)=>`<label class="item"><span class="grow"><h3>${t}</h3>${i?`<p>${i}</p>`:""}</span><input class="sw" type="checkbox" role="switch" name="${k}" ${on?"checked":""}></label>`;
  const d=dialog(`<form><h2>Vom ${esc(a.name)} umziehen</h2><p class="soft">Es wird kopiert und geprüft, erst danach wird gewechselt.</p>
    <div class="list"><label class="item"><span class="grow"><h3>Neuer Launcher</h3></span><select name="to">${D.launchers.filter(l=>l.id!==from).map(l=>`<option value="${l.id}">${esc(l.name)}</option>`).join("")}</select></label></div>
    <div class="list">${opt("worlds","Welten und Karten","Gleichnamige Welten im Ziel werden nicht überschrieben.")}${opt("settings","Einstellungen","Tastenbelegung, Grafik, Serverliste und geänderte Configs.")}${opt("mods","Eigene Mods","")}${opt("screenshots","Screenshots","")}</div>
    <div class="list">${opt("keep","Alte Instanz weiter aktualisieren","Sonst bleibt sie als Sicherung liegen.",false)}</div>
    <div class="row-btn">${CLOSE}<button class="btn main">Umziehen</button></div></form>`,"Umziehen");
  $("form",d).onsubmit=async e=>{e.preventDefault();const f=e.target,v=k=>f[k].checked,to=f.to.value,name=D.launchers.find(l=>l.id===to).name;d.close();
    try{const r=await call("move",{from,to,what:{worlds:v("worlds"),settings:v("settings"),mods:v("mods"),screenshots:v("screenshots")},keep:v("keep")});
      if(r.import)importNext(r.import);else toast("Umzug abgeschlossen",`Psychose startet ab jetzt im ${name}.${r.skipped.length?` ${r.skipped.length} Dinge gab es dort schon, sie stehen im Verlauf.`:""}`)}catch(x){fail(x)}};
}
/* Import-Launcher: Datei zeigen und Launcher öffnen, den Rest erkennt der Updater selbst. */
async function importNext(list){
  if(!list.length)return;
  toast("Noch ein Schritt",`Importiere die Datei im ${list[0].name}. Danach geht es von selbst weiter.`);
  try{await api.show(list[0].file);await api.call("open_launcher",{kind:list[0].kind})}catch{/* die Karte zeigt den Weg von Hand */}
}
/* Versteckter Zugang: fünfmal auf die Versionszeile klicken oder Strg+Umschalt+A. */
let taps=0,tapTimer=0;
function askCode(){
  if($("dialog"))return;
  const first=!D.admin;
  const d=dialog(`<form><h2>${first?"Admin einrichten":"Code eingeben"}</h2>${first?`<p class="soft">Auf diesem Gerät gibt es noch keinen Admin-Schlüssel. Lege einen an oder übernimm deine Schlüsseldatei. Der Code schützt sie, er braucht mindestens 8 Zeichen.</p>`:""}
    <input class="code" type="password" autocomplete="off" aria-label="Code" aria-describedby="cde"><p class="small remove" id="cde" role="alert"></p>${api.demo?`<p class="small soft">Demo-Code im Prototyp: 1234</p>`:""}
    <div class="row-btn">${CLOSE}${first?`<button class="btn" value="import">Datei übernehmen</button>`:""}<button class="btn main" value="go">${first?"Neu anlegen":"Weiter"}</button></div></form>`,"Admin");
  const i=$("input",d);i.focus();
  $("form",d).onsubmit=async e=>{e.preventDefault();const b=e.submitter||$(".main",d);b.disabled=true;$("#cde",d).textContent="";
    try{
      if(!first)await api.call("admin_unlock",{code:i.value});
      else if(b.value==="import"){const [file]=await api.pick("key");if(!file)return;await api.call("admin_import",{code:i.value,file})}
      else await api.call("admin_create",{code:i.value});
      d.close();S.role="admin";S.view="publish";resetAdmin();await go("publish");adminLoad(true);
    }catch(x){i.value="";i.focus();$("#cde",d).textContent=msg(x)}finally{b.disabled=false}};
}
async function adminLoad(compare){
  try{
    S.admin=await api.call("admin_status");draw();
    api.call("admin_reports").then(r=>S.reports=r,e=>S.reports={err:msg(e)}).then(()=>S.role==="admin"&&draw());
    api.call("admin_app").then(r=>S.appInfo=r,()=>{}).then(()=>S.role==="admin"&&draw());
    if(compare&&S.way==="instance"&&S.admin.source&&S.admin.to&&!S.admin.release&&(S.admin.token||S.admin.folder))await runCompare();
  }catch(e){fail(e)}
}
async function runCompare(){
  S.cmp=null;S.cmpErr="";
  try{S.cmp=await api.call("admin_compare");S.version=S.cmp.next||""}catch(e){S.cmpErr=msg(e)}
  await refresh();
}

async function runPack(file){
  Object.assign(S,{mrFile:file,mr:null,mrErr:""});draw();
  try{S.mr=await api.call("admin_pack",{file});S.version=S.mr.next||""}catch(e){S.mrErr=msg(e)}
  await refresh();
}

/* ---------- Aktionen ---------- */
const ACT={
  install:async b=>{const r=await call("setup",{ids:[...S.picked]},b);if(!isSetup()&&S.view==="setup")S.view="home";if(r.import.length)importNext(r.import);else toast("Fertig eingerichtet","Ab jetzt läuft alles von selbst.");askServer()},
  addl:async b=>{const r=await call("setup",{ids:[b.dataset.id]},b);importNext(r.import)},
  adopt:async()=>{const [dir]=await api.pick("folder");if(dir){await call("adopt",{dir});toast("Ordner übernommen","Deine Welten, Einstellungen und eigenen Mods sind geblieben.")}},
  source:()=>{const d=dialog(`<form><h2>Modpack ändern</h2><p class="soft">Füge die neue Einladung vom Admin ein. Sie gilt für alle Launcher.</p><input type="text" name="inv" class="wide" aria-label="Einladung" autocomplete="off"><p class="remove small" role="alert"></p><div class="row-btn">${CLOSE}<button class="btn main">Verbinden</button></div></form>`,"Modpack ändern");
    $("form",d).onsubmit=async e=>{e.preventDefault();const b=$(".main",d);b.disabled=true;try{await call("source",{invite:e.target.inv.value});d.close()}catch(x){$("[role=alert]",d).textContent=msg(x);b.disabled=false}}},
  check:async b=>{await call("check",{},b);if(!D.offline)say("Geprüft")},
  play:async b=>{b.textContent="Wird geöffnet";const r=await call("play",{},b);if(!r.direct)toast(`${r.name} ist offen`,"Wähle dort Psychose und starte das Spiel.");setTimeout(()=>draw(true),1500)},
  repair:async b=>{const r=await call("repair",{},b);toast("Alles geprüft",r.changed?`${r.changed} Dateien wurden ersetzt.`:"Alle Dateien sind in Ordnung.")},
  rollback:async b=>{const r=await call("rollback",{},b);toast(`Zurück auf Version ${r.version}`,"Deine Welten und Einstellungen sind geblieben.")},
  fix:b=>call("problem_fix",{id:b.dataset.id},b).then(()=>toast("Erledigt","Starte das Spiel noch einmal.")),
  dismiss:b=>call("problem_dismiss",{id:b.dataset.id},b), report:b=>reportDialog(b.dataset.id),
  std:b=>call("default",{id:b.dataset.id},b), move:b=>moveDialog(b.dataset.id),
  dropl:b=>{const l=D.launchers.find(l=>l.id===b.dataset.id),d=dialog(`<h2>${esc(l.name)} nicht mehr nutzen?</h2><p>Psychose bekommt dort keine Updates mehr. Die Instanz mit deinen Welten bleibt liegen.</p><div class="row-btn">${CLOSE}<button class="btn main" id="ok">Nicht mehr nutzen</button></div>`,"Launcher entfernen");$("#ok",d).onclick=()=>{d.close();call("drop",{id:l.id}).catch(fail)}},
  open:b=>api.call("open_launcher",{kind:b.dataset.kind}), show:b=>api.show(b.dataset.path), cancelImport:b=>call("cancel_import",{id:b.dataset.id},b),
  pickJar:async()=>addFiles(await api.pick("jar")),
  ver:()=>{clearTimeout(tapTimer);tapTimer=setTimeout(()=>taps=0,1500);if(++taps>=5){taps=0;askCode()}},
  leave:()=>{S.role="player";resetAdmin();api.call("admin_lock").catch(()=>{});return go("home")},
  newcat:()=>{S.naming=true;mods();$("#newcat").focus()},
  copy:async b=>{const t=b.textContent;if(t==="Kopiert")return;await navigator.clipboard.writeText(b.dataset.text);b.textContent="Kopiert";setTimeout(()=>b.textContent=t,1500)},
  compare:()=>runCompare(),
  pickPack:async()=>{const [file]=await api.pick("mrpack");if(file)await runPack(file)},
  packAgain:()=>runPack(S.mrFile),
  pickDir:async()=>{const [dir]=await api.pick("folder");if(!dir)return;S.conf["f-folder"]=dir;const i=$("#f-folder");if(i)i.value=dir;unsaved()},
  test:async()=>{S.test={busy:true};draw();
    try{S.test=await api.call("admin_test")}catch(e){S.test={ok:false,text:msg(e)}}
    draw();say(`${S.test.ok?"Verbindung klappt":"Verbindung klappt nicht"}. ${S.test.text}`)},
  mirror:async()=>{S.mirroring=true;draw();
    try{const r=await call("admin_mirror",{}),got=[r.app&&`App ${r.app}`,r.server&&`Serverprogramm ${r.server}`].filter(Boolean);
      if(got.length)toast("Übernommen",`${got.join(" und ")} ${got.length===1?"liegt":"liegen"} jetzt auf deinem Speicherort.${S.admin.folder?" Lade den Ordner noch hoch.":""}`);else toast("Nichts Neues","Auf deinem Speicherort liegt schon die neueste Version.");
      await adminLoad()}finally{S.mirroring=false;draw()}},
  srcFolder:async()=>{const [source]=await api.pick("folder");if(source){await api.call("admin_config",{source});await adminLoad(true)}},
  rule:async b=>{const {file,do:action}=b.dataset;
    if(action!=="url"){await api.call("admin_rule",{file,action});return runCompare()}
    const d=dialog(`<form><h2>Link zu ${esc(file)}</h2><p class="soft">Direkter Download-Link, der bei allen Spielern funktioniert.</p><input type="text" name="url" class="wide" aria-label="Link" placeholder="https://…"><p class="remove small" role="alert"></p><div class="row-btn">${CLOSE}<button class="btn main">Übernehmen</button></div></form>`,"Link");
    $("form",d).onsubmit=async e=>{e.preventDefault();try{await api.call("admin_rule",{file,action,url:e.target.url.value.trim()});d.close();runCompare()}catch(x){$("[role=alert]",d).textContent=msg(x)}}},
  publish:async b=>{
    /* Schlägt es fehl, bleibt alles stehen für den nächsten Versuch */
    const r=await call("admin_publish",{version:S.version,notes:S.notes,...(S.way==="mrpack"?{file:S.mr.file||S.mrFile}:{})},b);
    Object.assign(S,{cmp:null,mr:null,mrFile:"",notes:""});
    toast(`Version ${r.version} ist veröffentlicht`,`${S.admin.folder?"Lade jetzt den Inhalt des Ordners hoch, latest.json zuletzt. Ist er schon der Webordner, ist nichts zu tun.":"Alle Spieler bekommen sie automatisch."}${r.discord?` In Discord kam nichts an: ${r.discord}.`:""}`);await adminLoad(true)},
  feedback:()=>feedbackDialog(), appNow:async b=>{b.disabled=true;await api.updateApp()},
  preset:async b=>{await call("admin_preset",{},b);toast("Code und Config-Datei sind fertig","Der Code steht oben zum Kopieren.");await adminLoad()},
  appPublish:async b=>{const files=await api.pick("app");if(!files.length)return;const r=await call("admin_app_publish",{files},b);toast(`App ${r.version} ist verteilt`,"Alle Spieler bekommen sie automatisch.");await adminLoad()},
  discordOff:async b=>{await call("admin_config",{discord_off:true},b);await adminLoad()},
  readReport:async b=>{const {text}=await api.call("admin_report",{id:b.dataset.id});dialog(`<h2>Bericht</h2><textarea class="mono small tall" readonly aria-label="Bericht">${esc(text)}</textarea><div class="row-btn"><button class="btn main" data-close>Schließen</button></div>`,"Bericht").classList.add("wide")},
  doneReport:async b=>{await api.call("admin_report_done",{id:b.dataset.id});S.reports=await api.call("admin_reports");draw()}
};
document.addEventListener("click",e=>{
  const b=e.target.closest("button");if(!b)return;const d=b.dataset;
  if(d.act)Promise.resolve().then(()=>ACT[d.act](b)).catch(fail);
  else if(d.go)go(d.go).catch(fail);
  else if(d.cat){S.cat=d.cat;mods()}
  else if(d.topic){S.topic=d.topic;draw(true)}
  else if(d.pick==="kind"){S.kind=d.val;S.test=null;draw()}
  else if(d.pick==="way"){S.way=d.val;store("weg",d.val);S.version=found()?.next||"";draw();if(d.val==="instance"&&!S.cmp&&!S.cmpErr)adminLoad(true)}
  else if(d.pick){S[d.pick]=d.val;b.parentNode.querySelectorAll("button").forEach(x=>x.setAttribute("aria-pressed",x===b));if(d.pick==="mode")look(true);else mods()}
});
document.addEventListener("submit",e=>{
  if(e.target.id==="invite"){e.preventDefault();const b=$("button",e.target);S.inviteErr="";call("source",{invite:S.invite},b).then(async()=>{
    // Bei genau einem Launcher gibt es nichts zu fragen
    await load();if(isSetup()&&S.picked.size===1){draw();await ACT.install()}}).catch(x=>{S.inviteErr=msg(x);draw()})}
  if(e.target.id==="conf"){e.preventDefault();const v={},b=e.submitter||$(".main",e.target),kind=S.kind||kindOf(S.admin);
    for(const i of e.target.querySelectorAll("[data-conf]"))v[i.dataset.conf]=/clude$/.test(i.dataset.conf)?i.value.split(",").map(x=>x.trim()).filter(Boolean):i.value;
    const list=x=>x.split(",").map(x=>x.trim()).filter(Boolean),g=k=>{const x=v["game."+k];delete v["game."+k];return x.trim()};
    if("game.address" in v)v.game={address:g("address"),name:g("name"),restarts:list(g("restarts")).map(t=>t.replace(/^(\d):/,"0$1:")),zone:zone(S.admin)};
    /* „pack.example.de/x“ hielte der Updater sonst für ein GitHub-Repo */
    v.to=v.to.trim();
    if(kind!=="gh"&&!/^(https?:\/\/|github:)/i.test(v.to))return fail("Die Adresse muss mit https:// beginnen.");
    if(kind==="dir"&&!v.folder.trim())return fail("Wähle noch den Ordner.");
    v.folder=kind==="dir"?v.folder.trim():"";
    b.disabled=true;
    api.call("admin_config",v).then(()=>{toast("Gespeichert",v.token?"Der Zugang ist mit deinem Code verschlüsselt.":"Die Änderungen gelten ab sofort.");Object.assign(S,{kind:null,conf:{},test:null,cmp:null,cmpErr:"",mr:null,mrFile:"",mrErr:""});last="";return adminLoad(true)}).catch(fail).finally(()=>b.disabled=false)}
});
document.addEventListener("input",e=>{const t=e.target;if(t.id==="q"){S.q=t.value;mods()}if(t.id==="notes")S.notes=t.value;if(t.id==="version")S.version=t.value;if(t.id==="inv")S.invite=t.value;
  if(t.dataset.conf){if(t.value===t.dataset.saved)delete S.conf[t.id];else S.conf[t.id]=t.value;unsaved()}});
document.addEventListener("change",e=>{const t=e.target,d=t.dataset;
  if(t.name==="theme"){S.theme=t.value;look(true)}
  else if(d.pickl){S.picked[t.checked?"add":"delete"](d.pickl);const m=$("[data-act=install]");m.textContent=setupLabel();m.disabled=!S.picked.size}
  else if(d.set)call("settings",{[d.set]:t.checked}).catch(fail)
  else if(d.mod){const m=S.mods[d.mod],on=t.checked;call(m.own?"own_toggle":"option",m.own?{path:m.path,on}:{name:m.name,on}).catch(x=>{t.checked=!on;fail(x)})}
  else if(d.cats){const m=S.mods[d.cats];
    if(S.role==="admin"){m.adminCat=t.value;api.call("admin_category",{path:m.path,category:t.value}).catch(fail)}else{S.myCats[m.name]=t.value;store("kategorien",S.myCats)}mods()}
  else if(d.sel==="sort"){S.sort=t.value;mods()}
  else if(d.sel==="default")call("default",{id:t.value}).catch(fail)
  else if(d.sel==="source")api.call("admin_config",{source:t.value}).then(()=>adminLoad(true)).catch(fail)});
document.addEventListener("keydown",e=>{if(e.ctrlKey&&e.shiftKey&&e.key.toLowerCase()==="a"&&S.role!=="admin"){e.preventDefault();askCode();return}
  if(e.target.id!=="newcat")return;
  if(e.key==="Enter"){const n=e.target.value.trim();S.naming=false;if(n&&n!=="Alle"&&!S.extraCats.includes(n)){S.extraCats.push(n);store("eigene-kategorien",S.extraCats)}mods()}
  if(e.key==="Escape"){S.naming=false;mods()}});
for(const t of ["dragover","drop"])document.addEventListener(t,e=>e.preventDefault());
api.drop((kind,paths)=>{const z=$("#drop");if(!z)return;z.classList.toggle("over",kind==="over");if(kind==="drop")addFiles(paths)});
/* Fehler in der Anzeige gehen denselben Weg wie andere Probleme. */
let reported=false;
function broken(e){if(reported)return;reported=true;api.call("ui_error",{text:e?.stack||String(e)}).catch(()=>{})}
addEventListener("error",e=>broken(e.error||e.message));addEventListener("unhandledrejection",e=>broken(e.reason));
$("#status").onclick=()=>go(isSetup()||S.role==="player"?"history":S.view).catch(fail);
api.listen(e=>{
  if(e.type==="step"){if(D?.job){Object.assign(D.job,{step:e.text,done:e.done,total:e.total});D.job.steps.push(e.text);step()}else refresh()}
  else if(e.type==="changed")refresh();
  else if(e.type==="notice"&&document.hasFocus())toast(e.title,e.text);
});
refresh().then(askServer);
/* Uhrzeiten und „läuft noch“ stimmen auch, wenn das Fenster lange offen war. */
setInterval(()=>{if(!document.hidden){refresh();askServer()}},30000);document.addEventListener("visibilitychange",()=>{if(!document.hidden){refresh();askServer()}});
