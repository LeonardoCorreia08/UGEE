import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { resolve, join } from "node:path";
const desktop = process.env.UGEE_DESKTOP ? resolve(process.env.UGEE_DESKTOP) : fileURLToPath(new URL("../../desktop/", import.meta.url));
const require = createRequire(join(desktop, "package.json"));
const { JSDOM } = require("jsdom");
const dist = join(desktop, "dist");
const html = readFileSync(join(dist, "index.html"), "utf8");
const script = readFileSync(join(dist, "assets", readdirSync(join(dist, "assets")).find(x => x.endsWith(".js"))), "utf8");
const dom = new JSDOM(html, {url:"http://127.0.0.1:1420/", runScripts:"outside-only", pretendToBeVisual:true});
const w=dom.window;
const wait = ms => new Promise(resolve => setTimeout(resolve,ms));
async function until(predicate) {
  for(let i=0;i<100;i++){if(predicate())return;await wait(10)}
  throw new Error("timed out waiting for app state");
}
const err = [];
w.addEventListener("error",e=>err.push(e.message));
w.fetch = async()=>{throw new Error("theme unavailable in fixture")};
w.HTMLElement.prototype.scrollIntoView=function(){};
w.HTMLElement.prototype.scrollTo=function(){};
w.ResizeObserver=class{observe(){}disconnect(){}};
const video=w.document.getElementById("game-video");
let plays=0, pauses=0;
w.HTMLMediaElement.prototype.pause=function(){pauses++};
w.HTMLMediaElement.prototype.load=function(){};
w.HTMLMediaElement.prototype.play=function(){plays++; return Promise.resolve()};
let gamepadButtons = Array.from({length:16},()=>({pressed:false}));
w.navigator.getGamepads=()=>[{connected:true, id:"Mock Standard Pad", mapping:"standard", buttons:gamepadButtons, axes:[0,0]}];
const platform={stableKey:"demo", id:"nes", name:"Plataforma de teste", themeId:"nes", romDirectory:"D:/UGEE/roms/demo", gamelistPath:"D:/UGEE/demo.xml", gamelistGenerated:false, acceptedExtensions:[".nes"], romFileCount:1, emulatorCount:1, coreCount:1, emulators:[{id:"libretro",cores:["nestopia"]}], romPathTemplate:"roms/demo"};
const entry={originalIndex:0,kind:"game",name:"ROM de teste",path:"./demo.nes",description:"Demo",isFavorite:false,isRecent:false,hasImage:false,hasVideo:true,hasMarquee:false,hasFanart:false};
const detail={...entry,mediaAssets:[],imageDataUrl:null,screenshotDataUrl:null,fanartDataUrl:null,videoDataUrl:"data:video/mp4;base64,AAAA"};
let startedProfiles=[], offlineJobs=0, detailsRequests=0, pendingDetail, primeRequests=0, pendingPrime, startRequests=0, pendingStart, rejectStart, sessions=[], listenerCallback, callbacks=new Map(), nextCB=0;
w.__TAURI_INTERNALS__={
 transformCallback(callback){const id=++nextCB; callbacks.set(id,callback);return id},
 invoke(command,args){
   switch(command){
   case "plugin:event|listen":if(args.event==="ugee-game-finished")listenerCallback=callbacks.get(args.handler);return Promise.resolve(1);
   case "app_info":return Promise.resolve({name:"UGEE",version:"test",engine:"mock"});
   case "get_installation_info":return Promise.resolve({rootDirectory:"D:/UGEE", configDirectory:"D:/UGEE/config",systemsPath:"D:/UGEE/config/es_systems.cfg",settingsPath:"D:/UGEE/config/es_settings.cfg",romsDirectory:"D:/UGEE/roms",source:"mock",configFilesFound:true,romsDirectoryExists:true});
   case "load_platform_catalog":return Promise.resolve({platforms:[platform],platformCount:1,uniquePlatformIds:1,emulatorBindings:1,distinctEmulators:1,coreBindings:1,distinctCores:1,duplicateIds:[],platformsWithoutEmulators:0,romsDirectory:"D:/UGEE/roms",romsDirectoryExists:true});
   case "load_platform_games":return Promise.resolve({platformId:"nes",gamelistPath:platform.gamelistPath,catalogGameCount:1,previewVideoIndices:[0],page:1,pageSize:50,totalEntries:1,totalPages:1,entries:[entry]});
   case "load_input_profiles":return Promise.resolve({sourceFile:null,profiles:[]});
   case "load_game_carousel_assets":return Promise.resolve([]);
   case "load_game_details":
     detailsRequests++;
     if(detailsRequests===2)return new Promise(resolve=>{pendingDetail=resolve});
     return Promise.resolve(detail);
   case "start_evolution_remaster":
   case "get_evolution_remaster_status":
   case "activate_evolution_remaster": offlineJobs++; throw new Error("AGE must not use offline remaster");
   case "prime_game_launch":
     primeRequests++; assert.equal(args.entryIndex,0);
     return new Promise(resolve=>{pendingPrime=resolve;});
   case "start_game_session":
     startedProfiles.push(args.visualProfile);
     startRequests++;
     assert.equal(args.entryIndex,0);
     assert.equal(args.coreId,"nestopia");
     assert.equal(video.muted,true);
     assert.equal(video.hasAttribute("src"),false);
     return new Promise((resolve,reject)=>{pendingStart=resolve;rejectStart=reject});
   case "list_game_sessions":return Promise.resolve(sessions);
   default:return Promise.resolve(null);
   }
 }
};
try {
 w.eval(script);
 await until(()=>detailsRequests===1 && plays>0);
 await until(()=>primeRequests===1);
 assert.equal(startRequests,0,"preload never launches an emulator");
 assert.equal(video.muted,false);
 w.document.getElementById("console-enter-platform").click();
 await until(()=>detailsRequests===2);
 const a=w.document.getElementById("console-launch-toggle");
 assert.equal(a.disabled,false,"A enabled even when metadata pending");
 // AGE must be selectable on a non-Atari platform via the real gamepad navigation.
 const press=async i=>{gamepadButtons[i].pressed=true;await wait(60);gamepadButtons[i].pressed=false;await wait(60)};
 await press(2); // X, opens options
 const select=w.document.getElementById("visual-profile-select");
 const modal=w.document.getElementById("ugee-options");
 assert.equal(modal.hidden,false);
 assert.equal(w.document.getElementById("launch-panel").hidden,true,"technical box never shown");
 assert.equal(w.document.activeElement.dataset.optionId,"search","X opens central menu");
 // Move focus from search through the navigation groups, then open game options.
 for(let i=0;i<8;i++) await press(13);
 assert.equal(w.document.activeElement.dataset.optionId,"game");
 await press(0);
 assert.equal(w.document.activeElement.dataset.optionId,"profile");
 assert.equal(select.options.length,4);
 assert.equal([...select.options].filter(o=>o.disabled).length,0);
 await press(14);
 assert.equal(select.value,"evolution");
 assert.match(w.document.getElementById("ugee-options-description").textContent,/Bloco 9 AGE/);
 await press(1); // B back to options list
 assert.equal(modal.hidden,false);
 await press(1); // B closes menu
 assert.equal(modal.hidden,true);
 assert.equal(w.document.getElementById("launch-panel").hidden,true);
 assert.equal(offlineJobs,0);
 // A physical gamepad button has no loaded custom profile.
 gamepadButtons[0].pressed=true;
 await until(()=>startRequests===1);
 assert.equal(primeRequests,1,"A does not await pending preload");
 pendingPrime(true);
 a.click(); w.dispatchEvent(new w.KeyboardEvent("keydown",{key:"Enter",repeat:true,cancelable:true}));
 pendingDetail(detail);
 await wait(50);
 assert.equal(startRequests,1);
 assert.deepEqual(startedProfiles,["evolution"]);
 assert.equal(video.hasAttribute("src"),false,"late media cannot restart");
 const session={id:1,platformId:"nes",gamePath:entry.path,emulatorId:"libretro",coreId:"nestopia",processId:1218,state:{state:"running"},elapsedMs:0};
 sessions=[session];
 pendingStart({session,persistenceWarning:null});
 await wait(50);
 assert.equal(a.disabled,true);
 assert.ok(!w.document.body.textContent.includes("PID 1218"));
 sessions=[{...session,state:{state:"exited",code:0}}];
 assert.ok(listenerCallback);
 listenerCallback({payload:1});
 await until(()=>detailsRequests===3 && video.hasAttribute("src"));
 assert.equal(a.disabled,false);
 await wait(50);
 assert.equal(startRequests,1,"held A does not relaunch after exit");
 gamepadButtons[0].pressed=false;
 await wait(50);
 a.click();
 await until(()=>startRequests===2);
 rejectStart(new Error("falha simulada"));
 await until(()=>!a.disabled && video.hasAttribute("src"));
 assert.ok(w.document.getElementById("toast").textContent.includes("Falha ao iniciar"));
 assert.ok(pauses>0);
 assert.deepEqual(startedProfiles,["evolution","evolution"]);
 assert.equal(offlineJobs,0);
 assert.deepEqual(err,[]);
 console.log("PASS: nonblocking speculative preload, AGE selected through central X menu/left/B/A, no offline job, built UI, gamepad A without profile, late video, duplicate click, PID hidden, exit and same selection, launch error recovery");
} finally {dom.window.close()}
