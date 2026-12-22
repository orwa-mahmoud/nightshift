import { Color, CurvePath, DoubleSide, Group, LineCurve3, Mesh, MeshBasicMaterial, MeshStandardMaterial, type Object3D, PlaneGeometry, QuadraticBezierCurve3, RepeatWrapping, type Sprite, type Texture, TubeGeometry, Vector3 } from "three";
import { AVAILABILITY } from "@contracts/timeline";
import { SECOND_MS } from "@core/time";
import { type Box, cupPlace, routeBetween, type Spot } from "./energy-route";
import { type ConnectionState, type DispenserState, type EnergyInput, type EnergyState, energyState, type GaugeState, pulseAt, settledAt, type UnreadState } from "./energy-state";
import type { EnergyWords } from "./energy-words";
import { MATERIALS } from "./palette";
import { at, badge, ball, block, discard, DRAWN, drawing, FONT, fuse, named, nameTag, post, type Solid, writeLines } from "./shapes";

/** A dispenser: a cabinet with a readout for each window, large enough to read across the room, and a glass over each. */
const CABINET = { height: 1.6, depth: 0.55, margin: 0.14 } as const;
const GAUGE_WIDTH = 1.12;
const READOUT = { width: 1.05, height: 1.49 } as const;
const GLASS = { radius: 0.2, height: 1 } as const;
const BETWEEN = 0.4;
const [WIDE, TALL] = [448, 637];
const SCALE = [0, 25, 50, 75, 100] as const;
/** How far before its cabinet a tube starts, and how far apart tubes leave it. */
const OUTLET = { before: 0.08, apart: 0.1 } as const;

const TUBE = { radius: 0.032, bend: 0.16, above: 0.06, lanes: 8, rise: 0.011, steps: 12, around: 8 } as const;
const PULSE_LENGTH = 0.55;
const CUP = { radius: 0.1, height: 0.24, stands: 0.6 } as const;

const COLORS = { limited: "#e5484d", glass: "#dff4ff", silent: "#8b93a7", faded: "#c9ced9" } as const;
const FULL = 100;

const glass = (top: number, bottom: number, height: number): Solid => {
  const pane = post(top, bottom, height, COLORS.glass, { transparent: true, opacity: 0.24, roughness: 0.08, depthWrite: false, side: DoubleSide });
  pane.castShadow = false;
  // Drawn after what it holds, so the liquid shows through.
  pane.renderOrder = DRAWN.glass;
  return pane;
};

/** A drink that stands as high as it is poured, up from `floor`. */
class Drink {
  readonly mesh: Solid;
  readonly #height: number;
  readonly #floor: number;

  constructor(name: string, radius: number, height: number, floor: number, private readonly accent: string) {
    this.#height = height;
    this.#floor = floor;
    this.mesh = named(name, post(radius, radius, height, accent, { transparent: true, opacity: 0.88, emissive: new Color(accent), emissiveIntensity: 0.45, roughness: 0.25 }));
    this.mesh.castShadow = false;
  }

  pour(level: number | null, stale = false): void {
    this.mesh.visible = level !== null && level > 0;
    if (level === null || level <= 0) return;
    this.mesh.scale.y = level;
    this.mesh.position.y = this.#floor + (level * this.#height) / 2;
    const { material } = this.mesh;
    material.color.set(this.accent);
    if (stale) material.color.lerp(new Color(COLORS.silent), 0.65);
    material.emissiveIntensity = stale ? 0.05 : 0.45;
    material.opacity = stale ? 0.5 : 0.88;
  }
}

/** The marks from 0 to 100 up the side of a glass. */
const scalePlate = (): Mesh<PlaneGeometry, MeshBasicMaterial> => {
  const [width, height] = [96, 512];
  const map = drawing(width, height, (context) => {
    const margin = 24;
    context.fillStyle = MATERIALS.ink;
    context.fillRect(0, 0, width, height);
    context.fillStyle = MATERIALS.shell;
    context.font = `700 34px ${FONT}`;
    context.textAlign = "end";
    context.textBaseline = "middle";
    for (const mark of SCALE) {
      const y = height - margin - (mark / FULL) * (height - margin * 2);
      context.fillRect(4, y - 2, 18, 4);
      context.fillText(String(mark), width - 6, y, width - 34);
    }
  });
  // The plate is as much taller than the glass as its margins, so each mark stands at its level.
  return new Mesh(new PlaneGeometry(0.2, (GLASS.height * height) / (height - 48)), new MeshBasicMaterial({ map }));
};

/** The lines of a readout: the window, what is left, how it stands, and its reset. */
const linesOf = (gauge: GaugeState, words: EnergyWords): readonly [string, string, string, string] => {
  const status = [gauge.availability === AVAILABILITY.limited ? words.limited : "", gauge.stale ? words.stale : ""].filter((part) => part !== "").join(" · ");
  const resetWords = gauge.resetsIn !== null && gauge.resetsIn > 0 ? words.resetClock(gauge.resetsIn) : words.resetDue;
  const reset = gauge.resetsIn === null ? "" : resetWords;
  return [gauge.label, gauge.remaining === null ? words.unknown : words.remaining(gauge.remaining), status, reset];
};

const drawReadout = ([label, left, status, reset]: ReturnType<typeof linesOf>, gauge: GaugeState): Texture =>
  drawing(WIDE, TALL, (context) => {
    const quiet = gauge.stale || gauge.remaining === null;
    context.fillStyle = MATERIALS.screen;
    context.fillRect(0, 0, WIDE, TALL);
    context.textAlign = "center";
    context.textBaseline = "middle";
    const write = (text: string, y: number, size: number, color: string): void => {
      context.font = `700 ${String(size)}px ${FONT}`;
      context.fillStyle = color;
      context.fillText(text, WIDE / 2, y, WIDE - 28);
    };
    write(label, 58, 82, COLORS.faded);
    write(left, 188, gauge.remaining === null ? 84 : 160, quiet ? COLORS.faded : MATERIALS.shell);
    write(status, 310, 70, gauge.availability === AVAILABILITY.limited ? "#ff9a9d" : COLORS.faded);
    context.fillStyle = COLORS.faded;
    // The time of the reset is read from across the room too: it takes whatever the state leaves free.
    const counts = gauge.resetsIn !== null && gauge.resetsIn > 0;
    const size = counts ? 112 : 80;
    context.font = `700 ${String(size)}px ${FONT}`;
    writeLines(context, reset, WIDE / 2, status === "" ? 350 : 420, WIDE - 28, size * 1.06, status === "" ? 3 : 2);
  });

/** One window of an allowance: its glass, its scale, its lamp and its readout. */
class Gauge {
  readonly group: Group;
  readonly #drink: Drink;
  readonly #lamp: Solid;
  readonly #unmeasured: Sprite;
  readonly #readout: Mesh<PlaneGeometry, MeshBasicMaterial>;
  #written: string | null = null;

  constructor(id: string, private readonly accent: string) {
    this.group = named(`gauge:${id}`, new Group());
    const { height } = CABINET;
    this.#drink = new Drink("liquid", GLASS.radius - 0.03, GLASS.height, height, accent);
    this.#unmeasured = named("unmeasured", at(badge("?", MATERIALS.shell, COLORS.silent, 0.36), 0, height + GLASS.height / 2, 0));
    this.#lamp = at(ball(0.055, accent, { emissive: new Color(accent), emissiveIntensity: 0.8 }), 0, height + GLASS.height + 0.12, 0);
    this.#readout = named("readout", at(new Mesh(new PlaneGeometry(READOUT.width, READOUT.height), new MeshBasicMaterial()), 0, height / 2 + 0.03, CABINET.depth / 2 + 0.012));
    this.group.add(
      at(this.#drink.mesh, -0.1, height, 0),
      at(glass(GLASS.radius, GLASS.radius, GLASS.height), -0.1, height + GLASS.height / 2, 0),
      at(post(GLASS.radius + 0.03, GLASS.radius + 0.03, 0.08, accent), -0.1, height + GLASS.height + 0.04, 0),
      at(scalePlate(), 0.26, height + GLASS.height / 2, 0.1),
      this.#unmeasured, this.#lamp, this.#readout,
    );
    this.#unmeasured.position.x = this.#lamp.position.x = -0.1;
  }

  show(gauge: GaugeState, words: EnergyWords): void {
    this.#drink.pour(gauge.level, gauge.stale);
    this.#unmeasured.visible = gauge.level === null;
    const lamp = { available: this.accent, limited: COLORS.limited, unknown: COLORS.silent }[gauge.availability];
    this.#lamp.material.color.set(lamp);
    this.#lamp.material.emissive.set(lamp);
    const lines = linesOf(gauge, words);
    const written = JSON.stringify([lines, gauge.availability, gauge.stale]);
    if (written === this.#written) return;
    this.#written = written;
    this.#readout.material.map?.dispose();
    Object.assign(this.#readout.material, { map: drawReadout(lines, gauge), needsUpdate: true });
  }
}

const cabinetWidth = (gauges: number): number => Math.max(1, gauges) * GAUGE_WIDTH + CABINET.margin;

/** One allowance: its name and mark over a glass for each of its windows. */
class Dispenser {
  readonly group: Group;
  readonly #gauges: readonly Gauge[];

  constructor({ id, label, mark, accent, gauges }: DispenserState) {
    this.group = named(`dispenser:${id}`, new Group());
    const width = cabinetWidth(gauges.length);
    const top = CABINET.height + GLASS.height;
    this.group.add(at(block(width, CABINET.height, CABINET.depth, MATERIALS.shell, 0.06), 0, CABINET.height / 2, 0), at(block(width + 0.04, 0.07, CABINET.depth + 0.04, accent, 0.03), 0, 0.035, 0));
    fuse(this.group);
    this.#gauges = gauges.map((gauge, index) => {
      const shown = new Gauge(gauge.id, accent);
      this.group.add(at(shown.group, (index - (gauges.length - 1) / 2) * GAUGE_WIDTH, 0, 0));
      return shown;
    });
    this.group.add(at(badge(mark, "#ffffff", accent, 0.5), 0, top + 0.94, 0), at(nameTag(label, accent, 0.4), 0, top + 0.46, 0));
  }

  show({ gauges }: DispenserState, words: EnergyWords): void {
    gauges.forEach((gauge, index) => this.#gauges[index]?.show(gauge, words));
  }
}

/** A line through points, round at each corner. */
const roundedPath = (points: readonly Vector3[]): CurvePath<Vector3> => {
  const path = new CurvePath<Vector3>();
  const corners = points.filter((point, index) => index === 0 || point.distanceTo(points[index - 1] ?? point) > 1e-4);
  let from = corners[0] ?? new Vector3();
  corners.slice(1).forEach((corner, index) => {
    const after = corners[index + 2];
    if (after === undefined) {
      path.add(new LineCurve3(from, corner));
      return;
    }
    const before = corners[index] ?? from;
    const bend = Math.min(TUBE.bend, corner.distanceTo(before) / 2, corner.distanceTo(after) / 2);
    const enters = corner.clone().lerp(before, bend / corner.distanceTo(before));
    const leaves = corner.clone().lerp(after, bend / corner.distanceTo(after));
    if (from.distanceTo(enters) > 1e-4) path.add(new LineCurve3(from, enters));
    path.add(new QuadraticBezierCurve3(enters, corner, leaves));
    from = leaves;
  });
  return path;
};

/** The light that runs through a tube, brightest at its head. */
const drawPulse = (): Texture => {
  const map = drawing(64, 4, (context) => {
    for (let x = 0; x < 64; x += 1) {
      context.fillStyle = `rgb(255 255 255 / ${String(Math.round(Math.max(0, (x - 20) / 40) ** 2 * 95))}%)`;
      context.fillRect(x, 0, 1, 4);
    }
  });
  map.wrapS = RepeatWrapping;
  return map;
};

/** A cup on its stand, up from where it stands on it, with the mark of what it is filled from. */
const cupParts = (accent: string, mark: string): readonly Object3D[] => [
  at(glass(CUP.radius, CUP.radius - 0.012, CUP.height), 0, CUP.height / 2, 0),
  at(post(CUP.radius + 0.02, CUP.radius + 0.02, 0.03, accent), 0, -0.015, 0),
  at(post(0.13, 0.15, 0.04, MATERIALS.metal), 0, 0.02 - CUP.stands, 0),
  at(badge(mark, "#ffffff", accent, 0.32), 0, CUP.height + 0.2, 0),
];

/** Where a tube lies: out of its dispenser, over the floor, and up to the cup. */
interface Laid {
  readonly from: Spot;
  readonly way: readonly Spot[];
  readonly cup: Spot;
  readonly lane: number;
}

/** A seat's tube from its dispenser and the cup it fills. */
class Connection {
  readonly group: Group;
  readonly #flow: Mesh<TubeGeometry, MeshBasicMaterial>;
  readonly #halo: Mesh<TubeGeometry, MeshBasicMaterial>;
  readonly #tube: Mesh<TubeGeometry, MeshStandardMaterial>;
  readonly #pulse = drawPulse();
  readonly #drink: Drink;
  #flowing = false;

  constructor({ seatId, accent, mark }: ConnectionState, { from, way, cup, lane }: Laid) {
    this.group = named(`connection:${seatId}`, new Group());
    const y = TUBE.above + (lane % TUBE.lanes) * TUBE.rise;
    const path = roundedPath([from, ...way].map(({ x, z }) => new Vector3(x, y, z)).concat(new Vector3(cup.x, CUP.stands, cup.z)));
    const length = path.getLength();
    const steps = Math.max(TUBE.steps, Math.ceil(length * TUBE.steps));
    const along = (radius: number) => new TubeGeometry(path, steps, radius, TUBE.around);
    this.#tube = named("tube", new Mesh(along(TUBE.radius), new MeshStandardMaterial({ color: accent, emissive: accent, roughness: 0.3 })));
    this.#halo = new Mesh(along(TUBE.radius * 2.1), new MeshBasicMaterial({ color: accent, transparent: true, depthWrite: false }));
    this.#pulse.repeat.set(Math.max(1, Math.round(length / PULSE_LENGTH)), 1);
    this.#flow = named("flow", new Mesh(along(TUBE.radius * 1.15), new MeshBasicMaterial({ map: this.#pulse, transparent: true, depthWrite: false })));
    this.#flow.renderOrder = DRAWN.flow;

    const stand = at(named("cup", new Group()), cup.x, CUP.stands, cup.z);
    this.#drink = new Drink("drink", CUP.radius - 0.018, CUP.height, 0, accent);
    fuse(stand.add(this.#drink.mesh, ...cupParts(accent, mark)));
    this.group.add(this.#tube, this.#halo, this.#flow, stand);
  }

  show({ flowing, phase, cup }: ConnectionState): void {
    this.#flowing = flowing;
    this.#flow.visible = flowing;
    this.run(phase);
    this.#tube.material.emissiveIntensity = flowing ? 0.9 : 0.15;
    this.#halo.material.opacity = flowing ? 0.26 : 0.08;
    this.#drink.pour(cup);
  }

  /** The picture moves back along the tube's length, so its light goes on toward the seat. */
  run(phase: number): void {
    if (this.#flowing) this.#pulse.offset.x = -phase;
  }
}

/** A cup nobody can say anything of: grey and empty, with the question mark a glass without a level has. */
class UnreadCup {
  readonly group: Group;

  constructor({ seatId }: UnreadState, { x, z }: Spot) {
    this.group = named(`unread:${seatId}`, at(new Group(), x, CUP.stands, z));
    fuse(this.group.add(...cupParts(COLORS.silent, "?")));
  }
}

/** How wide a row of dispensers stands, given how many windows each has. */
export const stationWidth = (windows: readonly number[]): number => windows.reduce((sum, count) => sum + cabinetWidth(count), Math.max(0, windows.length - 1) * BETWEEN);

interface Layout {
  readonly places: ReadonlyMap<string, Spot>;
  readonly laid: ReadonlyMap<string, Laid>;
  /** Where the cups stand that no tube leads to, by seat. */
  readonly unread: ReadonlyMap<string, Spot>;
}

/** The floor a seat and a cup take up around their middle, which the tubes of others keep off. */
const TAKES = { seat: 0.3, cup: 0.14 } as const;
const boxAround = ({ x, z }: Spot, reach: number): Box => ({ minX: x - reach, maxX: x + reach, minZ: z - reach, maxZ: z + reach });

/** Where each dispenser stands in the row, and the way of each tube. */
const layOut = ({ dispensers, connections, unread }: EnergyState, { station, bounds, obstacles }: EnergyInput["layout"]): Layout => {
  const places = new Map<string, Spot>();
  const cabinets: Box[] = [];
  let left = station.x;
  for (const { id, gauges } of dispensers) {
    const width = cabinetWidth(gauges.length);
    places.set(id, { x: left + width / 2, z: station.z });
    cabinets.push({ minX: left, maxX: left + width, minZ: station.z - CABINET.depth / 2, maxZ: station.z + CABINET.depth / 2 });
    left += width + BETWEEN;
  }
  const around = [...obstacles, ...cabinets];
  const everyone = [...connections, ...unread].map(({ seat }) => seat);
  const cupAt = (seat: Spot): Spot => cupPlace(seat, around, everyone.filter((other) => other !== seat));
  const seated = connections.map((connection) => ({ connection, cup: cupAt(connection.seat) }));
  const lone = new Map(unread.map(({ seatId, seat }) => [seatId, cupAt(seat)]));
  const seats = [...everyone.map((seat) => boxAround(seat, TAKES.seat)), ...[...lone.values()].map((cup) => boxAround(cup, TAKES.cup))];
  const laid = new Map<string, Laid>();
  seated.forEach(({ connection, cup }, lane) => {
    const place = places.get(connection.dispenserId);
    if (place === undefined) return;
    const fed = connections.filter((other) => other.dispenserId === connection.dispenserId);
    const x = place.x + (fed.indexOf(connection) - (fed.length - 1) / 2) * Math.min(OUTLET.apart, GAUGE_WIDTH / fed.length);
    const front = place.z + CABINET.depth / 2;
    const cups = seated.filter((other) => other.connection !== connection).map((other) => boxAround(other.cup, TAKES.cup));
    laid.set(connection.seatId, { from: { x, z: front }, way: routeBetween({ x, z: front + OUTLET.before }, cup, [...around, ...seats, ...cups], bounds, lane), cup, lane });
  });
  return { places, laid, unread: lone };
};

/** A part of the scene and what it was built from; another description builds it anew. */
interface Built<T> {
  readonly from: string;
  readonly part: T;
}

/** What the station drew last, and whether nothing of it but the flow still moved. */
interface Drawn {
  readonly dispensers: EnergyInput["dispensers"];
  readonly connections: EnergyInput["connections"];
  readonly layout: EnergyInput["layout"];
  readonly words: EnergyWords;
  readonly settled: boolean;
  readonly second: number;
}

/**
 * The energy station: a dispenser for each allowance and a tube to each seat that draws from it.
 * It draws the input it is given and keeps nothing between two of them but the meshes, so a replay
 * may go to any instant in any order. Add `group` to the scene, call `update` on each frame, and
 * `dispose` when it goes. Given the very lists it was given before, a frame costs no more than the flow
 * while nothing else moves; its readouts follow the clock by the second.
 */
export class EnergyStation {
  readonly group = named("energy", new Group());
  readonly #dispensers = new Map<string, Built<Dispenser>>();
  readonly #connections = new Map<string, Built<Connection>>();
  readonly #unread = new Map<string, Built<UnreadCup>>();
  #layout: Layout = { places: new Map(), laid: new Map(), unread: new Map() };
  #laidFrom: string | null = null;
  #drawn: Drawn | null = null;

  update(input: EnergyInput, words: EnergyWords): void {
    const second = Math.floor(input.clock.time / SECOND_MS);
    if (this.#isDrawn(input, words, second)) {
      const phase = pulseAt(input);
      for (const { part } of this.#connections.values()) part.run(phase);
      return;
    }
    this.#draw(input, words);
    const { dispensers, connections, layout } = input;
    this.#drawn = { dispensers, connections, layout, words, settled: settledAt(input) <= input.clock.time, second };
  }

  #isDrawn({ dispensers, connections, layout }: EnergyInput, words: EnergyWords, second: number): boolean {
    const drawn = this.#drawn;
    return drawn?.settled === true && drawn.dispensers === dispensers && drawn.connections === connections && drawn.layout === layout && drawn.words === words && drawn.second === second;
  }

  #draw(input: EnergyInput, words: EnergyWords): void {
    const state = energyState(input);
    const laidFrom = JSON.stringify([input.layout, state.dispensers.map(({ id, gauges }) => [id, gauges.length]), state.connections.map(({ seatId, dispenserId, seat }) => [seatId, dispenserId, seat.x, seat.z]), state.unread]);
    if (laidFrom !== this.#laidFrom) {
      this.#layout = layOut(state, input.layout);
      this.#laidFrom = laidFrom;
    }
    const { places, laid, unread } = this.#layout;
    this.#clear(this.#dispensers, state.dispensers.map(({ id }) => id));
    for (const dispenser of state.dispensers) {
      const { id, label, mark, accent, gauges } = dispenser;
      const part = this.#build(this.#dispensers, id, JSON.stringify([label, mark, accent, gauges.map((gauge) => gauge.id)]), () => new Dispenser(dispenser));
      const place = places.get(id);
      if (place !== undefined) at(part.group, place.x, 0, place.z);
      part.show(dispenser, words);
    }
    this.#clear(this.#connections, state.connections.map(({ seatId }) => seatId));
    for (const connection of state.connections) {
      const { seatId, dispenserId, accent, mark } = connection;
      const line = laid.get(seatId);
      if (line === undefined) continue;
      this.#build(this.#connections, seatId, JSON.stringify([dispenserId, accent, mark, line]), () => new Connection(connection, line)).show(connection);
    }
    this.#clear(this.#unread, state.unread.map(({ seatId }) => seatId));
    for (const seat of state.unread) {
      const cup = unread.get(seat.seatId);
      if (cup !== undefined) this.#build(this.#unread, seat.seatId, JSON.stringify(cup), () => new UnreadCup(seat, cup));
    }
  }

  /** Takes everything away and frees it. */
  clear(): void {
    this.#clear(this.#dispensers, []);
    this.#clear(this.#connections, []);
    this.#clear(this.#unread, []);
    this.#drawn = null;
    this.#laidFrom = null;
  }

  dispose(): void {
    this.clear();
    this.group.removeFromParent();
  }

  /** The part as it was built, or a new one where its description changed. */
  #build<T extends { readonly group: Group }>(parts: Map<string, Built<T>>, id: string, from: string, make: () => T): T {
    const known = parts.get(id);
    if (known?.from === from) return known.part;
    if (known !== undefined) discard(known.part.group);
    const part = make();
    parts.set(id, { from, part });
    this.group.add(part.group);
    return part;
  }

  /** Takes away every part but those in `kept`. */
  #clear(parts: Map<string, Built<{ readonly group: Group }>>, kept: readonly string[]): void {
    for (const [id, { part }] of parts) {
      if (kept.includes(id)) continue;
      discard(part.group);
      parts.delete(id);
    }
  }
}
