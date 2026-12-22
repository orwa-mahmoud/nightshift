import { Color, Group, Mesh, MeshBasicMaterial, type Object3D, Vector3 } from "three";
import { STATION_STATES } from "../replay";
import { type Chair, type DeskSize, SIDES } from "../seating";
import type { Paper } from "../stage";
import { SEAT_HEIGHT } from "./bench";
import { PACE } from "./errands";
import { type FloorPalette, MATERIALS } from "./palette";
import { chairOf, DESK, PAPER, SCREEN, widthOf, WORKPLACE } from "./plan";
import { at, badge, block, discard, drawing, FONT, fuse, named, nameTag, post, shadowless, type Solid, writeLines } from "./shapes";

const TOP = DESK.top;
const HEIGHT = DESK.height;
const [WIDE, TALL] = [576, 384];
const EASE = 9;
/** What nobody sits at has no colour of its own. */
const VACANT = MATERIALS.metal;

/** Where the mug stands at a workplace, clear of the papers on either side. */
const MUG = { x: 0.8, z: -0.2 } as const;

/** What a screen shows: the number and the words of the item in hand, over a few lines of work. */
const drawScreen = (paper: Paper | null, color: string) =>
  drawing(WIDE, TALL, (context) => {
    context.fillStyle = MATERIALS.screen;
    context.fillRect(0, 0, WIDE, TALL);
    if (paper === null) return;
    context.fillStyle = color;
    context.beginPath();
    context.roundRect(28, 28, 108, 92, 20);
    context.fill();
    context.fillStyle = "#ffffff";
    context.font = `700 64px ${FONT}`;
    context.textAlign = "center";
    context.textBaseline = "middle";
    context.fillText(String(paper.number), 82, 78, 92);
    context.textAlign = "start";
    context.font = `600 42px ${FONT}`;
    const lines = writeLines(context, paper.title, 160, 54, WIDE - 188, 50, 3);
    const below = Math.max(150, 54 + lines * 50 + 16);
    if (paper.state === STATION_STATES.review) {
      // A glass held over the work.
      context.strokeStyle = color;
      context.lineWidth = 14;
      context.lineCap = "round";
      context.beginPath();
      context.arc(WIDE / 2 - 14, below + 72, 48, 0, Math.PI * 2);
      context.moveTo(WIDE / 2 + 22, below + 108);
      context.lineTo(WIDE / 2 + 66, below + 150);
      context.stroke();
      return;
    }
    context.fillStyle = color;
    [[0, 300], [44, 220], [44, 330], [88, 180], [44, 260], [0, 140]].forEach(([left = 0, length = 0], index) => {
      if (below + index * 34 > TALL - 34) return;
      context.globalAlpha = index % 3 === 1 ? 0.5 : 0.9;
      context.fillRect(36 + left, below + index * 34, length, 14);
    });
    context.globalAlpha = 1;
  });

/** A chair in the colour of whoever sits on it. */
class Seat {
  readonly group = new Group();
  readonly #turns = new Group();
  readonly #tinted: readonly Solid[];

  constructor(chair: Chair) {
    const { x, z, facing } = chairOf(chair);
    const cushion = at(post(0.26, 0.26, 0.07, VACANT), 0, SEAT_HEIGHT - 0.035, 0);
    const back = at(block(0.48, 0.36, 0.088, VACANT), 0, 0.64, -0.274);
    this.#tinted = [cushion, back];
    this.#turns.add(back, at(block(0.074, 0.38, 0.055, MATERIALS.metal), 0, 0.46, -0.315));
    this.group.add(cushion, at(post(0.04, 0.04, 0.3, MATERIALS.metal), 0, 0.25, 0), at(post(0.2, 0.24, 0.07, MATERIALS.metal), 0, 0.06, 0), this.#turns);
    fuse(this.group, cushion, this.#turns);
    at(this.group, x, 0, z);
    this.face(facing);
  }

  tint(colour: string): void {
    for (const part of this.#tinted) part.material.color.set(colour);
  }

  face(angle: number): void {
    this.#turns.rotation.y = angle;
  }
}

/** One place to work at a desk: a screen, a keyboard and a mug. */
class Workplace {
  readonly group = new Group();
  readonly screen: Solid;
  readonly #mug: readonly Solid[];

  constructor(index: number) {
    const stand = at(new Group(), SCREEN.x, TOP, SCREEN.z);
    stand.rotation.y = SCREEN.turn;
    stand.add(at(block(0.4, 0.03, 0.24, MATERIALS.metal, 0.012), 0, 0.015, 0), at(post(0.04, 0.04, 0.2, MATERIALS.metal), 0, 0.1, -0.02), at(block(1.16, 0.8, 0.07, MATERIALS.shell, 0.035), 0, 0.58, 0));
    this.screen = at(block(1.08, 0.72, 0.02, "#ffffff", 0.01, { roughness: 1, emissive: new Color("#ffffff"), emissiveIntensity: 0.95 }), 0, 0.58, 0.04);
    this.screen.name = "screen";
    this.screen.castShadow = false;
    stand.add(this.screen);
    const keyboard = at(block(0.6, 0.03, 0.2, MATERIALS.shell, 0.012), 0.24, TOP + 0.015, 0.3);
    keyboard.rotation.y = chairOf({ side: SIDES.near, index }).facing + Math.PI;
    for (const z of [-0.051, 0.016, 0.074]) keyboard.add(at(block(0.515, 0.009, 0.03, MATERIALS.metal, 0.004), 0, 0.015, z));
    this.#mug = shadowless(at(post(0.07, 0.06, 0.14, VACANT), MUG.x, TOP + 0.07, MUG.z), at(block(0.065, 0.08, 0.032, VACANT, 0.015), MUG.x + 0.071, TOP + 0.072, MUG.z));
    this.group.add(stand, keyboard, ...this.#mug, at(post(0.058, 0.058, 0.01, "#492c26"), MUG.x, TOP + 0.141, MUG.z));
    fuse(this.group, this.screen, ...this.#mug);
    this.group.position.x = index * WORKPLACE;
  }

  tint(colour: string): void {
    for (const part of this.#mug) part.material.color.set(colour);
  }

  /** The screen goes dark, with the work still on it, or comes on. */
  wake(on: boolean): void {
    this.screen.material.emissiveIntensity = on ? 0.95 : 0.05;
    this.screen.material.color.set(on ? "#ffffff" : "#3a4056");
  }

  draw(paper: Paper | null, color: string): void {
    this.screen.material.map?.dispose();
    const map = drawScreen(paper, color);
    Object.assign(this.screen.material, { map, emissiveMap: map, needsUpdate: true });
  }
}

/** The coordinator's trays and pen pot. */
const organizer = (): Group => {
  const group = new Group();
  group.add(at(block(2.53, 0.114, 1.064, MATERIALS.woodDark), 0, HEIGHT - 0.06, 0), at(block(0.96, 0.022, 0.5, "#326963", 0.01), 0.25, TOP + 0.001, 0.068));
  for (const x of [-1.055, 0.84]) {
    const tray = at(new Group(), x, TOP, 0.1);
    tray.add(block(0.38, 0.025, 0.47, MATERIALS.metal), at(block(0.38, 0.092, 0.02, MATERIALS.metal), 0, 0.04, -0.23));
    for (const sign of [-1, 1]) tray.add(at(block(0.019, 0.083, 0.47, MATERIALS.metal), sign * 0.187, 0.035, 0));
    group.add(tray);
  }
  return fuse(group.add(at(post(0.064, 0.04, 0.132, MATERIALS.pot), -0.22, TOP + 0.089, 0.325), at(block(0.176, 0.053, 0.14, MATERIALS.ink), -0.22, TOP + 0.03, 0.325)));
};

const keyOf = ({ side, index }: Chair): string => `${side}${String(index)}`;

/**
 * A desk on wheels that everyone on one item shares: a workplace for each who makes the work, a chair
 * across from them for each who reads it, and the item's paper and lamp. The coordinator's own desk is
 * one too, with its trays and no item. It gains workplaces and chairs, and none of them ever moves.
 */
export class Desk {
  readonly group = new Group();
  readonly bubble = new Group();
  readonly speech: Solid;
  readonly #frame = new Group();
  readonly #wheels: Solid[] = [];
  readonly #workplaces: Workplace[] = [];
  readonly #seats = new Map<string, Seat>();
  /** The colour of whoever sits on each chair. */
  readonly #seated = new Map<string, string>();
  readonly #sheet: Solid;
  readonly #lamp = new Group();
  readonly #shade: Solid;
  readonly #glow: MeshBasicMaterial;
  #sign: Object3D | null = null;
  #signed: string | null = null;
  #width = 0;
  /** Where it stands; null while somebody pushes it. */
  #place: { readonly x: number; readonly z: number } | null = null;
  #there = false;
  #paper: Paper | null = null;
  #color: string = MATERIALS.metal;
  #shown = "";
  #lamps = 1;
  #aside = false;

  constructor(readonly id: string, leads: boolean, palette: FloorPalette) {
    if (leads) this.group.add(organizer());
    this.#sheet = named("item-paper", at(block(0.3, 0.014, 0.4, MATERIALS.paper, 0.005), PAPER.x, PAPER.y, PAPER.z));
    this.#sheet.visible = false;

    const arm = at(post(0.018, 0.018, 0.5, MATERIALS.metal), -0.06, 0.26, 0);
    arm.rotation.z = 0.25;
    this.#shade = at(post(0.06, 0.16, 0.16, MATERIALS.bulb, { emissive: new Color(MATERIALS.bulb), emissiveIntensity: 0 }), -0.16, 0.5, 0);
    this.#glow = new MeshBasicMaterial({ color: MATERIALS.bulb, transparent: true, opacity: 0, depthWrite: false });
    this.#lamp.add(at(post(0.11, 0.12, 0.03, MATERIALS.metal), 0, 0.015, 0), arm, this.#shade, at(new Mesh(post(0.14, 0.42, 0.46, MATERIALS.bulb).geometry, this.#glow), -0.16, 0.22, 0));
    fuse(this.#lamp, this.#shade);

    const lit = { emissive: new Color(palette.decision), emissiveIntensity: 0.35 };
    this.speech = block(0.62, 0.5, 0.14, palette.decision, 0.14, lit);
    const tail = at(post(0.09, 0, 0.2, palette.decision, lit), -0.1, -0.31, 0);
    tail.rotation.z = -0.35;
    this.bubble.add(this.speech, tail, at(badge("?", MATERIALS.ink, null, 0.48), 0, 0, 0.1));
    this.bubble.position.set(SCREEN.x, 2.25, SCREEN.z);
    this.group.add(this.#frame, this.#sheet, this.#lamp, this.bubble);
    this.group.scale.setScalar(0);
    this.group.visible = false;
    this.fit({ near: 1, far: 0 });
    this.show(null, palette);
  }

  get screens(): readonly Solid[] {
    return this.#workplaces.map((workplace) => workplace.screen);
  }

  /** Out of the room for good: nothing of it is seen any more. */
  get gone(): boolean {
    return !this.#there && !this.group.visible;
  }

  /** Whether it has chairs that `size` has not. */
  exceeds(size: DeskSize): boolean {
    return Object.values(SIDES).some((side) => this.#seats.has(keyOf({ side, index: size[side] })));
  }

  /** Gains the workplaces and chairs it lacks. */
  fit(size: DeskSize): void {
    for (let index = this.#workplaces.length; index < size.near; index += 1) {
      const workplace = new Workplace(index);
      workplace.draw(this.#paper, this.#color);
      this.#workplaces.push(workplace);
      this.group.add(workplace.group);
      workplace.wake(false);
    }
    for (const side of Object.values(SIDES)) {
      for (let index = 0; index < size[side]; index += 1) {
        const key = keyOf({ side, index });
        if (this.#seats.has(key)) continue;
        const seat = new Seat({ side, index });
        this.#seats.set(key, seat);
        this.group.add(seat.group);
      }
    }
    const width = widthOf(size);
    if (width > this.#width) this.#build(width);
  }

  /** The top, the panel at its back and the legs on wheels, from its first workplace on to the right. */
  #build(width: number): void {
    this.#width = width;
    for (const part of this.#frame.children.slice()) discard(part);
    this.#wheels.length = 0;
    const [left, middle] = [-DESK.width / 2, (width - DESK.width) / 2];
    this.#frame.add(at(block(width, 0.09, DESK.depth, MATERIALS.wood, 0.045), middle, HEIGHT, 0), at(block(width - 0.15, 0.42, 0.06, MATERIALS.woodDark, 0.03), middle, HEIGHT - 0.28, -0.42));
    for (const x of [left + 0.155, left + width - 0.155]) {
      this.#frame.add(at(block(0.09, HEIGHT - 0.12, 0.86, MATERIALS.woodDark, 0.03), x, HEIGHT / 2 + 0.04, 0));
      for (const z of [-0.34, 0.34]) {
        const wheel = at(post(0.07, 0.07, 0.06, MATERIALS.metal), x, 0.07, z);
        wheel.rotation.z = Math.PI / 2;
        wheel.add(...shadowless(block(0.022, 0.068, 0.09, MATERIALS.shell)));
        this.#wheels.push(...shadowless(wheel));
        this.#frame.add(wheel);
      }
    }
    fuse(this.#frame, ...this.#wheels);
    at(this.#lamp, left + width - 0.135, TOP, -0.34);
  }

  /** Somebody in `colour` sits on a chair, or nobody does: an empty workplace is dark. */
  seat(chair: Chair, colour: string | null): void {
    const key = keyOf(chair);
    if (colour === null) this.#seated.delete(key);
    else this.#seated.set(key, colour);
    this.#seats.get(key)?.tint(colour ?? VACANT);
    if (colour === null) this.#seats.get(key)?.face(chairOf(chair).facing);
    if (chair.side !== SIDES.near) return;
    this.#workplaces[chair.index]?.tint(colour ?? VACANT);
    this.#workplaces[chair.index]?.wake(colour !== null);
  }

  /** Everybody gets up. */
  clear(): void {
    for (const side of Object.values(SIDES)) for (let index = 0; this.#seats.has(keyOf({ side, index })); index += 1) this.seat({ side, index }, null);
  }

  /** Everybody gets up, and nothing of theirs stays on it. */
  empty(palette: FloorPalette): void {
    this.clear();
    this.clearTop(false);
    this.layAside(false);
    this.show(null, palette);
  }

  face(chair: Chair, angle: number): void {
    this.#seats.get(keyOf(chair))?.face(angle);
  }

  /** Rolled along by whoever is behind it. */
  push(x: number, z: number, facing: number): void {
    const distance = Math.hypot(x - this.group.position.x, z - this.group.position.z);
    for (const wheel of this.#wheels) wheel.rotation.y += distance / 0.07;
    this.#place = null;
    this.group.position.set(x, 0, z);
    this.group.rotation.y = facing;
  }

  /** Brought into the room, or taken out of it. */
  bring(there: boolean): void {
    this.#there = there;
    if (there) this.group.visible = true;
  }

  /** Rolls to the place it stands in, no faster than somebody walks, or is there at once where `still`. */
  place(x: number, z: number, still = false): void {
    this.#place = { x, z };
    if (still) this.live(0, Infinity);
  }

  /** Lays its item's paper on the desk and the work on its screens. */
  show(paper: Paper | null, palette: FloorPalette): void {
    this.#paper = paper;
    this.#color = paper === null ? MATERIALS.metal : palette.station[paper.state];
    const shown = JSON.stringify([paper, this.#color]);
    if (shown !== this.#shown) {
      for (const workplace of this.#workplaces) workplace.draw(paper, this.#color);
      this.#shown = shown;
    }
    this.#sheet.visible = paper !== null && !this.#aside;
    this.bubble.visible = paper !== null && paper.decisionIds.length > 0;
    this.light(this.#lamps);
  }

  /** Puts its paper away while a scene at the desk brings its own. */
  layAside(aside: boolean): void {
    this.#aside = aside;
    this.#sheet.visible = this.#paper !== null && !aside;
  }

  /** Clears the workplaces off its top, so those across from each other see one another, or puts them back. */
  clearTop(cleared: boolean): void {
    for (const { group } of this.#workplaces) group.visible = !cleared;
  }

  /** Names the item on the front of the desk; null for none. */
  sign(text: string | null): void {
    if (text === this.#signed) return;
    this.#signed = text;
    if (this.#sign !== null) discard(this.#sign);
    this.#sign = text === null ? null : at(nameTag(text, MATERIALS.ink, 0.22), -0.62, HEIGHT - 0.2, 0.56);
    if (this.#sign !== null) this.group.add(this.#sign);
  }

  /** The lamp is on while there is work on the desk, as bright as the hour needs. */
  light(lamps: number): void {
    this.#lamps = lamps;
    const level = this.#paper === null ? 0.04 : 0.25 + lamps * 0.75;
    this.#shade.material.emissiveIntensity = level * 1.4;
    this.#glow.opacity = level * 0.2;
  }

  live(time: number, passed: number): void {
    const share = Math.min(1, EASE * passed);
    const size = this.group.scale.x + ((this.#there ? 1 : 0) - this.group.scale.x) * share;
    this.group.scale.setScalar(size);
    this.group.visible = this.#there || size > 0.02;
    if (this.#place !== null) {
      const { position, rotation } = this.group;
      position.add(new Vector3(this.#place.x - position.x, 0, this.#place.z - position.z).multiplyScalar(share).clampLength(0, PACE * passed));
      rotation.y += Math.atan2(Math.sin(-rotation.y), Math.cos(-rotation.y)) * share;
    }
    if (!this.bubble.visible) return;
    this.bubble.position.y = 2.25 + Math.sin(time * 2 + this.group.position.x) * 0.07;
    this.bubble.rotation.y = Math.sin(time * 0.9) * 0.25;
  }
}
