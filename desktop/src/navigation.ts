/** All input sources feed the same logical commands. */
export type NavigationControl = "up" | "down" | "left" | "right" | "a" | "b" | "x" | "y" | "select" | "start";
export type FaceControl = "a" | "b" | "x" | "y";
export const FACE_CONTROLS: readonly FaceControl[] = ["a", "b", "x", "y"];
export type FaceMapping = Partial<Record<FaceControl, number>>;
export type InputBinding = {
  control: string;
  source:
    | { kind: "button"; index: number }
    | { kind: "axis"; index: number; direction: "negative" | "positive" }
    | { kind: "hat"; index: number; direction: "up" | "down" | "left" | "right" };
};
export interface InputMappingProfile {
  bindings: InputBinding[];
  deadzonePercent: number;
}

export function keyboardControl(key: string): NavigationControl | null {
  switch (key.toLowerCase()) {
    case "arrowup": return "up";
    case "arrowdown": return "down";
    case "arrowleft": return "left";
    case "arrowright": return "right";
    case "a": case "enter": return "a";
    case "b": case "escape": case "backspace": return "b";
    case "x": return "x";
    case "y": return "y";
    default: return null;
  }
}

export function isDirection(control: string): boolean {
  return ["up", "down", "left", "right"].includes(control);
}

export function buttonPressed(button: Pick<GamepadButton, "pressed" | "value"> | undefined): boolean {
  return Boolean(button?.pressed || (button?.value ?? 0) > 0.5);
}

export function deviceKey(gamepad: Pick<Gamepad, "id" | "mapping" | "buttons" | "axes">): string {
  return JSON.stringify([gamepad.id, gamepad.mapping, gamepad.buttons.length, gamepad.axes.length]);
}

function bindingPressed(gamepad: Pick<Gamepad, "buttons" | "axes">, binding: InputBinding, deadzone: number): boolean {
  const source = binding.source;
  if (source.kind === "button") return buttonPressed(gamepad.buttons[source.index]);
  if (source.kind === "axis") {
    const value = gamepad.axes[source.index] ?? 0;
    return source.direction === "negative" ? value < -deadzone : value > deadzone;
  }
  const dpad = { up: 12, down: 13, left: 14, right: 15 };
  return buttonPressed(gamepad.buttons[dpad[source.direction]]);
}

/** The saved profile takes precedence. Missing commands get standard defaults.
 * The D-pad remains available on standard pads even with an analog-only profile.
 * User calibration has final priority and reserves that physical button.
 */
export function mappedControls(
  gamepad: Pick<Gamepad, "buttons" | "axes" | "mapping">,
  profile: InputMappingProfile | null,
  manual: FaceMapping = {}
): Set<string> {
  const active = new Set<string>();
  const configuredActions = new Set(profile?.bindings.map(b => b.control.toLowerCase()) ?? []);
  const claimedButtons = new Set<number>();
  for (const button of Object.values(manual)) if (Number.isInteger(button)) claimedButtons.add(button!);
  const profileButtonIndices = new Set(profile?.bindings.flatMap(b => b.source.kind === "button" ? [b.source.index] : []) ?? []);
  const deadzone = Math.max(0.25, Math.min(0.9, (profile?.deadzonePercent ?? 35) / 100));

  for (const binding of profile?.bindings ?? []) {
    const action = binding.control.toLowerCase();
    if (manual[action as FaceControl] !== undefined) continue;
    if (binding.source.kind === "button" && claimedButtons.has(binding.source.index)) continue;
    if (bindingPressed(gamepad, binding, deadzone)) active.add(action);
  }
  const buttons: Array<[number, NavigationControl]> = [
    [0,"a"], [1,"b"], [2,"x"], [3,"y"], [8,"select"], [9,"start"],
    [12,"up"], [13,"down"], [14,"left"], [15,"right"]
  ];
  for (const [index, action] of buttons) {
    if (manual[action as FaceControl] !== undefined || claimedButtons.has(index) || profileButtonIndices.has(index)) continue;
    if (configuredActions.has(action) && !((gamepad.mapping === "standard" || gamepad.buttons.length >= 16) && isDirection(action))) continue;
    if (buttonPressed(gamepad.buttons[index])) active.add(action);
  }
  // Always permit standard analog fallback when the profile does not define the direction.
  const [x = 0, y = 0] = gamepad.axes;
  for (const [pressed, direction] of [[x < -deadzone, "left"], [x > deadzone, "right"], [y < -deadzone, "up"], [y > deadzone, "down"]] as const) {
    if (pressed && !configuredActions.has(direction)) active.add(direction);
  }
  for (const action of FACE_CONTROLS) {
    const index = manual[action];
    if (index !== undefined && buttonPressed(gamepad.buttons[index])) active.add(action);
  }
  return active;
}

export function updateFaceMapping(current: FaceMapping, action: FaceControl, index: number): FaceMapping {
  const next = { ...current };
  // A physical button must never confirm and cancel at the same time.
  for (const other of FACE_CONTROLS) if (other !== action && next[other] === index) delete next[other];
  next[action] = index;
  return next;
}

/** Safe paginated navigation without converting a loading page into an empty library. */
export function pageStep(indices: readonly number[], selected: number | null, page: number, totalPages: number, delta: number):
  { kind: "none" } | { kind: "select"; index: number } | { kind: "page"; page: number; last: boolean } {
  if (!indices.length || delta === 0) return { kind: "none" };
  const pos = selected === null ? -1 : indices.indexOf(selected);
  const next = pos < 0 ? 0 : pos + Math.sign(delta);
  if (next < 0) return totalPages > 1
    ? { kind: "page", page: page > 1 ? page - 1 : totalPages, last: true }
    : { kind: "select", index: indices[indices.length - 1] };
  if (next >= indices.length) return totalPages > 1
    ? { kind: "page", page: page < totalPages ? page + 1 : 1, last: false }
    : { kind: "select", index: indices[0] };
  return { kind: "select", index: indices[next] };
}
