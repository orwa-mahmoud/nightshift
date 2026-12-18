import { Color, Group, Mesh, MeshBasicMaterial } from "three";
import type { Figure } from "../cast";
import type { Paper } from "../stage";
import { STATION_STATES } from "../replay";
import { type FloorPalette, MATERIALS } from "./palette";
import { SEAT_HEIGHT } from "./bench";
import { at, badge, block, drawing, FONT, post, type Solid, writeLines } from "./shapes";

const HEIGHT = 0.82;
const TOP = HEIGHT + 0.045;
const [WIDE, TALL] = [576, 384];
const MOST_SHEETS = 5;
const EASE = 9;
/** Where its screen stands on it, turned to the stool. */
const SCREEN = { x: -0.5, z: -0.16, turn: 0.5 } as const;
/** Where its stool stands, from the desk: at its near side, so whoever sits there looks into the screen and the person sees both. */
export const SEAT = { x: 0.66, z: 0.86 } as const;
/** Which way somebody on the stool looks: into the screen. */
export const SEAT_FACING = Math.atan2(SCREEN.x - SEAT.x, SCREEN.z - SEAT.z);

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

/** A figure's own desk on wheels, in its colour: a screen with the item in hand, its papers, a lamp and a mug. */
export class Desk {
  readonly group = new Group();
  readonly screen: Solid;
  readonly bubble = new Group();
  readonly speech: Solid;
  readonly #organizer = new Group();
  readonly #wheels: Solid[] = [];
  readonly #chair = new Group();
  readonly #sheets: Solid[];
  readonly #shade: Solid;
  readonly #glow: MeshBasicMaterial;
  /** Where it stands; null while somebody pushes it. */
  #place: { readonly x: number; readonly z: number } | null = null;
  #there = false;
  #shown: string | null = null;
  #lamps = 1;
  #on = false;

  constructor(readonly figure: Figure, palette: FloorPalette) {
    const { colour } = figure;
    this.group.add(at(block(2.15, 0.09, 1, MATERIALS.wood, 0.045), 0, HEIGHT, 0), at(block(2.0, 0.42, 0.06, colour, 0.03), 0, HEIGHT - 0.28, -0.42));
    for (const x of [-0.92, 0.92]) {
      this.group.add(at(block(0.09, HEIGHT - 0.12, 0.86, colour, 0.03), x, HEIGHT / 2 + 0.04, 0));
      for (const z of [-0.34, 0.34]) {
        const wheel = at(post(0.07, 0.07, 0.06, MATERIALS.metal), x, 0.07, z);
        wheel.rotation.z = Math.PI / 2;
        wheel.add(at(block(0.022, 0.068, 0.09, MATERIALS.shell), 0, 0, 0));
        this.#wheels.push(wheel);
        this.group.add(wheel);
      }
    }
    const stand = at(new Group(), SCREEN.x, TOP, SCREEN.z);
    stand.rotation.y = SCREEN.turn;
    stand.add(at(block(0.4, 0.03, 0.24, MATERIALS.metal, 0.012), 0, 0.015, 0), at(post(0.04, 0.04, 0.2, MATERIALS.metal), 0, 0.1, -0.02), at(block(1.16, 0.8, 0.07, MATERIALS.shell, 0.035), 0, 0.58, 0));
    this.screen = at(block(1.08, 0.72, 0.02, "#ffffff", 0.01, { roughness: 1, emissive: new Color("#ffffff"), emissiveIntensity: 0.95 }), 0, 0.58, 0.04);
    this.screen.castShadow = false;
    stand.add(this.screen);
    this.group.add(stand);
    const keyboard = at(block(0.6, 0.03, 0.2, MATERIALS.shell, 0.012), 0.24, TOP + 0.015, 0.3);
    keyboard.rotation.y = SEAT_FACING + Math.PI;
    this.group.add(keyboard, at(post(0.07, 0.06, 0.14, colour), 0.5, TOP + 0.07, -0.32));

    const cup = at(post(0.058, 0.058, 0.01, "#492c26"), 0.5, TOP + 0.141, -0.32);
    this.group.add(cup, at(block(0.065, 0.08, 0.032, colour, 0.015), 0.571, TOP + 0.072, -0.32));
    for (const z of [-0.051, 0.016, 0.074]) keyboard.add(at(block(0.515, 0.009, 0.03, MATERIALS.metal, 0.004), 0, 0.015, z));
    this.#organizer.add(at(block(2.53, 0.114, 1.064, MATERIALS.woodDark), 0, HEIGHT - 0.06, 0),
      at(block(0.96, 0.022, 0.5, "#326963", 0.01), 0.25, TOP + 0.001, 0.068));
    for (const x of [-1.055, 0.84]) {
      const tray = at(new Group(), x, TOP, 0.1);
      tray.add(block(0.38, 0.025, 0.47, MATERIALS.metal),
        at(block(0.38, 0.092, 0.02, MATERIALS.metal), 0, 0.04, -0.23));
      for (const sign of [-1, 1]) tray.add(at(block(0.019, 0.083, 0.47, MATERIALS.metal), sign * 0.187, 0.035, 0));
      this.#organizer.add(tray);
    }
    this.#organizer.add(at(post(0.064, 0.04, 0.132, MATERIALS.pot), -0.22, TOP + 0.089, 0.325),
      at(block(0.176, 0.053, 0.14, MATERIALS.ink), -0.22, TOP + 0.03, 0.325));
    this.#organizer.visible = false;
    this.group.add(this.#organizer);
    this.#sheets = Array.from({ length: MOST_SHEETS }, (_, index) => {
      const sheet = at(block(0.3, 0.014, 0.4, MATERIALS.paper, 0.005), 0.82 + (index % 2) * 0.03, TOP + 0.01 + index * 0.017, 0.12);
      sheet.rotation.y = (index % 3) * 0.13 - 0.1;
      sheet.visible = false;
      this.group.add(sheet);
      return sheet;
    });

    // Its stool rolls along with it.
    this.group.add(at(post(0.26, 0.26, 0.07, colour), SEAT.x, SEAT_HEIGHT - 0.035, SEAT.z), at(post(0.04, 0.04, 0.3, MATERIALS.metal), SEAT.x, 0.25, SEAT.z), at(post(0.2, 0.24, 0.07, MATERIALS.metal), SEAT.x, 0.06, SEAT.z));

    this.#chair.position.set(SEAT.x, 0, SEAT.z);
    this.#chair.add(at(block(0.48, 0.36, 0.088, colour), 0, 0.64, -0.274),
      at(block(0.074, 0.38, 0.055, MATERIALS.metal), 0, 0.46, -0.315));
    this.#chair.rotation.y = SEAT_FACING;
    this.group.add(this.#chair);

    const lamp = at(new Group(), 0.94, TOP, -0.34);
    const arm = at(post(0.018, 0.018, 0.5, MATERIALS.metal), -0.06, 0.26, 0);
    arm.rotation.z = 0.25;
    this.#shade = at(post(0.06, 0.16, 0.16, MATERIALS.bulb, { emissive: new Color(MATERIALS.bulb), emissiveIntensity: 0 }), -0.16, 0.5, 0);
    this.#glow = new MeshBasicMaterial({ color: MATERIALS.bulb, transparent: true, opacity: 0, depthWrite: false });
    lamp.add(at(post(0.11, 0.12, 0.03, MATERIALS.metal), 0, 0.015, 0), arm, this.#shade, at(new Mesh(post(0.14, 0.42, 0.46, MATERIALS.bulb).geometry, this.#glow), -0.16, 0.22, 0));
    this.group.add(lamp);

    const lit = { emissive: new Color(palette.decision), emissiveIntensity: 0.35 };
    this.speech = block(0.62, 0.5, 0.14, palette.decision, 0.14, lit);
    const tail = at(post(0.09, 0, 0.2, palette.decision, lit), -0.1, -0.31, 0);
    tail.rotation.z = -0.35;
    this.bubble.add(this.speech, tail, at(badge("?", MATERIALS.ink, null, 0.48), 0, 0, 0.1));
    this.bubble.position.set(SCREEN.x, 2.25, SCREEN.z);
    this.group.add(this.bubble);
    this.group.scale.setScalar(0);
    this.group.visible = false;
    this.show([], palette);
  }

  /** Its screen goes dark, with the work still on it, or comes back on. */
  dim(dark: boolean): void {
    this.screen.material.emissiveIntensity = dark ? 0.05 : 0.95;
    this.screen.material.color.set(dark ? "#3a4056" : "#ffffff");
  }

  lead(coordinates: boolean): void {
    this.#organizer.visible = coordinates;
  }

  face(angle: number): void {
    this.#chair.rotation.y = angle;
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

  /** Is gone at once, for another to stand in its place. */
  vanish(): void {
    this.#there = false;
    this.group.scale.setScalar(0);
    this.group.visible = false;
  }

  /** Rolls to the place it stands in, or is there at once where `still`. */
  place(x: number, z: number, still = false): void {
    this.#place = { x, z };
    if (still) this.live(0, 1);
  }

  /** Lays the papers in hand on the desk, the last of them on its screen. */
  show(papers: readonly Paper[], palette: FloorPalette): void {
    const current = papers.at(-1) ?? null;
    const color = current === null ? MATERIALS.metal : palette.station[current.state];
    const shown = JSON.stringify([current, color]);
    if (shown !== this.#shown) {
      this.screen.material.map?.dispose();
      const map = drawScreen(current, color);
      Object.assign(this.screen.material, { map, emissiveMap: map, needsUpdate: true });
      this.#shown = shown;
    }
    this.#sheets.forEach((sheet, index) => { sheet.visible = index < papers.length; });
    this.bubble.visible = papers.some((paper) => paper.decisionIds.length > 0);
    this.#on = current !== null;
    this.light(this.#lamps);
  }

  /** The lamp is on while there is work on the desk, as bright as the hour needs. */
  light(lamps: number): void {
    this.#lamps = lamps;
    const level = this.#on ? 0.25 + lamps * 0.75 : 0.04;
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
      position.x += (this.#place.x - position.x) * share;
      position.z += (this.#place.z - position.z) * share;
      rotation.y += Math.atan2(Math.sin(-rotation.y), Math.cos(-rotation.y)) * share;
    }
    if (!this.bubble.visible) return;
    this.bubble.position.y = 2.25 + Math.sin(time * 2 + this.group.position.x) * 0.07;
    this.bubble.rotation.y = Math.sin(time * 0.9) * 0.25;
  }
}

