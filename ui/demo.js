/* Nur für die Vorschau im Browser: Beispieldaten nach demselben Muster wie der echte Updater (core/src/engine.rs).
   In der App wird nichts davon benutzt. */
function demoApi(){
  const now=()=>Math.floor(Date.now()/1000),wait=ms=>new Promise(r=>setTimeout(r,ms)),d=86400,fns=[],emit=e=>fns.forEach(f=>f(e));
  const V={minecraft:"1.21.1",neoforge:"21.1.219"};
  const log=[
    {version:"4.2",time:now()-2*d,notes:"Luftschiffe bekommen richtige Triebwerke. Eure Welt und Einstellungen bleiben, wie sie sind.",changes:[["add","Create Propulsion Simulated 1.1.5"],["change","Create 6.0.8 auf 6.0.10"],["change","Create Aeronautics 1.3.1 auf 1.3.2"],["remove","Bossesrise"]]},
    {version:"4.1",time:now()-10*d,notes:"Mehr Grund zum Erkunden und eine stabilere Bildrate.",changes:[["add","Dungeons and Taverns 4.4"],["add","Sodium 0.6"],["change","Terralith 2.4 auf 2.5"]]},
    {version:"4.0",time:now()-18*d,notes:"Der Start von Season 4 auf NeoForge 1.21.1.",changes:[["add","Create, Create Aeronautics und das Grundpaket"]]}
  ].map(r=>({...r,changes:r.changes.map(([kind,text])=>({kind,text}))}));
  let mods=[["Create","Technik","both","6.0.10",18.4],["Create Aeronautics","Technik","both","1.3.2",11.2],["Create Propulsion Simulated","Technik","both","1.1.5",3.1],["Sable","Bibliothek","both","2.0.3",2.6],["Lithium","Performance","both","0.15",.8],["FerriteCore","Performance","both","7.0",.1],["ModernFix","Performance","both","5.24",1.2],["Sodium","Performance","client","0.6",1.4],["Chunk Pregenerator","Performance","server","4.5.3",0],["Terralith","Welt","both","2.5",3.9],["Tectonic","Welt","both","3.0",1],["Epic Knights","Abenteuer","both","10.12",9.6],["Simply Swords","Abenteuer","both","1.6",4.8],["Dungeons and Taverns","Abenteuer","server","4.4",0],["Farmer's Delight","Abenteuer","both","1.2.10",2.8],["Jade","Komfort","client","15.10",.9,true],["Simple Voice Chat","Komfort","both","2.5",3.5],["Minimap","Komfort","client","1.0",1.7,true]]
    .map(([name,category,side,version,size,optional=false])=>({name,category,side,version,size:size*1e6,optional,own:false,on:true,path:`mods/${name}.jar`}));
  let launchers=[["prism","Prism Launcher","instance"],["modrinth","Modrinth App","import"],["curseforge","CurseForge","import"],["minecraft","Minecraft Launcher","profile"]]
    .map(([kind,name,how])=>({id:kind,kind,name,how,used:false,default:false,found:true,dir:`C:\\Users\\Mia\\AppData\\Roaming\\${name}\\Psychose`,version:null,skipped:false,previous:null,problem:null,hint:null,mismatch:null}));
  const st={app:"0.1.0",source:null,launchers,pending:[],pack:null,settings:{background:true,notify:true},job:null,problems:[],checked:0,next:now()+1800,offline:null,waiting:null,admin:true,data:""};
  let history=[],open=false,published=false,left=1,config={to:"https://pack.tgi.example",folder:null,token:true,source:"C:\\Prism\\instances\\Psychose Dev\\minecraft"};
  const entry=(launcher,title,lines=[],error=false)=>history.unshift({time:now(),launcher,title,lines,error});
  const job=async(title,steps)=>{st.job={title,step:title,done:0,total:0,steps:[]};emit({type:"changed"});
    for(let i=0;i<steps.length;i++){await wait(450);st.job&&emit({type:"step",text:steps[i],done:i+1,total:steps.length})}await wait(300);st.job=null;emit({type:"changed"})};
  const use=(id,v="4.2")=>{const l=launchers.find(l=>l.id===id);Object.assign(l,{used:true,version:v,previous:"4.1"});if(!launchers.some(l=>l.default))l.default=true;return l};
  const order=()=>launchers.sort((a,b)=>b.default-a.default||b.used-a.used);
  const connect=()=>{st.source="github:tgi/psychose-pack";st.pack={version:"4.2",sequence:3,versions:V,changelog:log,mods:mods.length};st.checked=now();st.next=now()+1800};
  const crash=()=>({id:"p1",time:now(),source:"minecraft",launcher:"Prism Launcher",dir:"",title:"Minecraft ist abgestürzt",cause:"Der Absturz kommt wahrscheinlich aus der Mod minimap_plus. Es ist eine Mod, die du selbst hinzugefügt hast: mods/minimap-plus-2.1.jar",help:"Schalte sie aus und starte noch einmal.",fix:{do:"disable",path:"mods/minimap-plus-2.1.jar"},detail:"Description: Rendering overlay",harmless:true,sent:false});
  const OLD="Deine Version 4.1 passt nicht zum Server (Version 4.2): Create (du 6.0.8, Server 6.0.10), Create Propulsion Simulated (fehlt bei dir). Einzelspieler geht, auf den Server kommst du so vielleicht nicht. Mit dem Update passt es wieder.";
  const scene=async s=>{Object.assign(st,{source:null,pack:null,pending:[],problems:[],offline:null,waiting:null,job:null});launchers.forEach(l=>Object.assign(l,{used:false,default:false,version:null,skipped:false,mismatch:null}));history=[];S.picked=null;
    if(s!=="invite")connect();if(s==="invite"||s==="setup"){S.view="setup";last="";return emit({type:"changed"})}
    use("prism");use("curseforge");entry("Prism Launcher","Eingerichtet mit Version 4.1",["Starthilfe eingetragen","In die Serverliste eingetragen: mc.tgi.example","Neu: 17 Mods"]);S.view="home";S.role="player";
    if(s==="offline")st.offline="Du hast gerade keine Internetverbindung. Der Updater versucht es von selbst weiter.";
    if(s==="mismatch")launchers.filter(l=>l.used).forEach(l=>Object.assign(l,{version:"4.1",mismatch:OLD}));
    if(s==="waiting")st.waiting="4.3";
    if(s==="crash"){st.problems=[crash()];entry("Prism Launcher","Minecraft ist abgestürzt",[st.problems[0].cause],true)}
    last="";emit({type:"changed"});
    if(s==="update"){launchers.filter(l=>l.used).forEach(l=>l.version="4.1");await job("Version 4.2 wird installiert",["Lese Modliste von Version 4.2","Vergleiche mit deinen Dateien","Lade Create, 1 von 3","Lade Create Aeronautics, 2 von 3","Lade Create Propulsion Simulated, 3 von 3","Ersetze Create, 1 von 4","Installiere Create Propulsion Simulated, 3 von 4","Entferne Bossesrise, 4 von 4","Fertig"]);
      launchers.filter(l=>l.used).forEach(l=>l.version="4.2");entry("Prism Launcher","Version 4.2 installiert",log[0].changes.map(c=>c.text));emit({type:"changed"});emit({type:"notice",title:"Psychose ist auf Version 4.2",text:"Aktualisiert in 2 Launchern. 4 Änderungen."})}};
  let appInfo=null,packed=null,mirrored=false;
  const isRelease=()=>/^release:/.test(config.to),invite=()=>config.to+"#k3Jx…=";
  /* Was die App an die Spieler verteilt, am eigenen Ort */
  const app=v=>{const b=(config.to.startsWith("http")?config.to:"https://github.com/tgi/psychose-pack/releases/download")+`/app/${v}-9f2c/`;
    return {version:v,links:{windows:`${b}Psychose-Updater_${v}_x64-setup.exe`,linux:`${b}Psychose-Updater_${v}_amd64.AppImage`,deb:`${b}Psychose-Updater_${v}_amd64.deb`},server:v,server_links:{linux:`${b}psychose-server-linux`,windows:`${b}psychose-server.exe`}}};
  const game={name:"Psychose",address:"mc.tgi.example",restarts:["04:00","16:00"],zone:"Europe/Berlin"};
  const C={
    server:async()=>{await wait(200);return st.pack?{...game,status:st.offline?null:{online:3,max:20,names:["Mia","Jonas","Lea"],version:"1.21.1",ping:24}}:null},
    state:()=>structuredClone({...st,launchers:order()}),history:()=>[...history],mods:()=>mods.map(m=>({...m})),
    source:async a=>{if(!a.invite.includes("#")&&a.invite.replace(/[^a-z0-9]/gi,"").length!==20)throw "Das ist keine vollständige Einladung. Bitte die ganze Zeile kopieren.";await wait(500);connect();entry("","Modpack verbunden",["Neueste Version: 4.2"])},
    setup:async a=>{const imp=[];await job("Psychose wird eingerichtet",["Lege Instanz „Psychose“ an","Lese Modliste von Version 4.2","Lade Create, 1 von 17","Lade Sodium, 9 von 17","Lade Epic Knights, 17 von 17","Fertig"]);
      for(const id of a.ids){const l=launchers.find(l=>l.id===id);if(l.how==="import"){const p={id,kind:id,name:l.name,file:`C:\\Users\\Mia\\AppData\\Roaming\\psychose-updater\\import\\Psychose-${id}.zip`,moving:false};st.pending.push(p);imp.push(p);
          setTimeout(()=>{if(st.pending.includes(p)){st.pending=st.pending.filter(x=>x!==p);use(id);entry(l.name,"Eingerichtet mit Version 4.2",["Import erkannt"]);emit({type:"changed"});emit({type:"notice",title:"Psychose ist fertig eingerichtet",text:`Du kannst jetzt im ${l.name} spielen.`})}},7000)}
        else{use(id);entry(l.name,"Eingerichtet mit Version 4.2",["Starthilfe eingetragen","In die Serverliste eingetragen: mc.tgi.example","Neu: 17 Mods"])}}return {import:imp}},
    adopt:()=>{},check:async()=>{await wait(400);st.offline=null;st.checked=now();st.next=now()+1800},
    repair:async()=>{await job("Dateien werden geprüft",["Prüfe Create, 1 von 17","Prüfe Minimap, 17 von 17"]);launchers.forEach(l=>{if(l.used)Object.assign(l,{version:"4.2",skipped:false,mismatch:null})});return {changed:0}},
    rollback:async()=>{await job("Vorherige Version wird wiederhergestellt",["Stelle Create 6.0.8 wieder her","Fertig"]);launchers.forEach(l=>{if(l.used)Object.assign(l,{version:"4.1",skipped:true,mismatch:OLD})});entry("Prism Launcher","Zurück auf Version 4.1");return {version:"4.1"}},
    option:async a=>{await job(`${a.name} wird ${a.on?"eingeschaltet":"ausgeschaltet"}`,["Vergleiche mit deinen Dateien","Fertig"]);mods.find(m=>m.name===a.name).on=a.on},
    own_toggle:a=>{mods.find(m=>m.path===a.path).on=a.on},own_add:a=>{const added=a.files.map(f=>f.split(/[\\/]/).pop());added.forEach(n=>mods.push({name:n.replace(/\.jar$/,""),category:"Eigene",side:"client",version:null,size:2e5,optional:false,own:true,on:true,path:`mods/${n}`}));return {added}},
    move:async a=>{const f=launchers.find(l=>l.id===a.from),t=launchers.find(l=>l.id===a.to);await job("Umzug",[`${t.name} wird vorbereitet`,"Kopiere Welt Neue Welt, 214 von 380","Übernehme Tasten und Einstellungen","Kopie wird geprüft"]);use(t.id);launchers.forEach(l=>l.default=l===t);if(!a.keep)f.used=false;entry(t.name,"Umzug abgeschlossen",["412 Dateien kopiert und geprüft"]);return {skipped:[]}},
    default:a=>{launchers.forEach(l=>l.default=l.id===a.id)},drop:a=>{const l=launchers.find(l=>l.id===a.id);l.used=l.default=false;const n=launchers.find(l=>l.used);if(n&&!launchers.some(l=>l.default))n.default=true;entry(l.name,"Wird nicht mehr aktualisiert")},
    cancel_import:a=>{st.pending=st.pending.filter(p=>p.id!==a.id)},play:async()=>{await wait(500);const l=launchers.find(l=>l.default);return {direct:l.how==="instance",name:l.name}},open_launcher:()=>{},
    settings:a=>{Object.assign(st.settings,a)},ui_error:a=>{console.error(a.text)},problem_fix:()=>{st.problems=[];entry("Prism Launcher","Eigene Mod ausgeschaltet",["mods/minimap-plus-2.1.jar.disabled"])},problem_dismiss:()=>{st.problems=[]},
    report:async a=>{if(!a.text)return {text:`Minecraft ist abgestürzt\n\nVon: ${a.name||""}\nNachricht: ${a.note||""}\nUrsache: ${crash().cause}\nVersion des Packs: 4.2\nEigene Mods: minimap-plus-2.1.jar\n\n=== crash-2026-12-30.txt ===\n---- Minecraft Crash Report ----\nDescription: Rendering overlay\n…`};await wait(600);st.problems[0].sent=true;return {sent:true}},
    admin_unlock:async a=>{await wait(300);if(a.code!=="1234")throw "Der Code stimmt nicht";open=true;return {}},admin_lock:()=>{open=false},
    feedback:async a=>{if(!a.text)return {text:`${a.topic}, ${{wish:"Wunsch",praise:"Lob",problem:"Problem"}[a.kind]}: ${a.note.split("\n")[0].slice(0,60)}\n\n${a.name?`Von: ${a.name}\n`:""}Nachricht: ${a.note}\n${a.log?"\n=== latest.log ===\n…\n":""}`};await wait(500);return {sent:true}},
    admin_app:()=>appInfo, admin_app_publish:async()=>{await wait(500);const a=app("0.2.0");appInfo={...a,server:appInfo?.server||null,server_links:appInfo?.server_links||{}};return {version:"0.2.0"}},
    admin_mirror:async()=>{await job("Neue Versionen werden übernommen",["Frage GitHub","Prüfe die Prüfsummen","Lade zum Speicherort"]);if(mirrored)return {app:null,server:null};mirrored=true;appInfo=app("0.2.0");return {app:"0.2.0",server:"0.2.0"}},
    admin_test:async()=>{await wait(600);if(isRelease())return {ok:true,text:"GitHub ist erreichbar. Die neueste Version ist 4.2."};
      if(!config.folder&&!config.token)return {ok:false,text:"Der Speicherort ist erreichbar, aber der Zugang fehlt. Trage ihn ein und speichere."};
      if(/kaputt|falsch/.test(config.to))return {ok:false,text:`Unter ${config.to} antwortet niemand. Prüfe die Adresse.`};
      return {ok:true,text:config.folder?"Der Ordner lässt sich beschreiben und die Adresse antwortet.":"Die Adresse antwortet und der Zugang stimmt. Die neueste Version ist 4.2."}},
    admin_pack:async a=>{packed=null;await job("Modpack wird geprüft",["Lese die Datei","Vergleiche mit der letzten Version"]);if(/kaputt/.test(a.file))throw "Die Datei ist kein gültiges Modpack (.mrpack).";
      if(published)return {unchanged:true};packed=a.file;return {previous:st.pack?.version||"4.2",next:"4.3",files:1,bytes:38.2e6,file:a.file,warnings:["In config/sodium-options.json steht ein Pfad von deinem Computer."],changes:[["add","Create Deco 2.1.1"],["change","Jade 15.9 auf 15.10"],["change","3 Configs"],["remove","Tectonic"]].map(([kind,text])=>({kind,text}))}},
    admin_preset:()=>{config.preset={code:"K7PQM-2XHVD-9RTAB-WC4NE",file:"C:\\Users\\Admin\\AppData\\Roaming\\psychose-updater\\admin\\psychose-config.txt"}},
    admin_status:()=>({...config,release:isRelease(),sources:[{name:"Psychose Dev",launcher:"Prism Launcher",dir:"C:\\Prism\\instances\\Psychose Dev\\minecraft",mods:142}],game,...V,reports:"https://pack.tgi.example/psychose",include:["config"],exclude:["*.bak"],invite:invite(),server:`./psychose update --side server --dir /pfad/zum/server --einladung '${invite()}'`,key_file:"C:\\Users\\Admin\\AppData\\Roaming\\psychose-updater\\admin\\admin.key.json"}),
    admin_config:a=>{if(a.discord)config.discord=true;if(a.discord_off)config.discord=false;if(a.source)config.source=a.source;if(a.game)Object.assign(game,a.game);
      if(a.to){let to=a.to.trim().replace(/\/+$/,"");if(!to.includes(":"))to="release:"+to;if(to!==config.to){config.token=false;published=false}config.to=to}
      if(a.folder!==undefined)config.folder=a.folder||null;if(a.token?.trim())config.token=true},
    admin_compare:async()=>{await job("Instanz wird verglichen",["Verbinde mit dem Speicherort","Lese Mods, 142 von 142","Suche Mods bei Modrinth"]);if(published)return {unchanged:true};if(left)return {unknown:["tgi-extras-1.4.jar"]};
      return {previous:"4.2",next:"4.3",files:9,bytes:2.4e6,warnings:[],changes:[["add","Create Deco 2.1.1"],["change","Jade 15.9 auf 15.10"],["change","3 Configs"],["remove","Tectonic"]].map(([kind,text])=>({kind,text}))}},
    admin_rule:()=>{left=0},admin_category:()=>{},admin_add:a=>({added:a.files}),
    admin_publish:async a=>{if(a.file&&a.file!==packed)throw "Die Datei hat sich geändert. Bitte neu prüfen.";await job(`Version ${a.version} wird veröffentlicht`,a.file?["Lade das Modpack hoch, 38 MB","Unterschreibe und lade latest.json hoch"]:["Lade pack.toml hoch, 1 von 9","Lade psychose.json hoch, 9 von 9"]);published=true;if(st.pack)st.pack.version=a.version;return {version:a.version}},
    admin_reports:()=>({list:open?[{id:"b2",time:now()-7200,title:"Server, Wunsch: Bitte ein Spawn-Portal",from:"Jonas",cause:""},{id:"c3",time:now()-9000,title:"Modpack, Lob: Die Luftschiffe sind super",from:"Lea",cause:""},{id:"a1",time:now()-3600,title:"Minecraft ist abgestürzt",from:"Mia",cause:"Der Absturz kommt wahrscheinlich aus der Mod create."}]:[]}),admin_report:()=>({text:"Minecraft ist abgestürzt\n\nVon: Mia\nNachricht: beim Fliegen mit dem Luftschiff\n…"}),admin_report_done:()=>{C.admin_reports=()=>({list:[]})}
  };
  addEventListener("DOMContentLoaded",()=>{
    const l=document.createElement("label");l.className="demo";l.innerHTML=`Vorschau mit Beispieldaten<select id="demo" aria-label="Zustand der Vorschau"><option value="invite">Erster Start</option><option value="setup">Launcher wählen</option><option value="update">Update kommt an</option><option value="ready">Alles aktuell</option><option value="waiting">Minecraft läuft</option><option value="mismatch">Passt nicht zum Server</option><option value="offline">Offline</option><option value="crash">Absturz</option></select>`;
    document.querySelector(".side").append(l);l.querySelector("select").onchange=e=>scene(e.target.value)});
  return {demo:true,call:async(n,a={})=>{if(!C[n])throw `Unbekannter Befehl ${n}`;const r=await C[n](a);if(!/^(state|server|history|mods|report|admin_(status|reports?|unlock|lock))$/.test(n))setTimeout(()=>emit({type:"changed"}));return r},
    pick:async w=>w==="mrpack"?["C:\\Downloads\\Psychose-4.3.mrpack"]:w==="app"?["C:\\Downloads\\Psychose Updater_0.2.0_x64-setup.exe"]:w==="jar"?["C:\\Downloads\\meine-mod-1.0.jar"]:w==="folder"?["C:\\Spiele\\Psychose"]:["C:\\admin.key.json"],show:async()=>{},updateApp:async()=>{},listen:f=>fns.push(f),drop:()=>{}};
}
