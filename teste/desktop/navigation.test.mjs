import assert from "node:assert/strict";
import test from "node:test";
import { GamepadEdges } from "../../desktop/src/game-session.ts";
import { keyboardControl, mappedControls, pageStep, updateFaceMapping } from "../../desktop/src/navigation.ts";
const pad = (buttons = [], axes = [0,0], mapping = "standard", values = {}) => ({
  mapping, buttons: Array.from({length:16}, (_, index) => ({pressed: buttons.includes(index), value: values[index] ?? 0})), axes
});
const profile = {deadzonePercent:16, bindings:[
  {control:"left",source:{kind:"axis",index:0,direction:"negative"}},
  {control:"right",source:{kind:"axis",index:0,direction:"positive"}},
  {control:"up",source:{kind:"axis",index:1,direction:"negative"}},
  {control:"down",source:{kind:"axis",index:1,direction:"positive"}}
]};
test("keyboard A/B and Enter/Esc have the same semantics, case insensitive", () => {
  for(const key of ["a","A","Enter"]) assert.equal(keyboardControl(key),"a");
  for(const key of ["b","B","Escape","Backspace"]) assert.equal(keyboardControl(key),"b");
  assert.equal(keyboardControl("X"),"x");
  assert.equal(keyboardControl("Y"),"y");
  assert.equal(keyboardControl("ArrowLeft"),"left");
  assert.equal(keyboardControl("ArrowRight"),"right");
  assert.equal(keyboardControl("ArrowUp"),"up");
  assert.equal(keyboardControl("ArrowDown"),"down");
  assert.equal(keyboardControl("Tab"),null);
});
test("analog-only profile retains A/B/X/Y and D-pad", () => {
  const active = mappedControls(pad([0,1,2,3,12,15]),profile);
  for(const action of ["a","b","x","y","up","right"]) assert.ok(active.has(action));
});
test("button analog value works even when pressed flag is false", () => {
  assert.ok(mappedControls(pad([], [0,0], "", {0:0.9,1:0.8}),null).has("a"));
  assert.ok(mappedControls(pad([], [0,0], "", {0:0.9,1:0.8}),null).has("b"));
});
test("custom profile takes priority over standard defaults", () => {
  const custom={...profile,bindings:[...profile.bindings,{control:"a",source:{kind:"button",index:5}}]};
  assert.equal(mappedControls(pad([0]),custom).has("a"),false);
  assert.ok(mappedControls(pad([5]),custom).has("a"));
  assert.ok(mappedControls(pad([1]),custom).has("b"));
});
test("calibration reserves buttons and avoids simultaneous confirm/cancel", () => {
  const manual=updateFaceMapping(updateFaceMapping({},"a",5),"b",6);
  assert.deepEqual([...mappedControls(pad([5]),profile,manual)],["a"]);
  assert.deepEqual([...mappedControls(pad([6]),profile,manual)],["b"]);
  assert.equal(mappedControls(pad([0]),profile,manual).has("a"),false);
  const updated=updateFaceMapping(manual,"b",5);
  assert.equal(updated.a,undefined);
  assert.equal(updated.b,5);
});
test("after gameplay an axis held or drifting does not prevent a fresh A/B", () => {
  const edges = new GamepadEdges();
  edges.suspend();
  assert.deepEqual(edges.read(new Set(["left","a"]),true),[]);
  assert.deepEqual(edges.read(new Set(["left","a"]),false),[]);
  assert.deepEqual(edges.read(new Set(["left"]),false),[]);
  assert.deepEqual(edges.read(new Set(["left","b"]),false),["b"]);
  assert.deepEqual(edges.read(new Set(["left","b","a"]),false),["a"]);
});
test("page 1 item 40 leads to page 2 item 41; previous returns to last", () => {
  assert.deepEqual(pageStep(Array.from({length:40},(_,i)=>i),39,1,12,1),{kind:"page",page:2,last:false});
  assert.deepEqual(pageStep([40,41,42],40,2,12,-1),{kind:"page",page:1,last:true});
});
test("page navigation wraps the full library and handles short last page", () => {
  assert.deepEqual(pageStep([440,441,442,443,444,445,446],446,12,12,1),{kind:"page",page:1,last:false});
  assert.deepEqual(pageStep([0,1,2],0,1,12,-1),{kind:"page",page:12,last:true});
  assert.deepEqual(pageStep([21,22,23],23,1,1,1),{kind:"select",index:21});
  assert.deepEqual(pageStep([],null,1,1,1),{kind:"none"});
});

test("synchronous recovery marks only the buttons already held", () => {
  const edges = new GamepadEdges();
  edges.read(new Set(["a"]),true);
  edges.synchronize(new Set(["left"]));
  assert.deepEqual(edges.read(new Set(["left","a"]),false),["a"]);
});
