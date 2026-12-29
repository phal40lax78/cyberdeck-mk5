// The one page of the hotspot (hotspot.cpp). It loads nothing from outside:
// there is no outside. The look is the game's list of saved games: names in red
// on dark plates, what is under the finger in teal, one corner cut.
#pragma once

namespace spot {

constexpr char kPage[] = R"html(<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Add WiFi</title>
<style>
@font-face{font-family:R;src:url(/font) format("woff2");font-weight:600}
*{box-sizing:border-box;margin:0}
body{background:#0c0711;color:#8fc9cf;font:600 18px/1.3 R,"Segoe UI",Roboto,sans-serif;-webkit-tap-highlight-color:transparent}
main{max-width:30rem;margin:auto;padding:14px 16px 40px}
button,input{font:inherit;color:inherit;border:0;border-radius:0;background:none;min-height:48px;width:100%}
button{cursor:pointer}
header{display:flex;align-items:center;justify-content:center;height:44px;position:relative;border-bottom:1px solid #a8332e;margin-bottom:14px}
header:before,header:after{content:"";position:absolute;bottom:-2px;width:28px;height:3px;background:#ff5d54}
header:before{left:0}header:after{right:0}
h1{font-size:22px;letter-spacing:.06em;color:#ff5d54}
#back{position:absolute;left:0;width:48px;padding:0}
svg{display:block;margin:auto;fill:none;stroke:#5ef6ff;stroke-width:2}
.say{min-height:44px;padding:10px 12px;margin-bottom:12px;background:#1a1424;border-top:1px solid #3fa6ae;color:#c9c2c4;overflow-wrap:anywhere}
.bad{background:#3a0e14;border-color:#ff5d54;color:#ff8a83}
.good{background:#0b2a24;border-color:#64ffb9;color:#64ffb9}
.cut{clip-path:polygon(0 0,100% 0,100% calc(100% - 12px),calc(100% - 12px) 100%,0 100%)}
.net{display:grid;grid-template-columns:1fr auto;gap:0 12px;align-items:center;text-align:left;padding:9px 16px 9px 14px;margin-bottom:6px;background:#2a0b13}
.net b{font-size:20px;color:#ff5d54;overflow-wrap:anywhere;min-width:0}
.net i{font-style:normal;font-size:15px;grid-column:1}
.net s{grid-area:1/2/3;display:flex;gap:3px;align-items:flex-end;text-decoration:none}
.net u{width:5px;background:#4a1a20}.net .on{background:#5ef6ff}
.net:active,.net:focus-visible{outline:0;background:#17505a}
.net:active b,.net:focus-visible b{color:#5ef6ff}
.two{display:grid;grid-template-columns:1fr 1fr;gap:6px;margin-top:14px}
.rim{background:#a8332e;padding:1px}
.rim>*{background:#12101c;color:#5ef6ff}
.rim>button:active{background:#17505a}
.rim:focus-within{background:#5ef6ff}
label{display:block;color:#ff5d54;margin-bottom:6px}
.box{margin-bottom:16px}.box>*{display:flex}
input{padding:10px 12px;font-size:20px;color:#5ef6ff;outline:0;min-width:0}
#see{width:56px;flex:none}
#go>*{background:#17505a;font-size:20px}
#go>:disabled{background:#12262c;color:#4d8f96}
.two :disabled{color:#4d8f96}#back:disabled{opacity:.5}
#pips{display:flex;gap:4px;margin-top:14px}
#pips i{flex:1;height:6px;background:#3a1418;animation:p 1.2s infinite}
@keyframes p{0%,30%{background:#5ef6ff}60%,100%{background:#3a1418}}
@media(prefers-reduced-motion:reduce){#pips i{animation:none;background:#5ef6ff}}
[hidden]{display:none!important}
</style></head><body><main>
<header><button id="back" aria-label="Back to the list" hidden><svg width="20" height="20"><path d="M15 3 5 10l10 7z"/></svg></button><h1>ADD WIFI</h1></header>
<noscript><p class="say bad">This page needs JavaScript. Open 203.0.113.1 in the phone's own browser.</p></noscript>
<p class="say" id="say" role="status">Looking for networks</p>
<div id="list"><div id="nets"></div>
<div class="two"><div class="rim cut"><button class="cut" id="other">Hidden network</button></div>
<div class="rim cut"><button class="cut" id="again">Look again</button></div></div></div>
<form id="form" hidden>
<label for="ssid">Network</label>
<div class="rim cut box"><div class="cut"><input id="ssid" maxlength="32" autocapitalize="off" autocorrect="off" spellcheck="false"></div></div>
<label for="pass">Password</label>
<div class="rim cut box"><div class="cut"><input id="pass" type="password" maxlength="64" autocapitalize="off" autocorrect="off" spellcheck="false" autocomplete="off">
<button type="button" id="see" aria-label="Show the password" aria-pressed="false"><svg width="26" height="18"><path d="M1 9C7 0 19 0 25 9 19 18 7 18 1 9z"/><circle cx="13" cy="9" r="3.5"/><path id="bar" d="M4 17 22 1"/></svg></button></div></div>
<div class="rim cut" id="go"><button class="cut">Join</button></div>
</form>
<div id="pips" hidden></div></main><script>
const $=i=>document.getElementById(i),E=t=>document.createElement(t),nap=t=>new Promise(f=>setTimeout(f,t)),
say=(t,c)=>{$("say").textContent=t;$("say").className="say "+(c||"")},
word={"wrong password":"Wrong password. Type it again.","no such network":"The board does not find this network. It uses 2.4 GHz only.","no address":"The network gave the board no address. Restart its router, or choose another."},
gone="The board does not answer. Put the phone back on its hotspot, or open Pair or add WiFi on the board again.";
let busy=false,done=false,lost=0;
for(let i=0;i<14;i++){const p=E("i");p.style.animationDelay=i*.08+"s";$("pips").append(p)}
function work(on){busy=on;$("pips").hidden=!on;for(const b of document.querySelectorAll("#go button,#back,#again,#other"))b.disabled=on}
async function ask(u,body){const c=new AbortController,t=setTimeout(()=>c.abort(),4000);try{return await fetch(u,body===undefined?{signal:c.signal}:{method:"POST",body,signal:c.signal})}finally{clearTimeout(t)}}
function form(n,lock){$("list").hidden=true;$("form").hidden=$("back").hidden=false;$("ssid").value=n;$("pass").value="";$(n?"pass":"ssid").focus();
say(!n?"Type its name and password":lock?"Type the password of "+n:n+" has no password: press Join")}
function list(){$("form").hidden=$("back").hidden=true;$("list").hidden=false;say("Choose the network for the board")}
async function nets(){work(true);let r=null;for(let i=0;i<20&&!(r&&r.nets);i++){if(i)await nap(1000);try{r=await(await ask("/nets")).json()}catch(e){r=null}}work(false);
if(!r)return say(gone,"bad");if(!r.nets)return say("The search does not end. Press Look again.","bad");
$("nets").textContent="";for(const n of r.nets){const b=E("button"),a=E("b"),c=E("i"),s=E("s"),w=n.r>-60?3:n.r>-75?2:1;b.className="net cut";
a.textContent=n.n;c.textContent=["Weak","Fair","Strong"][w-1]+(n.l?"":", no password");
for(let i=1;i<4;i++){const u=E("u");u.style.height=6+i*6+"px";if(i<=w)u.className="on";s.append(u)}
b.append(a,c,s);b.onclick=()=>busy||form(n.n,n.l);$("nets").append(b)}
if(r.blind)say("The board's search failed. Press Look again, or Hidden network to type the name.","bad");
else if(!r.nets.length)say("The board finds no network. It uses 2.4 GHz only.","bad");else say("Choose the network for the board")}
$("other").onclick=()=>form("",true);$("back").onclick=list;
$("again").onclick=async()=>{say("Looking for networks");try{const r=await ask("/again","");if(!r.ok)return say("The board could not start a search. Try again in a moment.","bad")}catch(e){return say(gone,"bad")}nets()};
$("see").onclick=()=>{const on=$("pass").type=="password";$("pass").type=on?"text":"password";$("see").setAttribute("aria-pressed",on);$("bar").style.display=on?"none":""};
$("form").onsubmit=async e=>{e.preventDefault();if(busy)return;const ssid=$("ssid").value,pass=$("pass").value;
if(!ssid)return say("Type the name of the network","bad");if(new Blob([ssid]).size>32)return say("That name is too long for a WiFi","bad");
if(pass&&pass.length<8)return say("A WiFi password has 8 characters or more","bad");
document.activeElement.blur();work(true);say("Joining "+ssid+". This takes up to 45 seconds.");
try{const r=await ask("/join",JSON.stringify({ssid,pass}));if(!r.ok){work(false);return say(r.status==409?"The board is still trying a network. Press Join again in a moment.":"The board does not take that name or password","bad")}}catch(e){}
let miss=0;for(;;){await nap(1000);let r;try{r=await(await ask("/state")).json()}catch(e){if(++miss==3)say("The phone lost the hotspot. The board's own screen says how it went.","bad");continue}
if(miss>2)say("Joining "+ssid);miss=0;if(r.step=="trying")continue;work(false);
if(r.step=="joined"){done=true;$("form").hidden=$("back").hidden=true;return say("The board joined "+ssid+" and keeps it. You can put the phone away.","good")}
return say(r.unsaved?"The board joined, but could not save the network. Restart it and try again.":word[r.met]||"The board could not join"+(r.reason?" (WiFi reason "+r.reason+")":"")+". Try again.","bad")}};
(async()=>{await nets();while(!done){await nap(5000);if(busy||done)continue;try{await ask("/state");if(lost>1)say("The board answers again");lost=0}catch(e){if(++lost==2)say(gone,"bad")}}})();
</script></body></html>
)html";

}  // namespace spot
