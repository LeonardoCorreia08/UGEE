import assert from "node:assert/strict";
import test from "node:test";
import { GameSessionGate, GamepadEdges, standardControls, suspendPreview } from "../../desktop/src/game-session.ts";

test("A, double click and Enter share one gate until process exits", () => {
  const gate = new GameSessionGate();
  assert.equal(gate.begin(), true);
  assert.equal(gate.begin(), false);
  assert.equal(gate.starting, true);
  assert.equal(gate.started(12), false);
  assert.equal(gate.activeId, 12);
  assert.equal(gate.begin(), false);
  assert.equal(gate.finished(11), false);
  assert.equal(gate.blocked, true);
  assert.equal(gate.finished(12), true);
  assert.equal(gate.begin(), true);
});

test("fast emulator exit before IPC response unlocks exactly once", () => {
  const gate = new GameSessionGate();
  gate.begin();
  assert.equal(gate.finished(21), false);
  assert.equal(gate.started(21), true);
  assert.equal(gate.finished(21), false);
  assert.equal(gate.blocked, false);
});

test("failed start releases gate and permits retry", () => {
  const gate = new GameSessionGate();
  gate.begin();
  gate.failed();
  assert.equal(gate.blocked, false);
  assert.equal(gate.begin(), true);
});

test("stale exit from old session does not unlock current process", () => {
  const gate = new GameSessionGate();
  gate.begin();
  gate.finished(1);
  assert.equal(gate.started(2), false);
  assert.equal(gate.finished(1), false);
  assert.equal(gate.activeId, 2);
});

test("A is an edge, not repeated while held", () => {
  const edges = new GamepadEdges();
  assert.deepEqual(edges.read(new Set(["a"]), false), ["a"]);
  assert.deepEqual(edges.read(new Set(["a"]), false), []);
  edges.read(new Set(), false);
  assert.deepEqual(edges.read(new Set(["a"]), false), ["a"]);
});

test("controller held through game exit cannot relaunch", () => {
  const edges = new GamepadEdges();
  assert.deepEqual(edges.read(new Set(["a"]), false), ["a"]);
  edges.suspend();
  assert.deepEqual(edges.read(new Set(["a"]), true), []);
  assert.deepEqual(edges.read(new Set(["a"]), false), []);
  assert.deepEqual(edges.read(new Set(), false), []);
  assert.deepEqual(edges.read(new Set(["a"]), false), ["a"]);
});

test("standard Xbox mapping works before profile loads", () => {
  const buttons = Array.from({length: 16}, (_, i) => ({pressed: [0, 1, 2, 3, 12].includes(i)}));
  assert.deepEqual([...standardControls({buttons, axes: [0.1, 0.8]})], ["a","b","x","y","up","down"]);
});

test("preview mutes before pause and releases original source", () => {
  const calls = [];
  const media = {
    _muted: false, hidden: false, source: true,
    set muted(v) { calls.push("mute"); this._muted = v; },
    pause() { assert.equal(this._muted, true); calls.push("pause"); },
    hasAttribute(name) { assert.equal(name, "src"); return this.source; },
    removeAttribute(name) { assert.equal(name, "src"); this.source = false; calls.push("remove"); },
    load() { calls.push("load"); }
  };
  suspendPreview(media);
  assert.equal(media.hidden, true);
  assert.equal(media.source, false);
  assert.deepEqual(calls, ["mute","pause","remove","load"]);
  calls.length = 0;
  suspendPreview(media);
  assert.deepEqual(calls, ["mute","pause"]);
});
