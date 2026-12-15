import { Color, Group, Mesh, MeshBasicMaterial, type Sprite, TorusGeometry } from "three";
import type { FloorStation, StationState } from "../replay";
import { STATION_STATES } from "../replay";
import { type FloorPalette, MATERIALS } from "./palette";
import { at, badge, ball, block, picture, post, type Solid } from "./shapes";

/** The width of a station's tile; the stations stand this far apart and a walkway more. */
export const TILE = 2.6;
const DESK_HEIGHT = 0.82;
const SCREEN_SIZE = 128;

/** What a desk's screen shows for each state: what is on it says how the item stands, from any side. */
const drawScreen = (state: StationState, color: string) =>
  picture(SCREEN_SIZE, (context, size) => {
    context.fillStyle = MATERIALS.screen;
    context.fillRect(0, 0, size, size);
    context.fillStyle = color;
    context.strokeStyle = color;
    context.lineWidth = 12;
    context.lineCap = "round";
    context.lineJoin = "round";
    const stroke = (points: readonly (readonly [number, number])[]) => {
      context.beginPath();
      points.forEach(([x, y], index) => { if (index === 0) context.moveTo(x, y); else context.lineTo(x, y); });
      context.stroke();
    };
    switch (state) {
      case STATION_STATES.done:
        stroke([[34, 66], [56, 88], [96, 42]]);
        return;
      case STATION_STATES.stopped:
        context.fillRect(42, 38, 14, 52);
        context.fillRect(72, 38, 14, 52);
        return;
      case STATION_STATES.review:
        context.lineWidth = 10;
        context.beginPath();
        context.arc(56, 54, 24, 0, Math.PI * 2);
        context.stroke();
        stroke([[75, 73], [96, 94]]);
        return;
      case STATION_STATES.working:
        // Lines of code, indented as code is.
        [[14, 70], [26, 58], [26, 82], [38, 40], [26, 66], [14, 34]].forEach(([left = 0, length = 0], index) => {
          context.globalAlpha = index % 3 === 1 ? 0.55 : 1;
          context.fillRect(left, 18 + index * 16, length, 8);
        });
        context.globalAlpha = 1;
        return;
      case STATION_STATES.waiting:
      case STATION_STATES.blocked:
        context.globalAlpha = 0.5;
        context.fillRect(34, 60, 60, 8);
        context.globalAlpha = 1;
    }
  });

const plant = (): Group => {
  const group = new Group();
  group.add(at(post(0.11, 0.08, 0.16, MATERIALS.pot), 0, 0.08, 0));
  [[0, 0.26, 0, 0.12], [0.08, 0.21, 0.04, 0.08], [-0.08, 0.22, -0.02, 0.09]].forEach(([x = 0, y = 0, z = 0, radius = 0.1], index) => group.add(at(ball(radius, index === 0 ? MATERIALS.leaf : MATERIALS.leafLight, { flatShading: true }), x, y, z)));
  return group;
};

const mug = (): Group => {
  const group = new Group();
  group.add(at(post(0.07, 0.06, 0.14, MATERIALS.mug), 0, 0.07, 0));
  return group;
};

const books = (): Group => {
  const group = new Group();
  ["#6f7fd8", "#f2b04c", "#58b09c"].forEach((color, index) => {
    const book = at(block(0.34, 0.06, 0.24, color, 0.015), 0, 0.03 + index * 0.062, 0);
    book.rotation.y = index * 0.22 - 0.2;
    group.add(book);
  });
  return group;
};

/** What each desk keeps on its corner, in turn, so no two beside each other look alike. */
const KEEPSAKES = [plant, mug, books] as const;

/** One item as a desk with its lamp and screen, on a tile in the colour of how it stands. */
export class Station {
  readonly group = new Group();
  readonly tile: Solid;
  readonly bubble = new Group();
  readonly ring: Mesh<TorusGeometry, MeshBasicMaterial>;
  readonly #screen: Solid;
  readonly #shade: Solid;
  readonly #glow: Mesh;
  readonly #glowMaterial: MeshBasicMaterial;
  readonly #check: Sprite;
  readonly #number: Sprite;
  #shown: string | null = null;
  #state: StationState = STATION_STATES.waiting;

  constructor(readonly itemId: string, number: number, index: number, palette: FloorPalette) {
    this.tile = block(TILE, 0.12, TILE, palette.station.waiting, 0.06, { roughness: 0.85 });
    this.tile.position.y = 0.12;
    this.tile.castShadow = false;
    this.group.add(this.tile);

    this.ring = new Mesh(new TorusGeometry(1.45, 0.07, 10, 64), new MeshBasicMaterial({ color: palette.failed }));
    this.ring.rotation.x = -Math.PI / 2;
    this.ring.position.y = 0.09;
    this.ring.visible = false;
    this.group.add(this.ring);

    const desk = at(new Group(), 0, 0.18, -0.25);
    desk.add(at(block(1.9, 0.09, 0.95, MATERIALS.wood, 0.045), 0, DESK_HEIGHT, 0));
    for (const side of [-1, 1]) desk.add(at(block(0.09, DESK_HEIGHT, 0.8, MATERIALS.woodDark, 0.03), side * 0.84, DESK_HEIGHT / 2, 0));
    desk.add(at(block(1.6, 0.34, 0.05, MATERIALS.woodDark, 0.02), 0, DESK_HEIGHT - 0.22, -0.36));

    const top = DESK_HEIGHT + 0.045;
    desk.add(at(post(0.05, 0.05, 0.2, MATERIALS.metal), 0, top + 0.1, -0.22));
    desk.add(at(block(0.36, 0.03, 0.22, MATERIALS.metal, 0.012), 0, top + 0.015, -0.2));
    desk.add(at(block(0.98, 0.64, 0.07, MATERIALS.shell, 0.035), 0, top + 0.5, -0.22));
    this.#screen = at(block(0.88, 0.54, 0.02, "#ffffff", 0.01, { roughness: 1, emissive: new Color("#ffffff"), emissiveIntensity: 0.9 }), 0, top + 0.5, -0.178);
    this.#screen.castShadow = false;
    desk.add(this.#screen);
    desk.add(at(block(0.6, 0.03, 0.2, MATERIALS.shell, 0.012), -0.04, top + 0.015, 0.2));
    desk.add(at(block(0.08, 0.03, 0.12, MATERIALS.shell, 0.014), 0.38, top + 0.015, 0.2));

    const keepsake = KEEPSAKES[index % KEEPSAKES.length]?.() ?? plant();
    desk.add(at(keepsake, 0.74, top, -0.05));

    const lamp = at(new Group(), -0.74, top, -0.2);
    lamp.add(at(post(0.12, 0.13, 0.03, MATERIALS.metal), 0, 0.015, 0));
    const arm = at(post(0.018, 0.018, 0.5, MATERIALS.metal), 0.06, 0.26, 0);
    arm.rotation.z = -0.25;
    lamp.add(arm);
    this.#shade = at(post(0.06, 0.16, 0.16, MATERIALS.bulb, { emissive: new Color(MATERIALS.bulb), emissiveIntensity: 0 }), 0.16, 0.5, 0);
    lamp.add(this.#shade);
    this.#glowMaterial = new MeshBasicMaterial({ color: MATERIALS.bulb, transparent: true, opacity: 0, depthWrite: false });
    this.#glow = at(new Mesh(post(0.14, 0.42, 0.46, MATERIALS.bulb).geometry, this.#glowMaterial), 0.16, 0.22, 0);
    lamp.add(this.#glow);
    desk.add(lamp);
    this.group.add(desk);

    this.#number = at(badge(String(number), palette.label, "rgb(255 255 255 / 92%)", 0.5), -TILE / 2 + 0.34, 0.5, TILE / 2 - 0.2);
    this.group.add(this.#number);
    this.#check = at(badge("✓", "#ffffff", palette.station.done, 0.56), 0.62, 1.95, -0.4);
    this.#check.visible = false;
    this.group.add(this.#check);

    const speech = block(0.78, 0.6, 0.16, palette.decision, 0.16, { emissive: new Color(palette.decision), emissiveIntensity: 0.35 });
    const tail = at(post(0.1, 0, 0.22, palette.decision, { emissive: new Color(palette.decision), emissiveIntensity: 0.35 }), -0.1, -0.36, 0);
    tail.rotation.z = -0.35;
    this.bubble.add(speech, tail, at(badge("?", "#3b2a00", null, 0.56), 0, 0, 0.12));
    this.bubble.position.set(0, 2.5, -0.1);
    this.bubble.visible = false;
    this.group.add(this.bubble);
  }

  /** The lit part of the bubble, which carries the decision a press on it opens. */
  get speech(): Solid {
    return this.bubble.children[0] as Solid;
  }

  /** Shows how the item stands; whether it was just finished. */
  show(station: FloorStation, palette: FloorPalette): boolean {
    const color = palette.station[station.state];
    this.tile.material.color.set(color);
    const screen = `${station.state} ${color}`;
    if (this.#shown !== screen) {
      this.#screen.material.map?.dispose();
      const map = drawScreen(station.state, color);
      Object.assign(this.#screen.material, { map, emissiveMap: map, needsUpdate: true });
      this.#shown = screen;
    }
    const finished = station.state === STATION_STATES.done && this.#state !== STATION_STATES.done;
    this.#state = station.state;
    this.#check.visible = station.state === STATION_STATES.done;
    this.bubble.visible = station.decisionIds.length > 0;
    this.ring.visible = station.failed;
    this.ring.material.color.set(palette.failed);
    return finished;
  }

  /** Puts the lamp on while its item is in hand, as bright as the hour needs. */
  light(lamps: number): void {
    const on = this.#state === STATION_STATES.working || this.#state === STATION_STATES.review ? 1 : 0.15;
    const level = on * (0.25 + lamps * 0.75);
    this.#shade.material.emissiveIntensity = level * 1.4;
    this.#glowMaterial.opacity = level * 0.2;
  }

  /** The bubble rides gently above its desk, and the check beside it. */
  live(time: number): void {
    const phase = this.group.position.x;
    if (this.bubble.visible) {
      this.bubble.position.y = 2.5 + Math.sin(time * 2 + phase) * 0.08;
      this.bubble.rotation.y = Math.sin(time * 0.9 + phase) * 0.25;
    }
  }
}
