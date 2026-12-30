const $=(s,r=document)=>r.querySelector(s), main=$("#main");
const esc=s=>String(s).replace(/[&<>"']/g,c=>`&#${c.charCodeAt(0)};`);
const calm=matchMedia("(prefers-reduced-motion:reduce)");
const WORD={add:"Neu",change:"Aktualisiert",remove:"Entfernt"}, SIDE={both:"Client und Server",client:"Nur Client",server:"Nur Server"};
const S={role:"player",view:"setup",state:"setup",picked:new Set(["prism"]),used:new Set(["prism"]),launcher:"prism",theme:"kupfer",mode:"system",q:"",side:"all",cat:"Alle",sort:"cat",cats:[],busy:false,
  prog:null,background:true,notify:true,srv:true,rollback:false,published:false,notes:"Create Deco bringt neue Baublöcke. Tectonic ist raus, bereits erkundete Gebiete bleiben erhalten."};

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

const VIEWS={player:[["home","Übersicht"],["mods","Mods"],["log","Änderungen"],["settings","Einstellungen"]],admin:[["publish","Veröffentlichen"],["mods","Mods"],["log","Änderungen"],["server","Server"]]};
const pill=spring(y=>{const p=$(".pill");if(p)p.style.transform=`translateY(${y}px)`});
function go(view){S.view=view;draw();main.scrollTop=0;main.focus({preventScroll:true})}
function nav(){
  const list=S.state==="setup"&&S.role==="player"?[["setup","Einrichtung"]]:VIEWS[S.role], i=list.findIndex(v=>v[0]===S.view);
  $("#nav").innerHTML=`<span class="pill"></span>`+list.map(([id,n])=>{
    const c=id==="publish"&&!S.published?PUBLISH.length:0;
    return `<button data-go="${id}" ${id===S.view?'aria-current="page"':""}>${n}${c?`<span class="count">${c}</span>`:""}</button>`}).join("");
  const b=$("[aria-current]",$("#nav")); if(b)pill.set(b.offsetTop); $(".pill").hidden=i<0;
  $(".leave").hidden=S.role!=="admin";
  $("#demo").value=S.state;
}
const changes=items=>`<ul>${items.map(([k,t])=>`<li><span class="tag ${k}">${WORD[k]}</span><span>${esc(t)}</span></li>`).join("")}</ul>`;
const release=r=>`<article class="log"><h2>Version ${r.v}<span class="small soft">${r.date}</span></h2><p>${esc(r.text)}</p>${changes(r.items)}</article>`;
const sw=(key,title,info)=>`<label class="item"><span class="grow"><h3>${title}</h3><p>${info}</p></span><input class="sw" type="checkbox" role="switch" data-set="${key}" ${S[key]?"checked":""}></label>`;
const seg=(key,opts)=>`<div class="seg" role="group">${opts.map(([v,n])=>`<button data-pick="${key}" data-val="${v}" aria-pressed="${S[key]===v}">${n}</button>`).join("")}</div>`;
const nameOf=id=>LAUNCHERS.find(l=>l.id===id).name, launcherName=()=>nameOf(S.launcher);
const setupLabel=()=>S.picked.size===1?`In ${nameOf([...S.picked][0])} einrichten`:S.picked.size?`In ${S.picked.size} Launchern einrichten`:"Launcher auswählen";
const pickLaunchers=()=>`<div class="list">${LAUNCHERS.map(l=>`<label class="item">${glyph(l.name)}<span class="grow"><h3>${l.name}</h3><p>${l.id==="prism"?"Zuletzt benutzt. ":""}${l.info}</p></span><input type="checkbox" data-pickl="${l.id}" ${S.picked.has(l.id)?"checked":""}></label>`).join("")}</div>`;
const manageLaunchers=()=>`<div class="list">${[...LAUNCHERS].sort((a,b)=>S.used.has(b.id)-S.used.has(a.id)).map(l=>{const on=S.used.has(l.id),std=l.id===S.launcher;
  return `<div class="item">${glyph(l.name)}<span class="grow"><h3>${l.name}</h3><p>${!on?"Gefunden, Psychose ist hier nicht eingerichtet.":(std?"Standard für „Spielen“. ":"Eingerichtet. ")+l.info}</p></span><span class="acts">${!on?`<button class="btn" data-act="addl" data-id="${l.id}">Einrichten</button>`:
    (std?"":`<button class="btn" data-act="std" data-id="${l.id}">Als Standard</button>`)+`<button class="btn" data-act="move" data-id="${l.id}">Umziehen</button>`+(S.used.size>1?`<button class="btn" data-act="dropl" data-id="${l.id}">Nicht mehr nutzen</button>`:"")}</span></div>`}).join("")}</div>`;
const themes=()=>`<div class="list"><div class="item"><span class="grow"><h3>Helligkeit</h3></span>${seg("mode",[["system","System"],["light","Hell"],["dark","Dunkel"]])}</div>
  <div class="item" style="padding:0"><div class="themes" role="radiogroup" aria-label="Farbe">${THEMES.map(([id,n,h,c])=>`<label class="theme"><input class="sr" type="radio" name="theme" value="${id}" ${S.theme===id?"checked":""}><i style="--h:${h};--c:${c}"></i>${n}</label>`).join("")}</div></div></div>`;
const hero=(h,p,b)=>`<div class="hero">${pack}<div id="hero">${S.prog?progress():`<h1>${h}</h1><p class="sub">${p}</p><div class="row-btn">${b}</div>`}</div></div>`;
const bar=spring(x=>{const e=$("#hero .bar i");if(e)e.style.transform=`scaleX(${x})`},.6);
const progress=()=>`<h1>${S.prog.title}</h1><div class="bar" role="progressbar" aria-label="${S.prog.title}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.round(S.prog.i/S.prog.steps.length*100)}"><i style="transform:scaleX(${bar.x})"></i></div><p class="soft num" id="step">${S.prog.steps[Math.max(0,S.prog.i-1)]}</p>${S.prog.cancel?`<div class="row-btn"><button class="btn" data-act="cancel">Abbrechen</button></div>`:""}`;

const PAGE={
  setup:()=>hero("Psychose einrichten","Wähle einen oder mehrere Launcher. Psychose bekommt dort jeweils eine eigene Instanz, deine anderen Welten und Modpacks bleiben unberührt.",`<button class="btn main" data-act="install" ${S.picked.size?"":"disabled"}>${setupLabel()}</button>`)
    +`<section class="sec"><h2>${LAUNCHERS.length} Launcher gefunden</h2>${pickLaunchers()}<div class="row-btn"><button class="btn" disabled>Anderen Ordner wählen</button></div></section>`,
  home:()=>{
    const r=RELEASES[0],where=S.used.size>1?`<select data-sel="launcher" aria-label="Starten in">${LAUNCHERS.filter(l=>S.used.has(l.id)).map(l=>`<option value="${l.id}" ${l.id===S.launcher?"selected":""}>${l.name}</option>`).join("")}</select>`:"",play=`<button class="btn main" data-act="play">Spielen</button>${where}`;
    const top=S.state==="waiting"?hero("Update wartet auf Spielende",`Version ${r.v} ist geladen und wird installiert, sobald du Minecraft schließt.`,`<button class="btn" data-act="closed">Minecraft schließen (Demo)</button>`)
      :S.state==="offline"?hero("Du bist offline","Updates lassen sich gerade nicht prüfen. Du kannst mit der installierten Version 4.1 spielen.",`${play}<button class="btn" data-act="retry">Erneut prüfen</button>`)
      :hero("Bereit zum Spielen",`Version ${r.v} ist installiert und startet in ${launcherName()}. Updates kommen automatisch.`,play);
    return top+`<section class="sec"><h2>${S.state==="waiting"||S.prog?"Das ändert sich":"Zuletzt geändert"}</h2>${release(S.state==="offline"?RELEASES[1]:r)}</section>`},
  mods:()=>`<div class="head"><div><h1>Mods</h1><p class="sub">${S.role==="admin"?"Kategorien gelten für alle Spieler.":"Mods aus dem Pack bleiben automatisch aktuell. Eigene Mods fasst der Updater nie an."}</p></div></div>
    <div class="tools"><input type="search" id="q" placeholder="Mods suchen" aria-label="Mods suchen" value="${esc(S.q)}">${seg("side",[["all","Alle"],["client","Client"],["server","Server"]])}
    <select data-sel="sort" aria-label="Sortierung">${[["cat","Nach Kategorie"],["name","Nach Name"],["size","Nach Größe"]].map(([v,n])=>`<option value="${v}" ${S.sort===v?"selected":""}>${n}</option>`).join("")}</select></div>
    <div class="chips" id="chips"></div><div id="mods"></div>
    <section class="sec"><h2>${S.role==="admin"?"Mod zum Pack hinzufügen":"Eigene Mod hinzufügen"}</h2><div class="drop" id="drop"><span class="soft">JAR-Datei hierher ziehen</span><label class="btn">Datei wählen<input class="sr" id="file" type="file" accept=".jar" multiple></label></div><p class="small remove" id="err" role="alert"></p></section>`,
  log:()=>`<div class="head"><h1>Änderungen</h1></div>${RELEASES.map(release).join("")}`,
  settings:()=>`<div class="head"><h1>Einstellungen</h1></div><section><h2 style="margin-bottom:.75rem">Aussehen</h2>${themes()}</section>
    <section class="sec"><h2>Launcher</h2>${manageLaunchers()}<p class="small soft" style="margin-top:.6rem">Mods werden nur einmal geladen und überall aktuell gehalten. Welten gehören zum jeweiligen Launcher.</p></section>
    <section class="sec"><h2>Updates</h2><div class="list">${sw("background","Mit dem Computer starten","Hält Psychose im Hintergrund aktuell. Sonst wird beim Öffnen aktualisiert.")}${sw("notify","Benachrichtigen","Nach jedem Update, mit Link zu den Änderungen.")}</div></section>
    <section class="sec"><h2>Hilfe</h2><div class="list"><div class="item"><span class="grow"><h3>Dateien reparieren</h3><p>Prüft alle Pack-Dateien und lädt beschädigte neu.</p></span><button class="btn" data-act="repair">Reparieren</button></div>
    <div class="item"><span class="grow"><h3>Vorherige Version</h3><p>${S.rollback?"Version 4.1 wird beim nächsten Start verwendet.":"Zurück zu 4.1, falls etwas nicht läuft."}</p></span><button class="btn" data-act="rollback">${S.rollback?"Rückgängig":"Zurück zu 4.1"}</button></div></div></section><button class="ver" data-act="ver">Psychose Updater, Prototyp</button>`,
  publish:()=>S.published?hero("Version 4.3 ist veröffentlicht","Alle Spieler bekommen das Update beim nächsten Start. Der Server übernimmt es beim nächsten Neustart.",`<button class="btn" data-act="undo">Veröffentlichung zurückziehen</button>`)
    :`<div class="head"><div><h1>4 Änderungen gefunden</h1><p class="sub">Verglichen mit Version 4.2. Quelle ist deine Instanz „Psychose S4 Dev“ in Prism.</p></div><button class="btn" disabled>Quelle ändern</button></div>
    <div class="list">${PUBLISH.map(([k,n,i])=>`<div class="item">${glyph(n)}<span class="grow"><h3>${n}</h3><p>${i}</p></span><span class="tag ${k}">${WORD[k]}</span></div>`).join("")}</div>
    <p class="note"><b>Tectonic wird entfernt.</b> Mods für die Weltgenerierung vorher auf dem Testserver prüfen und ein Backup machen.</p>
    <section class="sec"><h2><label for="notes">Was sollen die Spieler wissen?</label></h2><textarea id="notes">${esc(S.notes)}</textarea><p class="small soft">Die Liste der Mods wird automatisch angehängt.</p></section>
    <div class="list sec">${sw("srv","Server mit aktualisieren","Nur Server-Mods und gemeinsame Mods, beim nächsten Neustart.")}</div>
    <div class="row-btn"><button class="btn main" data-act="publish">Version 4.3 veröffentlichen</button></div>`,
  server:()=>{const n=s=>MODS.filter(m=>m.kind!=="own"&&(m.side==="both"||m.side===s)).length;
    return `<div class="head"><div><h1>Server</h1><p class="sub">Client und Server werden aus derselben Modliste gebaut.</p></div></div><div class="list">
    <div class="item"><span class="grow"><h3>Server-Ordner</h3><p>Automatisch erkannt: /srv/psychose-s4</p></span><span class="tag add">Verbunden</span></div>
    <div class="item"><span class="grow"><h3>Mods auf dem Server</h3><p>Reine Client-Mods werden weggelassen.</p></span><b class="num">${n("server")}</b></div>
    <div class="item"><span class="grow"><h3>Mods beim Spieler</h3><p>Reine Server-Mods werden weggelassen.</p></span><b class="num">${n("client")}</b></div>
    ${sw("srv","Automatisch abgleichen","Backup, dann Update beim nächsten Neustart.")}</div>`}
};
function draw(){nav();main.innerHTML=`<div class="page">${PAGE[S.view]()}</div>`;if(S.view==="mods")mods()}

function mods(){
  const cats=["Alle",...new Set([...MODS.map(m=>m.cat),...S.cats])];
  $("#chips").innerHTML=cats.map(c=>`<button class="chip" data-cat="${esc(c)}" aria-pressed="${S.cat===c}">${esc(c)}</button>`).join("")+(S.naming?`<input type="text" id="newcat" maxlength="24" placeholder="Name, dann Enter" aria-label="Name der Kategorie">`:`<button class="chip" data-act="newcat">Neue Kategorie</button>`);
  const hit=MODS.filter(m=>(S.side==="all"||m.side==="both"||m.side===S.side)&&(S.cat==="Alle"||m.cat===S.cat)&&m.name.toLowerCase().includes(S.q.trim().toLowerCase()))
    .sort((a,b)=>S.sort==="size"?b.size-a.size:S.sort==="cat"?a.cat.localeCompare(b.cat,"de")||a.name.localeCompare(b.name,"de"):a.name.localeCompare(b.name,"de"));
  const row=m=>`<div class="item">${glyph(m.name)}<span class="grow"><h3>${esc(m.name)}</h3><p>${esc(m.version)}, ${SIDE[m.side]}, ${m.size.toLocaleString("de",{maximumFractionDigits:1})} MB</p></span>
    <select class="hide-s small" data-move="${MODS.indexOf(m)}" aria-label="Kategorie von ${esc(m.name)}">${cats.slice(1).map(c=>`<option ${c===m.cat?"selected":""}>${esc(c)}</option>`).join("")}</select>
    ${m.kind==="pack"?"":`<input class="sw" type="checkbox" role="switch" data-mod="${MODS.indexOf(m)}" aria-label="${esc(m.name)} aktiv" ${m.on?"checked":""}>`}</div>`;
  const groups=S.sort==="cat"?[...new Set(hit.map(m=>m.cat))].map(c=>[c,hit.filter(m=>m.cat===c)]):[[S.cat,hit]];
  $("#mods").innerHTML=hit.length?groups.map(([c,l])=>`<div class="group"><h2>${esc(c)}</h2><span class="soft num">${l.length}</span></div><div class="list">${l.map(row).join("")}</div>`).join(""):`<p class="empty">Keine Mod passt zu dieser Auswahl.</p>`;
}
function addFiles(files){
  const bad=[];
  for(const f of files){if(!/\.jar$/i.test(f.name)){bad.push(f.name);continue}
    MODS.push({name:f.name.replace(/\.jar$/i,""),cat:S.role==="admin"?"Komfort":"Eigene",side:S.role==="admin"?"both":"client",version:"Lokale Datei",size:f.size/1e6,kind:S.role==="admin"?"pack":"own",on:true})}
  S.q="";S.cat="Alle";S.side="all";draw();
  if(bad.length)$("#err").textContent=`${bad.join(", ")} ist keine JAR-Datei.`;
  if(files.length>bad.length)say("Mod hinzugefügt");
}
const say=t=>{$("#live").textContent="";requestAnimationFrame(()=>$("#live").textContent=t)};

let job=0;
/* Läuft unabhängig von der offenen Seite weiter. */
function run(title,steps,done,cancel){
  const id=++job;S.busy=true;S.prog={title,steps,i:0,cancel};bar.set(0,true);draw();
  if(S.view==="setup")$(".page>.sec").hidden=true;
  const next=()=>{if(id!==job)return;const p=S.prog;if(p.i===steps.length){stop();done();return}
    p.i++;bar.set(p.i/steps.length);const e=$("#step");if(e){e.textContent=steps[p.i-1];$("#hero .bar").setAttribute("aria-valuenow",Math.round(p.i/steps.length*100))}setTimeout(next,600)};
  next();
}
const stop=()=>{job++;S.busy=false;S.prog=null};
function autoUpdate(){
  run("Version 4.2 wird installiert",["Lese Modliste von Version 4.2","Vergleiche mit deinen Dateien","Lade Create, 1 von 4","Lade Create Aeronautics, 2 von 4","Lade Epic Knights, 3 von 4","Lade Create Propulsion Simulated, 4 von 4","Entferne Bossesrise, 1 von 5","Ersetze Create, 2 von 5","Installiere Create Propulsion Simulated, 5 von 5"],()=>{
    S.state="ready";if(S.view==="home")draw();else nav();
    if(S.notify)toast("Psychose ist auf Version 4.2",S.used.size>1?`Aktualisiert in ${S.used.size} Launchern. Create Propulsion Simulated ist neu.`:"Create Propulsion Simulated ist neu, 3 Mods wurden aktualisiert.")});
}
/* Ersatz für die Systembenachrichtigung: lässt sich nach rechts wegwischen. */
function toast(title,text){
  $("#toasts").innerHTML=`<div class="toast">${pack}<div><h3>${title}</h3><p class="soft">${text}</p><div class="acts"><button class="btn" data-new>Was ist neu</button><button class="btn" data-shut>Schließen</button></div></div></div>`;
  say(`${title}. ${text}`);
  const t=$(".toast"),out=innerWidth>500?420:innerWidth;let timer=0,grab=null,gone=false;
  const x=spring(v=>{t.style.transform=`translateX(${v}px)`;if(gone&&v>out-8)t.remove()},.38);
  const shut=v=>{gone=true;clearTimeout(timer);x.set(out,false,v)},wait=()=>{clearTimeout(timer);timer=setTimeout(shut,9000)};
  x.set(out,true);x.set(0);wait();
  t.onpointerenter=()=>clearTimeout(timer);t.onpointerleave=()=>{if(!gone&&!grab)wait()};
  t.addEventListener("focusin",()=>clearTimeout(timer));t.addEventListener("focusout",()=>{if(!gone)wait()});
  $("[data-shut]",t).onclick=()=>shut();$("[data-new]",t).onclick=()=>{shut();if(S.role==="player"&&S.state!=="setup")go("log")};
  t.onpointerdown=e=>{if(!e.target.closest("button"))grab={at:e.clientX-x.x,on:false,h:[[e.clientX,e.timeStamp]],from:e.clientX}};
  t.onpointermove=e=>{if(!grab)return;if(!grab.on){if(Math.abs(e.clientX-grab.from)<6)return;grab.on=true;t.setPointerCapture(e.pointerId)}
    grab.h.push([e.clientX,e.timeStamp]);grab.h=grab.h.slice(-5);const d=e.clientX-grab.at;x.set(d<0?d*140/(140-d*.55)*.55:d,true)};
  t.onpointerup=t.onpointercancel=()=>{const g=grab;grab=null;if(!g||!g.on)return;const a=g.h[0],b=g.h[g.h.length-1],v=(b[0]-a[0])/Math.max(1,b[1]-a[1])*1000;
    x.x+v*.2>out*.4?shut(v):(x.set(0,false,v),wait())};
}
/* Versteckter Zugang: fünfmal auf die Versionszeile klicken oder Strg+Umschalt+A. */
let taps=0,tapTimer=0;
function askCode(){
  if($("dialog"))return;const d=document.createElement("dialog");d.setAttribute("aria-labelledby","cdh");
  d.innerHTML=`<form><h2 id="cdh">Code eingeben</h2><input class="code" type="password" autocomplete="off" aria-labelledby="cdh" aria-describedby="cde"><p class="small remove" id="cde" role="alert"></p><p class="small soft">Demo-Code im Prototyp: 1234</p><div class="row-btn"><button class="btn" type="button" data-close>Abbrechen</button><button class="btn main">Weiter</button></div></form>`;
  document.body.append(d);let wrong=0;const i=$("input",d),ok=$(".main",d);
  d.addEventListener("close",()=>d.remove());$("[data-close]",d).onclick=()=>d.close();
  $("form",d).onsubmit=e=>{e.preventDefault();if(ok.disabled)return;
    if(i.value==="1234"){d.close();S.role="admin";go("publish");return}
    i.value="";i.focus();wrong++;$("#cde",d).textContent="Der Code stimmt nicht.";
    if(wrong%3===0){ok.disabled=true;$("#cde",d).textContent="Zu viele Versuche. Warte 10 Sekunden.";setTimeout(()=>{ok.disabled=false;$("#cde",d).textContent=""},10000)}};
  d.showModal();i.focus();
}
const ACT={
  install:()=>run("Psychose wird eingerichtet",["Lege Instanz „Psychose“ an","Lese Modliste","Lade Create, 1 von 17","Lade Sodium, 9 von 17","Lade Epic Knights, 17 von 17","Prüfe Dateien","Installiere Create, 1 von 17","Installiere Epic Knights, 17 von 17","Trage NeoForge ein"],()=>{S.used=new Set(S.picked);if(!S.used.has(S.launcher))S.launcher=[...S.used][0];S.state="ready";go("home");say("Einrichtung abgeschlossen")},true),
  cancel:()=>{stop();draw()},
  retry:()=>{S.state="update";autoUpdate()},
  closed:()=>{S.state="update";autoUpdate()},
  ver:()=>{clearTimeout(tapTimer);tapTimer=setTimeout(()=>taps=0,1500);if(++taps>=5){taps=0;askCode()}},
  leave:()=>{S.role="player";go(S.state==="setup"?"setup":"home")},
  play:b=>{b.textContent=`${launcherName()} wird geöffnet`;b.disabled=true;setTimeout(()=>{if(S.view==="home"&&!S.busy)draw()},1600)},
  repair:b=>{b.textContent="Alles in Ordnung";b.disabled=true;say("Alle Dateien sind in Ordnung")},
  rollback:()=>{S.rollback=!S.rollback;draw()},
  publish:()=>{S.published=true;go("publish");say("Version 4.3 veröffentlicht")}, undo:()=>{S.published=false;go("publish")},
  std:b=>{S.launcher=b.dataset.id;draw()},
  addl:b=>{S.used.add(b.dataset.id);draw();say(`${nameOf(b.dataset.id)} eingerichtet`)},
  dropl:b=>{const id=b.dataset.id;S.used.delete(id);if(S.launcher===id)S.launcher=[...S.used][0];draw();say(`${nameOf(id)} wird nicht mehr aktualisiert. Die Instanz bleibt erhalten.`)},
  move:b=>moveDialog(b.dataset.id),
  newcat:()=>{S.naming=true;mods();$("#newcat").focus()}
};
function moveDialog(from){
  const d=document.createElement("dialog"),opt=(k,t,i,on=true)=>`<label class="item"><span class="grow"><h3>${t}</h3><p>${i}</p></span><input class="sw" type="checkbox" role="switch" name="${k}" ${on?"checked":""}></label>`;
  d.setAttribute("aria-labelledby","mvh");
  d.innerHTML=`<h2 id="mvh">Von ${nameOf(from)} umziehen</h2><p class="soft">Es wird kopiert und geprüft, erst danach wird gewechselt.</p>
    <div class="list"><label class="item"><span class="grow"><h3>Neuer Launcher</h3></span><select id="to">${LAUNCHERS.filter(l=>l.id!==from).map(l=>`<option value="${l.id}">${l.name}</option>`).join("")}</select></label></div>
    <div class="list">${opt("w","Welten und Karten","Gleichnamige Welten im Ziel werden nicht überschrieben.")}${opt("s","Einstellungen","Tastenbelegung, Grafik und Serverliste.")}${opt("m","Eigene Mods","Auch deine Kategorien.")}${opt("p","Screenshots","")}</div>
    <div class="list">${opt("keep","Alte Instanz weiter aktualisieren","Sonst bleibt sie als Sicherung liegen.",false)}</div>
    <div class="row-btn"><button class="btn" data-close>Abbrechen</button><button class="btn main" data-start>Umziehen</button></div>`;
  document.body.append(d);let timer=0;
  d.addEventListener("close",()=>{clearTimeout(timer);d.remove();draw()});
  $("[data-close]",d).onclick=()=>d.close();
  $("[data-start]",d).onclick=()=>{
    const to=$("#to",d).value,keep=$("[name=keep]",d).checked,steps=[["w","Kopiere Welt „Neue Welt“, 214 von 380"],["s","Übernehme Tasten und Einstellungen"],["m","Übernehme eigene Mods"],["p","Übernehme Screenshots"]].filter(([k])=>$(`[name=${k}]`,d).checked).map(x=>x[1]);
    steps.unshift(`${nameOf(to)} wird vorbereitet`);steps.push("Kopie wird geprüft");let i=0;
    d.innerHTML=`<h2 id="mvh">Umzug zu ${nameOf(to)}</h2><div class="bar" role="progressbar" aria-label="Umzug" aria-valuemin="0" aria-valuemax="100"><i></i></div><p class="soft" id="mvs"></p><div class="row-btn"><button class="btn" data-close>Abbrechen</button></div>`;
    $("[data-close]",d).onclick=()=>d.close();
    const bar=spring(x=>{const e=$(".bar i",d);if(e)e.style.transform=`scaleX(${x})`},.6);
    const next=()=>{if(i===steps.length){S.used.add(to);if(!keep)S.used.delete(from);S.launcher=to;
        d.innerHTML=`<h2 id="mvh">Umzug abgeschlossen</h2><p class="soft">Psychose startet ab jetzt in ${nameOf(to)}. ${keep?`${nameOf(from)} wird weiter aktualisiert.`:`Die Instanz in ${nameOf(from)} bleibt als Sicherung liegen.`}</p><div class="row-btn"><button class="btn main" data-close>Fertig</button></div>`;
        const b=$("[data-close]",d);b.onclick=()=>d.close();b.focus();return}
      $("#mvs",d).textContent=steps[i++];bar.set(i/steps.length);$(".bar",d).setAttribute("aria-valuenow",Math.round(i/steps.length*100));timer=setTimeout(next,700)};
    next()};
  d.showModal();
}
document.addEventListener("click",e=>{
  const b=e.target.closest("button");if(!b)return;const d=b.dataset;
  if(d.act)ACT[d.act](b);
  else if(d.go)go(d.go)
  else if(d.cat){S.cat=d.cat;mods()}
  else if(d.pick){S[d.pick]=d.val;b.parentNode.querySelectorAll("button").forEach(x=>x.setAttribute("aria-pressed",x===b));if(d.pick==="mode")look(true);else mods()}
});
document.addEventListener("input",e=>{if(e.target.id==="q"){S.q=e.target.value;mods()}if(e.target.id==="notes")S.notes=e.target.value});
document.addEventListener("change",e=>{const t=e.target,d=t.dataset;
  if(t.id==="demo"){stop();S.state=t.value;S.role="player";go(t.value==="setup"?"setup":"home");if(t.value==="update")autoUpdate()}
  else if(t.name==="theme"){S.theme=t.value;look(true)}
  else if(d.pickl){S.picked[t.checked?"add":"delete"](d.pickl);const m=$("[data-act=install]");m.textContent=setupLabel();m.disabled=!S.picked.size}
  else if(d.set)S[d.set]=t.checked;
  else if(d.mod)MODS[d.mod].on=t.checked;
  else if(d.move){MODS[d.move].cat=t.value;mods()}
  else if(d.sel){S[d.sel]=t.value;d.sel==="launcher"?draw():mods()}
  else if(t.id==="file")addFiles(t.files)});
document.addEventListener("keydown",e=>{if(e.ctrlKey&&e.shiftKey&&e.key.toLowerCase()==="a"&&S.role!=="admin"){e.preventDefault();askCode();return}
  if(e.target.id!=="newcat")return;
  if(e.key==="Enter"){const n=e.target.value.trim();S.naming=false;if(n&&!S.cats.includes(n)&&n!=="Alle")S.cats.push(n);mods()}
  if(e.key==="Escape"){S.naming=false;mods()}});
for(const t of ["dragover","dragleave","drop"])document.addEventListener(t,e=>{e.preventDefault();const z=$("#drop");if(!z)return;z.classList.toggle("over",t==="dragover");if(t==="drop"&&e.dataTransfer.files.length)addFiles(e.dataTransfer.files)});
draw();
