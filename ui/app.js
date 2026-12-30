const $=(s,r=document)=>r.querySelector(s), main=$("#main");
const esc=s=>String(s).replace(/[&<>"']/g,c=>`&#${c.charCodeAt(0)};`);
const calm=matchMedia("(prefers-reduced-motion:reduce)");
const WORD={add:"Neu",change:"Aktualisiert",remove:"Entfernt"}, SIDE={both:"Client und Server",client:"Nur Client",server:"Nur Server"};
const S={role:"player",view:"setup",state:"setup",launcher:"prism",q:"",side:"all",cat:"Alle",sort:"cat",cats:[],busy:false,
  auto:true,background:true,srv:true,rollback:false,published:false,notes:"Create Deco bringt neue Baublöcke. Tectonic ist raus, bereits erkundete Gebiete bleiben erhalten."};

/* Kritisch gedämpfte Feder: startet immer beim aktuellen Wert und behält ihr Tempo. */
function spring(apply,response=.35){
  let x=0,v=0,to=0,raf=0,last=0; const w=2*Math.PI/response;
  const tick=t=>{const dt=Math.min((t-last)/1000,1/30);last=t;
    const d=x-to,e=Math.exp(-w*dt),k=(v+w*d)*dt; x=to+(d+k)*e; v=(v-w*k)*e;
    if(Math.abs(x-to)<.001&&Math.abs(v)<.001){x=to;v=0;raf=0;apply(x);return}
    apply(x);raf=requestAnimationFrame(tick)};
  return {set(n,jump){to=n;if(jump||calm.matches){cancelAnimationFrame(raf);raf=0;x=n;v=0;apply(x)}else if(!raf){last=performance.now();raf=requestAnimationFrame(tick)}}};
}
/* Pixelzeichen aus dem Namen, Platzhalter für die echten Mod-Icons */
function glyph(name){
  let h=2166136261;for(const c of name)h=Math.imul(h^c.charCodeAt(0),16777619);h>>>=0;
  const hue=h%360;let r="";
  for(let y=0;y<5;y++)for(let x=0;x<3;x++)if((h>>>(y*3+x+5))&1)for(const c of new Set([x,4-x]))r+=`<rect x="${c+1}" y="${y+1}" width="1.02" height="1.02"/>`;
  return `<span class="glyph" aria-hidden="true"><svg viewBox="0 0 7 7"><rect width="7" height="7" fill="hsl(${hue} 28% 34%)"/><g fill="hsl(${hue} 48% 78%)">${r}</g></svg></span>`;
}
const logo=`<svg viewBox="0 0 8 8" aria-hidden="true"><path fill="#1c5c50" d="M0 0h8v8H0z"/><path fill="#8fe0cd" d="M2 1h4v1h1v3H6v1H5v1H3V6H2V5H1V2h1z"/><path fill="#0d2f29" d="M2 3h1v1H2zM5 3h1v1H5zM3 5h2v1H3z"/></svg>`;
$("#brand").innerHTML=logo; const pack=`<span class="glyph">${logo}</span>`;

const VIEWS={player:[["home","Übersicht"],["mods","Mods"],["log","Änderungen"],["settings","Einstellungen"]],admin:[["publish","Veröffentlichen"],["mods","Mods"],["log","Änderungen"],["server","Server"]]};
const pill=spring(y=>{const p=$(".pill");if(p)p.style.transform=`translateY(${y}px)`});
function go(view){S.view=view;draw();main.scrollTop=0;main.focus({preventScroll:true})}
function nav(){
  const list=S.state==="setup"&&S.role==="player"?[["setup","Einrichtung"]]:VIEWS[S.role], i=list.findIndex(v=>v[0]===S.view);
  $("#nav").innerHTML=`<span class="pill"></span>`+list.map(([id,n])=>{
    const c=id==="home"&&S.state==="update"?1:id==="publish"&&!S.published?PUBLISH.length:0;
    return `<button data-go="${id}" ${id===S.view?'aria-current="page"':""}>${n}${c?`<span class="count">${c}</span>`:""}</button>`}).join("");
  const b=$("[aria-current]",$("#nav")); if(b)pill.set(b.offsetTop); $(".pill").hidden=i<0;
  document.querySelectorAll("[data-role]").forEach(b=>b.setAttribute("aria-pressed",b.dataset.role===S.role));
  $("#demo").value=S.state;
}
const changes=items=>`<ul>${items.map(([k,t])=>`<li><span class="tag ${k}">${WORD[k]}</span><span>${esc(t)}</span></li>`).join("")}</ul>`;
const release=r=>`<article class="log"><h2>Version ${r.v}<span class="small soft">${r.date}</span></h2><p>${esc(r.text)}</p>${changes(r.items)}</article>`;
const sw=(key,title,info)=>`<label class="item"><span class="grow"><h3>${title}</h3><p>${info}</p></span><input class="sw" type="checkbox" role="switch" data-set="${key}" ${S[key]?"checked":""}></label>`;
const seg=(key,opts)=>`<div class="seg" role="group">${opts.map(([v,n])=>`<button data-pick="${key}" data-val="${v}" aria-pressed="${S[key]===v}">${n}</button>`).join("")}</div>`;
const launcherName=()=>LAUNCHERS.find(l=>l.id===S.launcher).name;
const launchers=()=>`<div class="list">${LAUNCHERS.map(l=>`<label class="item">${glyph(l.name)}<span class="grow"><h3>${l.name}</h3><p>${l.info}</p></span><input type="radio" name="launcher" value="${l.id}" ${S.launcher===l.id?"checked":""}></label>`).join("")}</div>`;
const hero=(h,p,b)=>`<div class="hero">${pack}<div id="hero"><h1>${h}</h1><p class="sub">${p}</p><div class="row-btn">${b}</div></div></div>`;

const PAGE={
  setup:()=>hero("Psychose einrichten","Wir haben deine Launcher gefunden. Psychose bekommt eine eigene Instanz, deine anderen Welten und Modpacks bleiben unberührt.",`<button class="btn main" data-act="install">In ${launcherName()} einrichten</button>`)
    +`<section class="sec"><h2>Gefundene Launcher</h2>${launchers()}<div class="row-btn"><button class="btn" disabled>Anderen Ordner wählen</button></div></section>`,
  home:()=>{
    const r=RELEASES[0],play=`<button class="btn main" data-act="play">Spielen</button>`;
    const top=S.state==="update"?hero(`Version ${r.v} ist da`,"5 Änderungen, 45 MB. Welten, Einstellungen und eigene Mods bleiben erhalten.",`<button class="btn main" data-act="update">Aktualisieren</button><button class="btn" data-act="play">Mit 4.1 spielen</button>`)
      :S.state==="offline"?hero("Du bist offline","Updates lassen sich gerade nicht prüfen. Du kannst mit der installierten Version 4.1 spielen.",`${play}<button class="btn" data-act="retry">Erneut prüfen</button>`)
      :hero("Bereit zum Spielen",`Version ${r.v} ist installiert und startet in ${launcherName()}.`,play);
    return top+`<section class="sec"><h2>${S.state==="update"?"Das ändert sich":"Zuletzt geändert"}</h2>${release(S.state==="offline"?RELEASES[1]:r)}</section>`},
  mods:()=>`<div class="head"><div><h1>Mods</h1><p class="sub">${S.role==="admin"?"Kategorien gelten für alle Spieler.":"Mods aus dem Pack bleiben automatisch aktuell. Eigene Mods fasst der Updater nie an."}</p></div></div>
    <div class="tools"><input type="search" id="q" placeholder="Mods suchen" aria-label="Mods suchen" value="${esc(S.q)}">${seg("side",[["all","Alle"],["client","Client"],["server","Server"]])}
    <select data-sel="sort" aria-label="Sortierung">${[["cat","Nach Kategorie"],["name","Nach Name"],["size","Nach Größe"]].map(([v,n])=>`<option value="${v}" ${S.sort===v?"selected":""}>${n}</option>`).join("")}</select></div>
    <div class="chips" id="chips"></div><div id="mods"></div>
    <section class="sec"><h2>${S.role==="admin"?"Mod zum Pack hinzufügen":"Eigene Mod hinzufügen"}</h2><div class="drop" id="drop"><span class="soft">JAR-Datei hierher ziehen</span><label class="btn">Datei wählen<input class="sr" id="file" type="file" accept=".jar" multiple></label></div><p class="small remove" id="err" role="alert"></p></section>`,
  log:()=>`<div class="head"><h1>Änderungen</h1></div>${RELEASES.map(release).join("")}`,
  settings:()=>`<div class="head"><h1>Einstellungen</h1></div><section><h2 style="margin-bottom:.75rem">Launcher</h2>${launchers()}</section>
    <section class="sec"><h2>Updates</h2><div class="list">${sw("auto","Automatisch installieren","Neue Versionen werden vor dem Spielen geladen.")}${sw("background","Im Hintergrund prüfen","Zeigt eine Mitteilung, sobald ein Update da ist.")}</div></section>
    <section class="sec"><h2>Hilfe</h2><div class="list"><div class="item"><span class="grow"><h3>Dateien reparieren</h3><p>Prüft alle Pack-Dateien und lädt beschädigte neu.</p></span><button class="btn" data-act="repair">Reparieren</button></div>
    <div class="item"><span class="grow"><h3>Vorherige Version</h3><p>${S.rollback?"Version 4.1 wird beim nächsten Start verwendet.":"Zurück zu 4.1, falls etwas nicht läuft."}</p></span><button class="btn" data-act="rollback">${S.rollback?"Rückgängig":"Zurück zu 4.1"}</button></div></div></section>`,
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
function run(title,steps,done){
  const id=++job;S.busy=true;let i=0;const rest=$(".page>.sec");if(S.view==="setup"&&rest)rest.hidden=true; // Auswahl gilt ab hier
  $("#hero").innerHTML=`<h1>${title}</h1><div class="bar" role="progressbar" aria-label="${title}" aria-valuemin="0" aria-valuemax="100"><i></i></div><p class="soft num" id="step"></p><div class="row-btn"><button class="btn" data-act="cancel">Abbrechen</button></div>`;
  const bar=spring(x=>{const e=$(".bar i");if(e)e.style.transform=`scaleX(${x})`},.6);
  const next=()=>{if(id!==job)return;if(i===steps.length){S.busy=false;done();return}
    $("#step").textContent=steps[i];i++;bar.set(i/steps.length);$(".bar").setAttribute("aria-valuenow",Math.round(i/steps.length*100));setTimeout(next,850)};
  next();
}
const stop=()=>{job++;S.busy=false};
const ACT={
  install:()=>run("Psychose wird eingerichtet",["Instanz wird angelegt","NeoForge wird installiert","Mods werden geladen, 21 von 73 MB","Mods werden geladen, 73 von 73 MB","Dateien werden geprüft"],()=>{S.state="ready";go("home");say("Einrichtung abgeschlossen")}),
  update:()=>run("Version 4.2 wird installiert",["Aktuelle Version wird gesichert","18 von 45 MB geladen","45 von 45 MB geladen","Dateien werden geprüft"],()=>{S.state="ready";go("home");say("Update installiert")}),
  cancel:()=>{stop();draw()},
  retry:()=>{S.state="update";draw()},
  play:b=>{b.textContent=`${launcherName()} wird geöffnet`;b.disabled=true;setTimeout(()=>{if(S.view==="home"&&!S.busy)draw()},1600)},
  repair:b=>{b.textContent="Alles in Ordnung";b.disabled=true;say("Alle Dateien sind in Ordnung")},
  rollback:()=>{S.rollback=!S.rollback;draw()},
  publish:()=>{S.published=true;go("publish");say("Version 4.3 veröffentlicht")}, undo:()=>{S.published=false;go("publish")},
  newcat:()=>{S.naming=true;mods();$("#newcat").focus()}
};
document.addEventListener("click",e=>{
  const b=e.target.closest("button");if(!b)return;const d=b.dataset;
  if(d.act)ACT[d.act](b);
  else if(d.go){stop();go(d.go)}
  else if(d.role){stop();S.role=d.role;go(d.role==="admin"?"publish":S.state==="setup"?"setup":"home")}
  else if(d.cat){S.cat=d.cat;mods()}
  else if(d.pick){S[d.pick]=d.val;b.parentNode.querySelectorAll("button").forEach(x=>x.setAttribute("aria-pressed",x===b));mods()}
});
document.addEventListener("input",e=>{if(e.target.id==="q"){S.q=e.target.value;mods()}if(e.target.id==="notes")S.notes=e.target.value});
document.addEventListener("change",e=>{const t=e.target,d=t.dataset;
  if(t.id==="demo"){stop();S.state=t.value;S.role="player";go(t.value==="setup"?"setup":"home")}
  else if(t.name==="launcher"){S.launcher=t.value;const m=$("[data-act=install]");if(m)m.textContent=`In ${launcherName()} einrichten`}
  else if(d.set)S[d.set]=t.checked;
  else if(d.mod)MODS[d.mod].on=t.checked;
  else if(d.move){MODS[d.move].cat=t.value;mods()}
  else if(d.sel){S[d.sel]=t.value;mods()}
  else if(t.id==="file")addFiles(t.files)});
document.addEventListener("keydown",e=>{if(e.target.id!=="newcat")return;
  if(e.key==="Enter"){const n=e.target.value.trim();S.naming=false;if(n&&!S.cats.includes(n)&&n!=="Alle")S.cats.push(n);mods()}
  if(e.key==="Escape"){S.naming=false;mods()}});
for(const t of ["dragover","dragleave","drop"])document.addEventListener(t,e=>{e.preventDefault();const z=$("#drop");if(!z)return;z.classList.toggle("over",t==="dragover");if(t==="drop"&&e.dataTransfer.files.length)addFiles(e.dataTransfer.files)});
draw();
