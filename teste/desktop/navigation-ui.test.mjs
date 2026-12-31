import assert from "node:assert/strict";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { resolve, join } from "node:path";
const desktop = process.env.UGEE_DESKTOP ? resolve(process.env.UGEE_DESKTOP) : fileURLToPath(new URL("../../desktop/", import.meta.url));
const {JSDOM} = createRequire(join(desktop,"package.json"))("jsdom");
const dist=join(desktop,"dist");
const dom=new JSDOM(readFileSync(join(dist,"index.html"),"utf8"),{url:"http://127.0.0.1:1420/",runScripts:"outside-only",pretendToBeVisual:true});
const w=dom.window, d=w.document, $=id=>d.getElementById(id);
const script=readFileSync(join(dist,"assets",readdirSync(join(dist,"assets")).find(name=>name.endsWith(".js"))),"utf8");
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(predicate,message) {
  for(let i=0;i<160;i++){if(predicate())return;await wait(10)}
  throw new Error("timeout: "+message);
}
const key=(value,repeat=false)=>(d.activeElement ?? w).dispatchEvent(new w.KeyboardEvent("keydown",{key:value,repeat,bubbles:true,cancelable:true}));
const gamepad={connected:true,id:"Generic USB Controller",mapping:"",buttons:Array.from({length:16},()=>({pressed:false,value:0})),axes:[0,0]};
const press=async index=>{gamepad.buttons[index].pressed=true;await wait(55);gamepad.buttons[index].pressed=false;await wait(55)};
w.navigator.getGamepads=()=>[gamepad];
w.fetch=async()=>{throw new Error("theme unavailable in fixture")};
w.HTMLElement.prototype.scrollIntoView=function(){};
w.HTMLElement.prototype.scrollTo=function(){};
w.ResizeObserver=class{observe(){}disconnect(){}};
w.HTMLMediaElement.prototype.pause=function(){};
w.HTMLMediaElement.prototype.load=function(){};
w.HTMLMediaElement.prototype.play=function(){return Promise.resolve()};
const errors=[];w.addEventListener("error",event=>errors.push(event.message));
const platform={stableKey:"sample",id:"test",name:"Plataforma 1",themeId:"default",romDirectory:"D:/UGEE/roms/test",gamelistPath:"D:/UGEE/roms/test/gamelist.xml",gamelistGenerated:false,acceptedExtensions:[".rom"],romFileCount:447,emulatorCount:1,coreCount:1,emulators:[{id:"libretro",cores:["testcore"]}],romPathTemplate:"roms/test"};
const platform2={...platform,stableKey:"other",id:"other",name:"Plataforma 2",gamelistPath:"D:/UGEE/roms/other/gamelist.xml"};
const entry=index=>({originalIndex:index,kind:"game",name:"Jogo "+String(index+1),path:"./test-"+index+".rom",description:"Synthetic fixture",isFavorite:false,isRecent:false,hasImage:false,hasVideo:true,hasMarquee:false,hasFanart:false});
const page=p=>({platformId:"test",gamelistPath:platform.gamelistPath,catalogGameCount:447,previewVideoIndices:[],page:p,pageSize:40,totalEntries:447,totalPages:12,entries:Array.from({length:Math.min(40,447-(p-1)*40)},(_,i)=>entry((p-1)*40+i))});
const profile={id:"directions-only",displayName:"Direcional personalizado",deadzonePercent:16,bindingCount:4,bindings:[
 {control:"left",source:{kind:"axis",index:0,direction:"negative"}},
 {control:"right",source:{kind:"axis",index:0,direction:"positive"}},
 {control:"up",source:{kind:"axis",index:1,direction:"negative"}},
 {control:"down",source:{kind:"axis",index:1,direction:"positive"}}
]};
let pendingPage=null, calls=[], queryCalls=[], primeCalls=[], launches=[], rejectLaunch=null, listener, callbacks=new Map(), nextCB=0;
w.__TAURI_INTERNALS__={
 transformCallback(callback){const id=++nextCB;callbacks.set(id,callback);return id},
 invoke(command,args){
   switch(command){
     case "plugin:event|listen":if(args.event==="ugee-game-finished")listener=callbacks.get(args.handler);return Promise.resolve(1);
     case "app_info":return Promise.resolve({name:"UGEE",version:"test",engine:"mock"});
     case "get_installation_info":return Promise.resolve({rootDirectory:"D:/UGEE",configDirectory:"D:/UGEE/config",systemsPath:"D:/UGEE/config/es_systems.cfg",settingsPath:"D:/UGEE/config/es_settings.cfg",romsDirectory:"D:/UGEE/roms",source:"mock",configFilesFound:true,romsDirectoryExists:true});
     case "load_platform_catalog":return Promise.resolve({platforms:[platform,platform2],platformCount:2,uniquePlatformIds:2,emulatorBindings:2,distinctEmulators:1,coreBindings:2,distinctCores:1,duplicateIds:[],platformsWithoutEmulators:0,romsDirectory:"D:/UGEE/roms",romsDirectoryExists:true});
     case "load_platform_games":
       calls.push(args.page);queryCalls.push({...args});
       if(args.page!==1) return new Promise((resolve,reject)=>{pendingPage={page:args.page,resolve,reject}});
       return Promise.resolve({...page(1),gamelistPath:args.gamelistPath});
     case "load_input_profiles":return Promise.resolve({sourceFile:"mock",profiles:[profile]});
     case "load_game_carousel_assets":return Promise.resolve([]);
     case "load_game_details":return Promise.resolve({...entry(args.entryIndex),mediaAssets:[],imageDataUrl:null,screenshotDataUrl:null,fanartDataUrl:null,videoDataUrl:"data:video/mp4;base64,AAAA"});
     case "prime_game_launch":primeCalls.push(args.entryIndex);return Promise.resolve(true);
     case "start_game_session":launches.push(args.entryIndex);return new Promise((resolve,reject)=>{rejectLaunch=reject;});
     case "list_game_sessions":return Promise.resolve([]);
     default:return Promise.resolve(null);
   }
 }
};
const screen=()=>$("workspace").dataset.consoleScreen;
const selected=()=>Number($("game-carousel").querySelector(".carousel-card.is-selected")?.dataset.itemId ?? -1);
const noDrawers=()=>[$("console-games-drawer"),$("console-menu-drawer"),$("launch-panel"),$("ugee-options")].every(x=>x.hidden);
const resolvePage=()=>{const pending=pendingPage;pendingPage=null;pending.resolve(page(pending.page));};
const failLaunch=async()=>{rejectLaunch(new Error("falha de teste"));await until(()=>!$("console-launch-toggle").disabled,"launch failure recovery")};
try{
 w.eval(script);
 await until(()=>$("console-game-count").textContent==="447" && $("input-profile-select").value==="directions-only","initial catalog");
 // Explicit keys work without relying on a carousel element's focus.
 d.body.focus();
 key("a");
 await until(()=>screen()==="games" && selected()===0,"keyboard A enters platform");
 assert.ok(noDrawers());
 await until(()=>primeCalls.includes(0),"first game speculative preload");
 key("ArrowRight");assert.equal(selected(),1);
 key("ArrowLeft");assert.equal(selected(),0,"left no longer exits games");
 key("ArrowDown");assert.equal(selected(),1);
 key("ArrowUp");assert.equal(selected(),0);
 key("ArrowRight");key("ArrowRight");key("ArrowRight");
 await until(()=>primeCalls.includes(3),"latest selection preloaded");
 assert.ok(!primeCalls.includes(1)&&!primeCalls.includes(2));
 assert.equal(launches.length,0);
 key("ArrowLeft");key("ArrowLeft");key("ArrowLeft");assert.equal(selected(),0);
 // A real user selecting last item of page 1 then scrolling rapidly.
 const last=$("game-carousel").querySelector('[data-item-id="39"]');
 assert.ok(last,"wrapped marquee is visible");
 last.click();assert.equal(selected(),39);
 key("ArrowRight");await until(()=>pendingPage?.page===2,"request next page");
 for(let i=0;i<5;i++)key("ArrowRight",true);
 for(let i=0;i<4;i++)$( "game-carousel" ).dispatchEvent(new w.WheelEvent("wheel",{deltaY:120,cancelable:true,bubbles:true}));
 assert.ok(noDrawers(),"pagination may never open search drawer");
 assert.equal(selected(),39,"old selection stays while loading");
 assert.equal($("console-game-count").textContent,"447");
 assert.equal(calls.filter(p=>p===2).length,1,"only one page request");
 // Confirm during page load is queued once, not the old game.
 key("a");key("a");assert.equal(launches.length,0);
 resolvePage();
 await until(()=>launches.length===1,"queued A selects destination");
 assert.deepEqual(launches,[40]);
 assert.ok(noDrawers());
 assert.equal($("game-carousel").querySelector(".carousel-empty"),null,"stale empty label removed");
 await failLaunch();
 // B closes intentional options, drawer, menu before returning to platforms.
 key("x");assert.equal($("ugee-options").hidden,false);
 assert.equal($("launch-panel").hidden,true);
 assert.equal(d.activeElement.dataset.optionId,"search");
 if(process.env.UGEE_MENU_SNAPSHOT){
   const snapshot=dom.serialize().replace(/<script[^>]*src="[^"]+"[^>]*><\/script>/g,"")
    .replace("</body>", "<script>document.querySelector('[data-option-id=search]').focus()</script></body>");
   writeFileSync(process.env.UGEE_MENU_SNAPSHOT,snapshot);
 }
 key("ArrowDown");assert.equal(d.activeElement.dataset.optionId,"letter");
 key("ArrowRight");assert.match(d.activeElement.textContent,/A/);
 key("b");assert.ok(noDrawers());assert.equal(screen(),"games");
 key("x");key("ArrowDown");assert.match(d.activeElement.textContent,/Todas/,"cancel did not apply letter");
 key("b");
 key("y");assert.equal($("ugee-options").hidden,false);
 assert.equal($("ugee-options-title").textContent,"Menu principal");
 d.querySelector('[data-option-id="browse"]').click();
 assert.equal($("ugee-options-title").textContent,"Opções da biblioteca");
 key("b");assert.equal($("ugee-options-title").textContent,"Menu principal");
 key("b");assert.ok(noDrawers());assert.equal(screen(),"games");
 // Apply sort and prefix through the production IPC arguments.
 key("x");d.querySelector('[data-option-id="sort"]').focus();key("ArrowRight");key("a");
 await until(()=>queryCalls.at(-1).sortMode==="nameAsc","sort sent");
 await until(()=>$("game-carousel").getAttribute("aria-busy")==="false" && !$("console-launch-toggle").disabled,"sorted page loaded");
 key("x");d.querySelector('[data-option-id="letter"]').focus();key("ArrowRight");key("a");
 await until(()=>queryCalls.at(-1).initialLetter==="A","letter sent");
 await until(()=>$("game-carousel").getAttribute("aria-busy")==="false" && !$("console-launch-toggle").disabled,"filtered page loaded");
 key("x");key("a");assert.equal($("ugee-options-title").textContent,"Filtrar jogos");
 const field=$("ugee-options").querySelector('input[type="search"]');field.value="Jogo 2";key("Enter");
 await until(()=>queryCalls.at(-1).searchText==="Jogo 2","search sent");
 assert.equal(queryCalls.at(-1).initialLetter,null);
 await until(()=>$("game-carousel").getAttribute("aria-busy")==="false" && !$("console-launch-toggle").disabled,"searched page loaded");
 assert.deepEqual(launches,[40],"A in modal never launches game");
 key("b");assert.equal(screen(),"platforms");
 // Hardware menu opens only through X on platform view, with real platforms.
 key("x");assert.equal($("ugee-options-title").textContent,"Ir para hardware");
 assert.equal($("ugee-options").querySelectorAll(".ugee-option-row").length,2);
 key("b");assert.ok(noDrawers());
 await press(9);assert.equal($("ugee-options-title").textContent,"Acesso rápido");
 await press(1);assert.ok(noDrawers());
 // Physical A and B work even with custom directions-only profile.
 await press(0);await until(()=>screen()==="games","gamepad A");
 await press(1);await until(()=>screen()==="platforms","gamepad B");
 // Test platform navigation in either axis / keyboard.
 key("ArrowDown");
 await until(()=>$("selected-platform-name").textContent.includes("Plataforma 2"),"platform navigation down");
 key("ArrowUp");await until(()=>$("selected-platform-name").textContent.includes("Plataforma 1"),"platform navigation up");
 key("a");await until(()=>screen()==="games"&&selected()===0,"reenter games");
 // B cancels queued A at async boundary, even if late response arrives.
 key("ArrowLeft");await until(()=>pendingPage?.page===12,"wrap to last page");
 key("a");key("b");assert.equal(screen(),"platforms");
 resolvePage();await wait(100);
 assert.deepEqual(launches,[40],"cancelled launch cannot fire on late page");
 assert.ok(noDrawers());
 key("a");await until(()=>screen()==="games"&&selected()===446,"last page selected");
 assert.equal($("game-carousel").querySelector(".carousel-empty"),null);
 // Calibration of non-standard physical A and B, persisted for this device.
 d.querySelector('[data-nav="settings"]').click();
 d.querySelector('[data-map-face="a"]').click();await wait(45);await press(5);
 assert.match($("controller-mapping-status").textContent,/A: botão 5/);
 d.querySelector('[data-map-face="b"]').click();await wait(45);await press(6);
 assert.match($("controller-mapping-status").textContent,/B: botão 6/);
 const stored=JSON.parse(w.localStorage.getItem("ugee.controllerFaceMapping.v1"));
 assert.deepEqual(Object.values(stored)[0],{a:5,b:6});
 d.querySelector('[data-nav="library"]').click();
 await press(5);await until(()=>screen()==="games","calibrated A");
 await press(6);await until(()=>screen()==="platforms","calibrated B");
 // Screen buttons use the same dispatcher.
 $("console-enter-platform").click();assert.equal(screen(),"games");
 $("console-back-platforms").click();assert.equal(screen(),"platforms");
 key("Enter");assert.equal(screen(),"games");
 key("Escape");assert.equal(screen(),"platforms");
 assert.deepEqual(errors,[]);
 assert.ok(listener);
 console.log("PASS: debounced selected-game warming; 447 games / 12 pages; rapid cross-page navigation, queued A, cancelled pending A, no unexpected drawer/stale placeholder, keyboard A/B and all arrows, standard fallbacks, custom USB calibration and mouse buttons");
}finally{dom.window.close()}
