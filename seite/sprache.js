/* Läuft vor dem Zeichnen: Wer im Browser kein Deutsch eingestellt hat, landet beim ersten Besuch auf der englischen Seite.
   Eine eigene Wahl über den Umschalter gilt danach immer. */
(()=>{const other=document.currentScript.dataset.other,here=document.documentElement.lang;let saved=null;
  try{saved=localStorage.getItem("lang")}catch{/* dann ohne Gedächtnis */}
  const want=saved??(navigator.languages.some(l=>/^de/i.test(l))?"de":"en");
  if(here==="de"&&want==="en")location.replace(other+location.hash);
  addEventListener("click",e=>{const a=e.target.closest?.("#lang");if(!a)return;try{localStorage.setItem("lang",a.lang)}catch{/* egal */}a.hash=location.hash&&document.querySelector("#toc")?"":location.hash})})();
