import { Color, Group, Mesh, MeshBasicMaterial, PointLight, RepeatWrapping } from "three";
import { MATERIALS } from "./palette";
import { at, ball, block, picture, post, type Solid } from "./shapes";

/** How much of the floor one picture of its boards covers. */
const BOARDS_SPAN = 4.5;
const EDGE = 1.5;
const GLOW = 16;

/** Long boards, each a shade of its own, as a floor that repeats. */
const boards = () =>
  picture(256, (context, size) => {
    const rows = 4;
    for (let row = 0; row < rows; row += 1) {
      const y = (row * size) / rows;
      const split = row % 2 === 0 ? size * 0.35 : size * 0.7;
      [[0, split], [split, size - split]].forEach(([x = 0, width = 0], index) => {
        const shade = 232 + ((row * 5 + index * 9) % 4) * 6;
        context.fillStyle = `rgb(${String(shade)} ${String(shade - 4)} ${String(shade - 10)})`;
        context.fillRect(x, y, width, size / rows);
        context.fillStyle = "rgb(0 0 0 / 10%)";
        context.fillRect(x, y, 2, size / rows);
      });
      context.fillStyle = "rgb(0 0 0 / 12%)";
      context.fillRect(0, y, size, 2);
    }
  });

const bigPlant = (): Group => {
  const group = new Group();
  group.add(at(post(0.3, 0.22, 0.45, MATERIALS.pot), 0, 0.22, 0));
  [[0, 1, 0, 0.42], [0.26, 0.8, 0.1, 0.28], [-0.26, 0.85, -0.06, 0.3], [0.05, 1.35, 0.02, 0.26]].forEach(([x = 0, y = 0, z = 0, radius = 0.3], index) => group.add(at(ball(radius, index % 2 === 0 ? MATERIALS.leaf : MATERIALS.leafLight, { flatShading: true }), x, y, z)));
  return group;
};

const BOOKS = ["#6f7fd8", "#f2b04c", "#58b09c", "#e57373", "#9b7fd4", "#4c9be8"];

const bookshelf = (): Group => {
  const group = new Group();
  group.add(at(block(1.7, 2, 0.06, MATERIALS.woodDark, 0.02), 0, 1, -0.2));
  for (const side of [-1, 1]) group.add(at(block(0.07, 2, 0.45, MATERIALS.wood, 0.02), side * 0.85, 1, 0));
  for (let shelf = 0; shelf < 4; shelf += 1) {
    const y = 0.06 + shelf * 0.64;
    group.add(at(block(1.7, 0.06, 0.45, MATERIALS.wood, 0.02), 0, y, 0));
    if (shelf === 3) continue;
    let x = -0.7;
    for (let book = 0; x < 0.66; book += 1) {
      const width = 0.08 + ((book * 7 + shelf * 3) % 4) * 0.02;
      const height = 0.36 + ((book * 5 + shelf) % 3) * 0.06;
      group.add(at(block(width, height, 0.28, BOOKS[(book + shelf * 2) % BOOKS.length] ?? MATERIALS.paper, 0.015), x, y + 0.03 + height / 2, 0.02));
      x += width + 0.025 + (book % 5 === 4 ? 0.14 : 0);
    }
  }
  return group;
};

/** Where an agent with nothing in hand waits: a sofa, a low table and something warm to drink. */
const lounge = (): Group => {
  const group = new Group();
  const rug = at(post(1.7, 1.7, 0.03, MATERIALS.cushion, { roughness: 1 }), 0, 0.02, 0.5);
  rug.castShadow = false;
  group.add(rug);
  group.add(at(block(2.3, 0.4, 0.85, MATERIALS.sofa, 0.15), 0, 0.32, -0.55));
  group.add(at(block(2.3, 0.75, 0.28, MATERIALS.sofa, 0.13), 0, 0.68, -0.9));
  for (const side of [-1, 1]) {
    group.add(at(block(0.28, 0.6, 0.85, MATERIALS.sofa, 0.13), side * 1.15, 0.45, -0.55));
    const cushion = at(block(0.42, 0.4, 0.16, MATERIALS.cushion, 0.08), side * 0.7, 0.72, -0.66);
    cushion.rotation.set(-0.25, side * -0.2, 0);
    group.add(cushion);
  }
  group.add(at(post(0.46, 0.46, 0.06, MATERIALS.wood), 1.25, 0.42, 0.75), at(post(0.05, 0.07, 0.4, MATERIALS.woodDark), 1.25, 0.2, 0.75), at(post(0.08, 0.07, 0.14, MATERIALS.mug), 1.15, 0.52, 0.7));
  return group;
};

/** A wall with tall windows: the sky stands behind them, so the hour shows through. */
const wall = (width: number, light: MeshBasicMaterial): Group => {
  const group = new Group();
  const height = 3;
  const windows = Math.max(2, Math.round(width / 4));
  const bay = width / windows;
  group.add(at(block(width, 0.8, 0.22, MATERIALS.paper, 0.05), 0, 0.4, 0), at(block(width, 0.3, 0.22, MATERIALS.paper, 0.05), 0, height - 0.15, 0));
  for (let index = 0; index <= windows; index += 1) {
    const edge = index === 0 || index === windows;
    group.add(at(block(edge ? 0.5 : 0.7, height, 0.24, MATERIALS.paper, 0.05), -width / 2 + index * bay + (index === 0 ? 0.25 : 0) - (index === windows ? 0.25 : 0), height / 2, 0));
  }
  for (let index = 0; index < windows; index += 1) {
    const x = -width / 2 + (index + 0.5) * bay;
    group.add(at(block(bay - 0.5, 0.05, 0.08, MATERIALS.woodDark, 0.02), x, 1.8, 0), at(block(0.05, height - 1, 0.08, MATERIALS.woodDark, 0.02), x, 1.75, 0), at(block(bay - 0.4, 0.07, 0.4, MATERIALS.wood, 0.03), x, 0.83, 0.1));
  }
  // Small lights strung along the wall, which the evening puts on.
  const bulbs = Math.round(width * 1.4);
  for (let index = 0; index <= bulbs; index += 1) {
    const share = index / bulbs;
    const sag = Math.abs(Math.sin(share * Math.PI * windows)) * 0.22;
    group.add(at(new Mesh(ball(0.05, MATERIALS.bulb).geometry, light), -width / 2 + 0.2 + share * (width - 0.4), height - 0.42 - sag, 0.2));
  }
  return group;
};

/** The workshop the stations stand in: a wooden floor, a wall of windows, shelves, plants and a place to wait. */
export class Room {
  readonly group = new Group();
  readonly floor: Solid;
  /** Where an agent with no item stands. */
  readonly rest: { readonly x: number; readonly z: number };
  readonly #base: Solid;
  readonly #bulbs = new MeshBasicMaterial({ color: MATERIALS.bulb });
  /** The warm light the evening fills the room with. */
  readonly #glows: PointLight[];

  constructor(width: number, depth: number) {
    const wide = width + EDGE * 2;
    const deep = depth + EDGE * 2;
    const map = boards();
    map.wrapS = RepeatWrapping;
    map.wrapT = RepeatWrapping;
    map.repeat.set(wide / BOARDS_SPAN, deep / BOARDS_SPAN);
    this.floor = at(block(wide, 0.3, deep, MATERIALS.boards, 0.15, { map, roughness: 0.9 }), 0, -0.15, 0);
    this.floor.castShadow = false;
    this.#base = at(block(wide - 0.5, 0.5, deep - 0.5, MATERIALS.woodDark, 0.2), 0, -0.5, 0);
    this.group.add(this.floor, this.#base);
    this.group.add(at(wall(wide - 0.6, this.#bulbs), 0, 0, -deep / 2 + 0.35));
    const side = wide / 2 - 1.3;
    const back = -deep / 2 + 1;
    this.group.add(at(bookshelf(), side, 0, back), at(bigPlant(), side - 1.5, 0, back + 0.1), at(bigPlant(), -wide / 2 + 0.8, 0, deep / 2 - 0.9));
    this.group.add(at(lounge(), -wide / 2 + 2.1, 0, back + 0.6));
    this.#glows = [-wide / 4, wide / 4].map((x) => at(new PointLight(MATERIALS.bulb, 0, 0, 1.4), x, 3.4, 0.5));
    this.group.add(...this.#glows);
    this.rest = { x: -wide / 2 + 2.1, z: back + 1.3 };
  }

  /** Dims the floor to `color` while the shift waits, and gives it its own back after. */
  dim(color: string | null): void {
    this.floor.material.color.set(color ?? MATERIALS.boards);
  }

  light(lamps: number): void {
    this.#bulbs.color.copy(new Color("#b8a888").lerp(new Color(MATERIALS.bulb), lamps));
    for (const glow of this.#glows) glow.intensity = lamps * GLOW;
  }
}
