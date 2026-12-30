// Beispieldaten. In der App kommen sie aus pack.toml, *.pw.toml und psychose.toml.
// kind: pack = Pflicht, optional = abschaltbar, own = eigene Mod des Spielers
const MODS = [
  ["Create","Technik","both","6.0.10",18.4],["Create Aeronautics","Technik","both","1.3.2",11.2],
  ["Create Propulsion Simulated","Technik","both","1.1.5",3.1],["Sable","Bibliothek","both","2.0.3",2.6],
  ["Lithium","Performance","both","0.15",.8],["FerriteCore","Performance","both","7.0",.1],
  ["ModernFix","Performance","both","5.24",1.2],["Sodium","Performance","client","0.6",1.4],
  ["Chunk Pregenerator","Performance","server","4.5.3",1.1],["Spark","Performance","server","1.10",2.3],
  ["Terralith","Welt","both","2.5",3.9],["Tectonic","Welt","both","3.0",1.0],["TerraBlender","Bibliothek","both","4.1",.2],
  ["Epic Knights","Abenteuer","both","10.12",9.6],["Simply Swords","Abenteuer","both","1.6",4.8],
  ["Dungeons and Taverns","Abenteuer","server","4.4",2.2],["Farmer's Delight","Abenteuer","both","1.2.10",2.8],
  ["Jade","Komfort","client","15.10",.9,"optional"],["Simple Voice Chat","Komfort","both","2.5",3.5],
  ["Minimap","Komfort","client","1.0",1.7,"optional"]
].map(([name,cat,side,version,size,kind="pack"])=>({name,cat,side,version,size,kind,on:true}));

const RELEASES = [
  {v:"4.2",date:"28. Dezember 2026",text:"Luftschiffe bekommen richtige Triebwerke. Eure Welt und Einstellungen bleiben, wie sie sind.",
   items:[["add","Create Propulsion Simulated 1.1.5"],["change","Create 6.0.8 auf 6.0.10"],["change","Create Aeronautics 1.3.1 auf 1.3.2"],["change","Epic Knights 10.11 auf 10.12"],["remove","Bossesrise"]]},
  {v:"4.1",date:"20. Dezember 2026",text:"Mehr Grund zum Erkunden und eine stabilere Bildrate.",
   items:[["add","Dungeons and Taverns 4.4"],["add","Sodium 0.6"],["change","Terralith 2.4 auf 2.5"]]},
  {v:"4.0",date:"12. Dezember 2026",text:"Der Start von Season 4 auf NeoForge 1.21.1.",items:[["add","Create, Create Aeronautics und das Grundpaket"]]}
];
const LAUNCHERS = [
  {id:"prism",name:"Prism Launcher",info:"Prüft vor jedem Spielstart auf Updates."},
  {id:"modrinth",name:"Modrinth App",info:"Prüft vor jedem Spielstart auf Updates."},
  {id:"curseforge",name:"CurseForge",info:"Updates laufen über diese App."},
  {id:"norisk",name:"NoRisk Client",info:"Updates laufen über diese App."},
  {id:"dawn",name:"Dawn (früher Feather)",info:"Updates laufen über diese App."},
  {id:"vanilla",name:"Minecraft Launcher",info:"Updates laufen über diese App."}
];
// id, Name, Farbton, Farbstärke
const THEMES = [["kupfer","Kupfer",178,.6],["violett","Violett",298,1.1],["blau","Blau",255,1.1],["gruen","Grün",148,1],["rot","Rot",24,1.15],["orange","Orange",55,.85],["pink","Pink",350,1.1],["graphit","Graphit",260,0]];
const PUBLISH = [["add","Create Deco","2.1.1, von Modrinth"],["change","Jade","15.9 auf 15.10, von Modrinth"],["change","Einstellungen","3 Dateien in config"],["remove","Tectonic","nicht mehr im Ordner"]];
