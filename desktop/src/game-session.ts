/** Single launch gate shared by mouse, keyboard and gamepad. */
export class GameSessionGate {
  private phase: "idle" | "starting" | "running" = "idle";
  private sessionId: number | null = null;
  private earlyFinish = new Set<number>();

  get blocked(): boolean { return this.phase !== "idle"; }
  get starting(): boolean { return this.phase === "starting"; }
  get activeId(): number | null { return this.sessionId; }

  begin(): boolean {
    if (this.blocked) return false;
    this.phase = "starting";
    this.earlyFinish.clear();
    return true;
  }

  /** Returns true when the emulator already exited before IPC replied. */
  started(id: number): boolean {
    if (this.phase !== "starting") return false;
    if (this.earlyFinish.has(id)) {
      this.failed();
      return true;
    }
    this.earlyFinish.clear();
    this.sessionId = id;
    this.phase = "running";
    return false;
  }

  finished(id: number): boolean {
    if (this.phase === "starting") {
      this.earlyFinish.add(id);
      return false;
    }
    if (this.phase !== "running" || id !== this.sessionId) return false;
    this.failed();
    return true;
  }

  failed(): void {
    this.phase = "idle";
    this.sessionId = null;
    this.earlyFinish.clear();
  }
}

/** Snapshot held controls after resuming, then detect each control independently.
 * A stick that drifts must not keep all face buttons locked indefinitely.
 */
export class GamepadEdges {
  private previous = new Set<string>();
  private needsSnapshot = false;

  suspend(): void { this.needsSnapshot = true; }

  synchronize(active: Set<string>): void {
    this.previous = new Set(active);
    this.needsSnapshot = false;
  }

  read(active: Set<string>, blocked: boolean): string[] {
    if (blocked) {
      this.previous = new Set(active);
      this.needsSnapshot = true;
      return [];
    }
    if (this.needsSnapshot) {
      this.previous = new Set(active);
      this.needsSnapshot = false;
      return [];
    }
    const pressed = [...active].filter(control => !this.previous.has(control));
    this.previous = new Set(active);
    return pressed;
  }
}

export function standardControls(gamepad: Pick<Gamepad, "buttons" | "axes">): Set<string> {
  const active = new Set<string>();
  const buttons: [number, string][] = [[0,"a"],[1,"b"],[2,"x"],[3,"y"],[8,"select"],[9,"start"],[12,"up"],[13,"down"],[14,"left"],[15,"right"]];
  for (const [index, control] of buttons) if (gamepad.buttons[index]?.pressed) active.add(control);
  const [x = 0, y = 0] = gamepad.axes;
  if (x < -0.35) active.add("left");
  if (x > 0.35) active.add("right");
  if (y < -0.35) active.add("up");
  if (y > 0.35) active.add("down");
  return active;
}

/** Immediately suspend sound and cancel pending playback/stream reads. */
export function suspendPreview(media: Pick<HTMLVideoElement, "muted" | "pause" | "hasAttribute" | "removeAttribute" | "load" | "hidden">): void {
  media.muted = true;
  media.pause();
  if (media.hasAttribute("src")) {
    media.removeAttribute("src");
    media.load();
  }
  media.hidden = true;
}
