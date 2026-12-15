import { Group, Mesh, MeshBasicMaterial, PlaneGeometry, Vector3 } from "three";
import type { Paper } from "../stage";
import { STATION_STATES } from "../replay";
import { type FloorPalette, MATERIALS } from "./palette";
import { at, badge, ball, block, drawing, FONT, post, type Solid, writeLines } from "./shapes";

/** How high the board's lower edge hangs. */
const LOWER_EDGE = 0.85;
const MARGIN = 0.22;
const GAP = 0.12;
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

/** An item as a line of a checklist: its box, its number and its words; an outline while somebody has it. */
const drawPaper = (paper: Paper, palette: FloorPalette, holder: string | null) =>
  drawing(WIDE, TALL, (context) => {
    const taken = holder !== null;
    const color = paper.failed ? palette.failed : palette.station[paper.state];
    const closed = paper.state === STATION_STATES.done || paper.state === STATION_STATES.stopped;
    if (taken) {
      context.strokeStyle = holder;
      context.globalAlpha = 0.9;
      context.setLineDash([22, 16]);
      context.lineWidth = 9;
      context.strokeRect(12, 12, WIDE - 24, TALL - 24);
      context.setLineDash([]);
      context.globalAlpha = 0.55;
    } else {
      context.fillStyle = MATERIALS.paper;
      context.fillRect(0, 0, WIDE, TALL);
      context.fillStyle = color;
      context.fillRect(0, TALL - 16, WIDE, 16);
    }
    const box = 84;
    context.lineWidth = 8;
    context.strokeStyle = closed || paper.failed ? color : MATERIALS.ink;
    context.fillStyle = color;
    context.beginPath();
    context.roundRect(30, 40, box, box, 18);
    if (closed) context.fill();
    else context.stroke();
    context.lineCap = "round";
    context.lineJoin = "round";
    if (closed) context.strokeStyle = "#ffffff";
    context.lineWidth = 13;
    if (paper.state === STATION_STATES.done) tick(context, 30, 40, box);
    else if (paper.state === STATION_STATES.stopped) {
      context.beginPath();
      context.moveTo(52, 82);
      context.lineTo(92, 82);
      context.stroke();
    }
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
    } else if (paper.after.length > 0 && !taken) {
      // It waits for these.
      context.globalAlpha = 0.6;
      context.font = `600 40px ${FONT}`;
      context.textAlign = "end";
      context.fillText(`⏳ ${paper.after.join(", ")}`, WIDE - 28, 86, WIDE - 290);
    }
  });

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
  readonly #sheets = new Map<string, Sheet>();

  constructor(papers: readonly Paper[], { width, height }: { readonly width: number; readonly height: number }, palette: FloorPalette) {
    const middle = LOWER_EDGE + height / 2;
    this.group.add(at(block(width + 0.16, height + 0.16, 0.1, MATERIALS.woodDark, 0.05), 0, middle, 0), at(block(width, height, 0.04, MATERIALS.cork, 0.02, { roughness: 1 }), 0, middle, 0.05));
    const inner = { width: width - MARGIN * 2, height: height - MARGIN * 2 };
    const { columns, paper: size } = gridFor(papers.length, inner.width, inner.height);
    const tall = size / SHAPE;
    const rows = Math.ceil(papers.length / columns);
    papers.forEach((paper, index) => {
      const [column, row] = [index % columns, Math.floor(index / columns)];
      const group = at(new Group(), (column - (columns - 1) / 2) * (size + GAP), middle + ((rows - 1) / 2 - row) * (tall + GAP), 0.085);
      group.rotation.z = (((index * 7) % 5) - 2) * 0.008;
      const face = new Mesh(new PlaneGeometry(size, tall), new MeshBasicMaterial({ transparent: true }));
      const pin = at(ball(0.035, MATERIALS.pot), 0, tall / 2 - 0.03, 0.02);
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
  }

  /** The parts of one item's paper: the paper, and the note that a decision waits on it. */
  partsOf(itemId: string): { readonly face: Mesh; readonly note: Mesh } | undefined {
    return this.#sheets.get(itemId);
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
    sheet.face.material.map?.dispose();
    sheet.face.material.map = drawPaper(paper, palette, holder);
    sheet.face.material.needsUpdate = true;
  }
}
