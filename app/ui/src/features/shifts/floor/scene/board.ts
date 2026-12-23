import { Group, type Object3D, Mesh, MeshBasicMaterial, PlaneGeometry, Vector3 } from "three";
import type { Paper } from "../stage";
import { STATION_STATES } from "../replay";
import { type FloorPalette, MATERIALS } from "./palette";
import { at, badge, ball, block, drawing, FONT, fuse, named, post, type Solid, writeLines } from "./shapes";

/** How high the board's lower edge hangs. */
const LOWER_EDGE = 0.85;
const MARGIN = 0.22;
const GAP = 0.14;
/** A paper is about this much wider than it is tall. */
const SHAPE = 1.7;
const [WIDE, TALL] = [544, 320];

/** Columns that give each paper the most room on a board of this size. */
const gridFor = (count: number, width: number, height: number): { readonly columns: number; readonly paper: number } => {
  let best = { columns: 1, paper: 0 };
  for (let columns = 1; columns <= count; columns += 1) {
    const rows = Math.ceil(count / columns);
    const paper = Math.min((width - GAP * (columns - 1)) / columns, ((height - GAP * (rows - 1)) / rows) * SHAPE);
    if (paper > best.paper) best = { columns, paper };
  }
  return best;
};

const tick = (context: CanvasRenderingContext2D, x: number, y: number, size: number): void => {
  context.beginPath();
  context.moveTo(x + size * 0.22, y + size * 0.52);
  context.lineTo(x + size * 0.43, y + size * 0.73);
  context.lineTo(x + size * 0.8, y + size * 0.28);
  context.stroke();
};

/** The paper itself: the item's colour along its foot, or an outline in the colour of whoever has it. */
const drawSheet = (context: CanvasRenderingContext2D, color: string, holder: string | null): void => {
  if (holder === null) {
    context.fillStyle = MATERIALS.paper;
    context.fillRect(0, 0, WIDE, TALL);
    context.fillStyle = color;
    context.fillRect(0, TALL - 16, WIDE, 16);
    return;
  }
  context.fillStyle = "#fff5dc";
  context.globalAlpha = 0.8;
  context.fillRect(0, 0, WIDE, TALL);
  context.strokeStyle = holder;
  context.globalAlpha = 0.9;
  context.setLineDash([22, 16]);
  context.lineWidth = 9;
  context.strokeRect(12, 12, WIDE - 24, TALL - 24);
  context.setLineDash([]);
  context.globalAlpha = 0.84;
  context.fillStyle = holder;
  context.fillRect(0, 0, 15, TALL);
};

/** The item's box: filled once it is closed, with a tick when it is done and a dash when it was stopped. */
const drawBox = (context: CanvasRenderingContext2D, paper: Paper, color: string, closed: boolean): void => {
  const box = 84;
  context.lineWidth = 8;
  context.strokeStyle = closed || paper.failed ? color : MATERIALS.ink;
  context.fillStyle = color;
  context.beginPath();
  context.roundRect(30, 40, box, box, 18);
  context.lineCap = "round";
  context.lineJoin = "round";
  if (!closed) {
    context.stroke();
    return;
  }
  context.fill();
  context.strokeStyle = "#ffffff";
  context.lineWidth = 13;
  if (paper.state === STATION_STATES.done) {
    tick(context, 30, 40, box);
    return;
  }
  context.beginPath();
  context.moveTo(52, 82);
  context.lineTo(92, 82);
  context.stroke();
};

/** A head and shoulders in the colour of whoever has the item. */
const drawHolder = (context: CanvasRenderingContext2D, holder: string): void => {
  context.fillStyle = holder;
  context.beginPath();
  context.arc(WIDE - 76, 69, 22, 0, Math.PI * 2);
  context.fill();
  context.beginPath();
  context.roundRect(WIDE - 114, 94, 76, 30, [22, 22, 4, 4]);
  context.fill();
};

/** An item as a line of a checklist: its box, its number and its words; an outline while somebody has it. */
const drawPaper = (paper: Paper, palette: FloorPalette, holder: string | null) =>
  drawing(WIDE, TALL, (context) => {
    const color = paper.failed ? palette.failed : palette.station[paper.state];
    const closed = paper.state === STATION_STATES.done || paper.state === STATION_STATES.stopped;
    drawSheet(context, color, holder);
    drawBox(context, paper, color, closed);
    if (holder !== null && !paper.failed) drawHolder(context, holder);
    context.fillStyle = MATERIALS.ink;
    context.textBaseline = "middle";
    context.font = `700 72px ${FONT}`;
    context.fillText(String(paper.number), 136, 86, 110);
    context.font = `600 44px ${FONT}`;
    context.globalAlpha *= paper.state === STATION_STATES.blocked ? 0.5 : 1;
    writeLines(context, paper.title, 30, 168, WIDE - 60, 50, 3);
    if (paper.failed) {
      context.globalAlpha = 1;
      context.fillStyle = palette.failed;
      context.font = `700 84px ${FONT}`;
      context.fillText("!", WIDE - 64, 86);
    } else if (paper.after.length > 0 && holder === null && !closed) {
      // It waits for these.
      context.globalAlpha = 0.6;
      context.font = `600 40px ${FONT}`;
      context.textAlign = "end";
      context.fillText(`⏳ ${paper.after.join(", ")}`, WIDE - 28, 86, WIDE - 290);
    }
  });

const plaque = (text: string, width: number, accent: string) => {
  const map = drawing(640, 112, (ctx) => {
    ctx.fillStyle = MATERIALS.ink;
    ctx.beginPath();
    ctx.roundRect(0, 0, 640, 112, 25);
    ctx.fill();
    ctx.fillStyle = accent;
    ctx.fillRect(25, 26, 10, 60);
    ctx.font = '700 70px ' + FONT;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(text, 334, 57, 550);
  });
  return new Mesh(new PlaneGeometry(width, 0.39), new MeshBasicMaterial({ map, transparent: true }));
};

interface Sheet {

  readonly group: Group;
  readonly face: Mesh<PlaneGeometry, MeshBasicMaterial>;
  readonly pin: Solid;
  readonly note: Solid;
  shown: string | null;
}

/** The plan on the wall: every item a paper, ticked when it is done, an outline where one was taken. */
export class Board {
  readonly group = new Group();
  readonly #progress = new Map<string, Solid>();
  readonly #parking = new Group();
  readonly #notes: Group[] = [];
  readonly #sheets = new Map<string, Sheet>();

  constructor(papers: readonly Paper[], { width, height }: { readonly width: number; readonly height: number }, palette: FloorPalette) {
    const middle = LOWER_EDGE + height / 2;
    this.group.add(named("plan", at(block(width + 0.16, height + 0.16, 0.1, MATERIALS.woodDark, 0.05), 0, middle, 0)), at(block(width, height, 0.04, MATERIALS.cork, 0.02, { roughness: 1 }), 0, middle, 0.05));
    const header = 0.43;
    const panel = this.#parking;
    panel.position.set(-width / 2 - 1.25, 2.46, 0.04);
    panel.add(block(2.09, 2.03, 0.12, MATERIALS.woodDark),
      at(block(1.94, 1.88, 0.04, "#42616b"), 0, 0, 0.07),
      at(plaque(palette.labels?.parking ?? "?", 1.88, palette.decision), 0, 0.69, 0.1));
    this.group.add(panel, at(plaque(palette.labels?.plan ?? "☷", 2.16, MATERIALS.bulb), 0, LOWER_EDGE + height - 0.29, 0.1));
    const inner = { width: width - MARGIN * 2, height: height - MARGIN * 2 - header };
    const { columns, paper: size } = gridFor(papers.length, inner.width, inner.height);
    const tall = size / SHAPE;
    const rows = Math.ceil(papers.length / columns);
    papers.forEach((paper, index) => {
      const [column, row] = [index % columns, Math.floor(index / columns)];
      const segment = inner.width / papers.length;
      const bar = at(block(segment * 0.95, 0.063, 0.025, MATERIALS.woodDark, 0.012),
        -inner.width / 2 + (index + 0.5) * segment, LOWER_EDGE + 0.111, 0.084);
      this.group.add(bar);
      this.#progress.set(paper.itemId, bar);
      bar.castShadow = false;
      const group = at(new Group(), (column - (columns - 1) / 2) * (size + GAP), middle - header / 2 + ((rows - 1) / 2 - row) * (tall + GAP), 0.085);
      group.rotation.z = (((index * 7) % 5) - 2) * 0.008;
      const face = new Mesh(new PlaneGeometry(size, tall), new MeshBasicMaterial({ transparent: true }));
      const pin = at(ball(0.035, MATERIALS.pot), 0, tall / 2 - 0.03, 0.02);
      pin.castShadow = false;
      const note = at(block(tall * 0.34, tall * 0.34, 0.02, palette.decision, 0.01), size / 2 - tall * 0.2, -tall / 2 + tall * 0.22, 0.02);
      note.rotation.z = -0.12;
      const mark = at(badge("?", MATERIALS.ink, null, tall * 0.3), 0, 0, 0.02);
      note.add(mark);
      group.add(face, pin, note);
      this.group.add(group);
      this.#sheets.set(paper.itemId, { group, face, pin, note, shown: null });
    });
    // A lamp over it, so the plan is read at any hour.
    for (const x of [-width / 4, width / 4]) {
      const lamp = at(post(0.07, 0.16, 0.16, MATERIALS.metal), x, middle + height / 2 + 0.22, 0.4);
      lamp.rotation.x = 0.5;
      this.group.add(lamp, at(block(0.03, 0.03, 0.42, MATERIALS.metal, 0.01), x, middle + height / 2 + 0.28, 0.18));
    }
    fuse(this.group, ...this.#progress.values(), ...[...this.#sheets.values()].map(({ group }) => group));
  }

  parkingPoint(): Vector3 {
    return this.#parking.getWorldPosition(new Vector3());
  }

  /** Keep every open question selectable, including those without an item. */
  showParking(ids: readonly string[], markNote: (id: string, obj: Object3D) => void): void {
    const columns = Math.max(1, Math.ceil(Math.sqrt(ids.length)));
    const rows = Math.max(1, Math.ceil(ids.length / columns));
    const size = Math.min(0.91, 1.73 / columns, 1.31 / rows);
    this.#notes.forEach((note) => { note.visible = false; });
    ids.forEach((id, i) => {
      let note = this.#notes[i];
      if (note === undefined) {
        note = new Group();
        note.add(block(0.91, 0.9, 0.035, "#ffe17c", 0.014),
          at(ball(0.065, MATERIALS.pot), 0, 0.38, 0.058),
          at(badge("?", MATERIALS.ink, null, 0.84), 0, 0.034, 0.04),
          at(block(0.58, 0.031, 0.009, "#c8953f"), 0, -0.29, 0.021));
        this.#parking.add(note);
        this.#notes.push(note);
      }
      note.visible = true;
      note.scale.setScalar(size);
      const col = i % columns;
      const row = Math.floor(i / columns);
      const across = Math.min(columns, ids.length - row * columns);
      note.position.set((col - (across - 1) / 2) * size, -0.22 + ((rows - 1) / 2 - row) * size, 0.13);
      note.rotation.z = i % 2 === 0 ? -0.066 : 0.055;
      markNote(id, note);
    });
  }

  /** The parts of one item's paper: the paper, and the note that a decision waits on it. */
  partsOf(itemId: string): { readonly face: Mesh; readonly note: Mesh } | undefined {
    return this.#sheets.get(itemId);
  }

  /** The middle of the papers, in the room, and how wide they hang. */
  get spread(): { readonly middle: Vector3; readonly width: number } {
    const places = [...this.#sheets.keys()].map((itemId) => this.placeOf(itemId));
    const [left, right] = [Math.min(...places.map(({ x }) => x)), Math.max(...places.map(({ x }) => x))];
    const middle = places.reduce((sum, place) => sum.add(place), new Vector3()).divideScalar(Math.max(1, places.length));
    return { middle, width: Math.max(0, right - left) };
  }

  /** Where the paper hangs, in the room. */
  placeOf(itemId: string): Vector3 {
    const place = new Vector3();
    (this.#sheets.get(itemId)?.group ?? this.group).getWorldPosition(place);
    return place;
  }

  /** Draws one paper as it stands: hung, ticked, or an outline in the colour of who took it. */
  show(paper: Paper, holder: string | null, palette: FloorPalette): void {
    const sheet = this.#sheets.get(paper.itemId);
    if (sheet === undefined) return;
    sheet.note.visible = holder === null && paper.decisionIds.length > 0;
    sheet.pin.visible = holder === null;
    const shown = JSON.stringify([paper, holder, palette.station, palette.failed]);
    if (shown === sheet.shown) return;
    sheet.shown = shown;
    this.#progress.get(paper.itemId)?.material.color.set(paper.failed ? palette.failed : (holder ?? palette.station[paper.state]));
    sheet.face.material.map?.dispose();
    sheet.face.material.map = drawPaper(paper, palette, holder);
    sheet.face.material.needsUpdate = true;
  }
}
