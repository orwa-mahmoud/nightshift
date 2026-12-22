import { Color, Group, Mesh, MeshBasicMaterial, PlaneGeometry, PointLight, RepeatWrapping, SphereGeometry } from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import { MATERIALS } from "./palette";
import { at, ball, block, DRAWN, fuse, picture, post, type Solid } from "./shapes";

/** How much of the floor one picture of its boards covers. */
const BOARDS_SPAN = 4.5;
/** How far the back wall stands from the edge of the floor. */
export const WALL_AT = 0.2;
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
    let book = 0;
    while (x < 0.66) {
      const width = 0.08 + ((book * 7 + shelf * 3) % 4) * 0.02;
      const height = 0.36 + ((book * 5 + shelf) % 3) * 0.06;
      group.add(at(block(width, height, 0.28, BOOKS[(book + shelf * 2) % BOOKS.length] ?? MATERIALS.paper, 0.015), x, y + 0.03 + height / 2, 0.02));
      x += width + 0.025 + (book % 5 === 4 ? 0.14 : 0);
      book += 1;
    }
  }
  group.scale.y = 0.67;
  return group;
};

/** The colours of the town outside: its houses, and their windows with and without somebody in. */
const TOWNS = {
  day: { houses: ["#a9c1e6", "#bccfec"], dark: "#d3e1f5", lit: "#e6effb" },
  night: { houses: ["#212e57", "#313d6b"], dark: "#4b608d", lit: "#ffe09f" },
} as const;

const skyline = ({ houses, dark, lit }: (typeof TOWNS)[keyof typeof TOWNS]) =>
  picture(512, (ctx, size) => {
    for (let house = 0; house < 18; house += 1) {
      const x = house * 30;
      const roof = 243 + (house * 107) % 204;
      ctx.fillStyle = houses[house % 2 === 0 ? 0 : 1];
      ctx.fillRect(x, roof, 30, size - roof);
      if (house % 4 === 0) ctx.fillRect(x + 11, roof - 34, 2, 34);
      for (let y = roof + 9; y < size; y += 17) {
        for (let column = 0; column < 3; column += 1) {
          ctx.fillStyle = (y + column * 7 + house) % 5 === 0 ? lit : dark;
          ctx.fillRect(x + 4 + 8 * column, y, 4, 7);
        }
      }
    }
  });

/** What is seen through the windows: the town by day, and by night over it. */
class Outside {
  readonly group = new Group();
  readonly #night: Mesh<PlaneGeometry, MeshBasicMaterial>;

  constructor(width: number, height: number) {
    const [day, night] = [TOWNS.day, TOWNS.night].map((town) => new Mesh(new PlaneGeometry(width, height), new MeshBasicMaterial({ map: skyline(town), transparent: true, depthWrite: false })));
    if (day === undefined || night === undefined) throw new Error("there is no town outside");
    this.#night = at(night, 0, 0, 0.01);
    // It is behind everything in the room, wherever the camera stands.
    day.renderOrder = DRAWN.outside;
    night.renderOrder = DRAWN.outside;
    this.group.add(day, night);
  }

  light(lamps: number): void {
    this.#night.material.opacity = lamps;
    this.#night.visible = lamps > 0;
  }
}

/** Small lights strung along the windows, which the evening puts on. */
const stringOfLights = (width: number, windows: number, light: MeshBasicMaterial): Mesh => {
  const bulbs = Math.round(width * 1.5);
  const shapes = Array.from({ length: bulbs + 1 }, (_, index) => {
    const share = index / bulbs;
    return new SphereGeometry(0.05, 8, 6).translate((share - 0.5) * (width - 0.3), -Math.abs(Math.sin(share * Math.PI * windows)) * 0.25, 0);
  });
  const lights = new Mesh(mergeGeometries(shapes), light);
  for (const shape of shapes) shape.dispose();
  return lights;
};

/** The back wall: plain where the plan hangs, tall windows over the rest, so the hour shows through. */
const wall = (width: number, height: number, plain: number, light: MeshBasicMaterial): { readonly group: Group; readonly outside: Outside } => {
  const group = new Group();
  const open = width - plain;
  const from = -width / 2;
  const windows = Math.max(1, Math.round(open / 3));
  const bay = open / windows;
  group.add(at(block(plain, height, 0.22, MATERIALS.paper, 0.05), width / 2 - plain / 2, height / 2, 0));
  group.add(at(block(open, 1.3, 0.22, MATERIALS.paper, 0.05), from + open / 2, 0.65, 0), at(block(open, 0.35, 0.22, MATERIALS.paper, 0.05), from + open / 2, height - 0.175, 0));
  for (let index = 0; index < windows; index += 1) group.add(at(block(0.45, height, 0.24, MATERIALS.paper, 0.05), from + index * bay + 0.225, height / 2, 0));
  const tall = height - 1.65;
  const outside = new Outside(open, tall);
  group.add(at(outside.group, from + open / 2, 1.3 + tall / 2, -0.15), at(stringOfLights(open, windows, light), from + open / 2, height - 0.4, 0.2));
  for (let index = 0; index < windows; index += 1) {
    const x = from + (index + 0.5) * bay + 0.225;
    group.add(at(block(bay - 0.4, 0.05, 0.08, MATERIALS.woodDark, 0.02), x, 1.3 + tall / 2, 0), at(block(0.05, tall, 0.08, MATERIALS.woodDark, 0.02), x, 1.3 + tall / 2, 0), at(block(bay - 0.4, 0.07, 0.36, MATERIALS.wood, 0.03), x, 1.32, 0.1));
  }
  return { group, outside };
};

/** The workshop: a wooden floor, the wall the plan hangs on, windows, a bookshelf and plants. */
export class Room {
  readonly group = new Group();
  readonly floor: Solid;
  readonly #minute = new Group();
  readonly #hour = new Group();
  readonly #bulbs = new MeshBasicMaterial({ color: MATERIALS.bulb });
  readonly #outside: Outside;
  /** The warm light the evening fills the room with. */
  readonly #glows: PointLight[];

  /** The room, the last `plain` of its back wall without windows and a shelf standing at `shelf`. */
  constructor({ width, depth, height }: { readonly width: number; readonly depth: number; readonly height: number }, plain: number, shelf: number) {
    const map = boards();
    map.wrapS = RepeatWrapping;
    map.wrapT = RepeatWrapping;
    map.repeat.set(width / BOARDS_SPAN, depth / BOARDS_SPAN);
    this.floor = at(block(width, 0.3, depth, MATERIALS.boards, 0.15, { map, roughness: 0.9 }), 0, -0.15, 0);
    this.floor.castShadow = false;
    this.group.add(this.floor, at(block(width - 0.5, 0.5, depth - 0.5, MATERIALS.woodDark, 0.2), 0, -0.5, 0));
    const { group: back, outside } = wall(width - 0.2, height, plain, this.#bulbs);
    this.#outside = outside;
    this.group.add(at(back, 0, 0, -depth / 2 + WALL_AT));
    this.group.add(at(bookshelf(), shelf, 0, -depth / 2 + 0.62), at(bigPlant(), -width / 2 + 0.7, 0, depth / 2 - 0.7), at(bigPlant(), -width / 2 + 0.6, 0, -depth / 2 + 0.95));
    const clock = at(new Group(), -width / 2 + 0.72, height - 0.84, -depth / 2 + 0.56);
    clock.rotation.x = -0.06;
    const rim = post(0.43, 0.43, 0.12, MATERIALS.ink);
    const face = at(post(0.374, 0.374, 0.035, MATERIALS.paper), 0, 0, 0.06);
    rim.rotation.x = face.rotation.x = Math.PI / 2;
    clock.add(rim, face, this.#hour, this.#minute, at(ball(0.041, MATERIALS.pot), 0, 0, 0.123));
    for (let i = 0; i < 12; i++) {
      const angle = i * Math.PI / 6;
      const tick = at(block(0.018, 0.05, 0.012, MATERIALS.metal), Math.sin(angle) * 0.326, Math.cos(angle) * 0.326, 0.081);
      tick.rotation.z = -angle;
      clock.add(tick);
    }
    this.#minute.add(at(block(0.024, 0.29, 0.014, MATERIALS.pot), 0, 0.145, 0.11));
    this.#hour.add(at(block(0.04, 0.2, 0.018, MATERIALS.ink), 0, 0.1, 0.095));
    this.group.add(clock);
    fuse(this.group, this.floor, this.#hour, this.#minute);
    this.#glows = [-width / 4, width / 4].map((x) => at(new PointLight(MATERIALS.bulb, 0, 0, 1.4), x, 3.4, 0.5));
    this.group.add(...this.#glows);
  }

  /** Dims the floor to `color` while the shift waits, and gives it its own back after. */
  dim(color: string | null): void {
    this.floor.material.color.set(color ?? MATERIALS.boards);
  }

  setTime(time: number): void {
    const atTime = new Date(time);
    this.#minute.rotation.z = -atTime.getMinutes() * Math.PI / 30;
    this.#hour.rotation.z = -(atTime.getHours() + atTime.getMinutes() / 60) * Math.PI / 6;
  }

  light(lamps: number): void {
    this.#outside.light(lamps);
    this.#bulbs.color.copy(new Color("#b8a888").lerp(new Color(MATERIALS.bulb), lamps));
    for (const glow of this.#glows) glow.intensity = lamps * GLOW;
  }
}
