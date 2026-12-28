import { type Object3D, Timer, Vector3 } from "three";
import { type FloorActivity, NO_ACTIVITY } from "./activity";
import type { Cast, Figure } from "./cast";
import { sideBySide } from "./choreography";
import { STATION_STATES, type WorkerRole } from "./replay";
import { Acts, type Notes, type Player } from "./scene/acts";
import { Bench } from "./scene/bench";
import { Board } from "./scene/board";
import { beforeDesks, handedOn, NO_TRIP, rolledIn, sameChair, tripsBetween } from "./scene/changes";
import { Burst, CHEERS } from "./scene/burst";
import { Crews } from "./scene/crews";
import { BOARD } from "./scene/competition";
import { Desk } from "./scene/desk";
import type { Box, Spot as FloorSpot } from "./scene/energy-route";
import { Errands } from "./scene/errands";
import type { DirectedFigure } from "./scene/figure";
import { ALONG_WALL, BENCH_AT, EDGE, FIRST_ROW, FRONT, layoutOf, type RoomSize, SHELF, STATION_AT, type StationSpot } from "./scene/layout";
import type { FloorPalette } from "./scene/palette";
import { decisionPick, type FloorPick, mark } from "./scene/picking";
import { Picture } from "./scene/picture";
import { DeskPlaces, type FloorPlan, planOf } from "./scene/plan";
import { Robot } from "./scene/robot";
import { Room, WALL_AT } from "./scene/room";
import { at, discard } from "./scene/shapes";
import { skyAt } from "./scene/sky";
import { Spots } from "./scene/spots";
import { type SceneWords, Shows } from "./scene/shows";
import { clockAt, RUN_ON_MS, type SceneClock, type Timing } from "./scene/timing";
import type { Shown } from "./scene/view";
import { type DeskSeat, LEAD_DESK, SIDES, type StandingDesk } from "./seating";
import type { Actor, Paper, Stage } from "./stage";
import { SECOND_MS } from "@core/time";

export type { FloorPalette } from "./scene/palette";
export type { FloorPick } from "./scene/picking";

/** The longest step one frame takes, so a window that slept does not jump. */
const LONGEST_FRAME = 0.1;
/** Closer than this, a desk stands in its place. */
const STANDS = 0.01;

/** Where everyone and every desk was when the room was built again, in the measures of the new one. */
interface Stood {
  readonly desks: ReadonlyMap<string, { readonly at: Vector3; readonly facing: number }>;
  readonly figures: ReadonlyMap<string, { readonly at: Vector3; readonly facing: number; readonly seated: boolean; readonly sits: DeskSeat | null }>;
}

/**
 * The shift floor in 3D, as a workshop. The plan hangs on the wall, a paper for each item. Everyone
 * who works the shift waits on the bench, asleep, in the colour of its model; everyone on one
 * item shares its desk, which the first of them brings with the item's paper, and it goes once the paper is back on the wall. It draws the `Stage` it is
 * given and reports clicks; it decides nothing.
 */
export class FloorScene {
  /** How fast everyone moves; 1 is their ordinary walk. */
  pace = 1;
  #timing: Timing = { kind: "live" };
  /** The person's own clock when the shift's time was put where it is. */
  #timedAt = 0;
  /** How many milliseconds a time that stands has run on since its moment was acted out. */
  #ranOn = RUN_ON_MS;
  readonly #picture: Picture;
  onManualCamera?: () => void;

  readonly #players = new Map<string, Player>();
  readonly #desks = new Map<string, Desk>();
  #places = new DeskPlaces([], 0, 0);
  /** Until the first moment of a room built again is shown. */
  #stood: Stood | null = null;
  /** The desks on their way from where they stood in the last room, and the place each rolls to. */
  readonly #rolling = new Map<Desk, FloorSpot>();
  readonly #timer = new Timer();
  #bursts: Burst[] = [];
  #built: Object3D[] = [];
  #room: Room | null = null;
  #board: Board | null = null;
  #size: RoomSize = { width: 12, depth: 8, height: 4 };
  #spots = new Spots({ size: this.#size, places: this.#places, benchX: 0, bench: null, board: null });
  readonly #crews = new Crews();
  #acts = this.#newActs();
  #stage: Stage | null = null;
  #papers = new Map<string, Paper>();
  /** Items whose paper somebody is still bringing to their desk. */
  readonly #coming = new Set<string>();
  /** Decisions whose note somebody is on the way to pin up: the board shows them once it is there. */
  readonly #unwritten = new Set<string>();
  #lamps = 1;
  /** Whether something on show still waits for an errand to bring it up to date. */
  #behind = false;
  #frame = 0;
  #shows: Shows;
  #activity: FloorActivity = NO_ACTIVITY;
  #words: SceneWords | null = null;
  #plan: FloorPlan | null = null;
  /** Counts up each time somebody sits down or gets up, or a desk comes to its place. */
  #seated = 0;
  #station: StationSpot = { x: 0, z: 0, width: 0 };

  constructor(
    container: HTMLElement,
    private palette: FloorPalette,
    private readonly reducedMotion: boolean,
    onPick: (pick: FloorPick) => void,
  ) {
    this.#picture = new Picture({ container, reducedMotion, shown: () => this.#shown, onPick, onManualCamera: () => { this.onManualCamera?.(); } });
    this.#shows = this.#newShows();
    this.#picture.scene.add(this.#shows.group, this.#crews.group);
    document.addEventListener("visibilitychange", this.#look);
    this.setTime(Date.now());
    this.#loop();
  }

  /** Has the camera go along with whoever something happens to. */
  direct(on: boolean): void {
    this.#picture.direct(on);
  }

  /** Whether somebody is still on the way: the next moment is better shown once they are there. */
  get busy(): boolean {
    for (const { errands } of this.#players.values()) if (errands.busy) return true;
    return false;
  }

  /** How the shift's time goes by, for whatever on the floor moves with it. */
  get timing(): Timing {
    return this.#timing;
  }

  set timing(timing: Timing) {
    // Stopped on the way, what the last moment began still comes to its end.
    if (this.#timing.kind === "plays" && timing.kind === "stands") this.#ranOn = 0;
    this.#timing = timing;
    this.#timedAt = Date.now();
  }

  /** The instant on show, in the shift's own time. */
  get clock(): SceneClock {
    const now = Date.now();
    return clockAt(this.#timing, { now, passed: this.#timing.kind === "stands" ? this.#ranOn : now - this.#timedAt, reducedMotion: this.reducedMotion });
  }

  /** Where everyone sits at the moment shown, and what stands on the floor; null before there is one. */
  get plan(): FloorPlan | null {
    if (this.#stage === null) return null;
    const { width, depth } = this.#size;
    const room: Box = { minX: -width / 2, maxX: width / 2, minZ: -depth / 2, maxZ: depth / 2 };
    // The plan, the shelf and the bench line the wall, as far as the aisle.
    this.#plan ??= planOf(this.#stage, this.#places, room, [{ ...room, maxZ: room.minZ + ALONG_WALL }]);
    return this.#plan;
  }

  #newShows(): Shows {
    return new Shows({ figureOf: (agentId) => this.figureOf(agentId), satAt: (agentId) => this.#playerOf(agentId)?.satAt ?? null, deskOf: (deskId) => this.#desks.get(deskId), rolls: (deskId) => this.#rolls(deskId) });
  }

  /** What a figure changes on the floor of this room when it gets there. */
  #newActs(): Acts {
    return new Acts({
      spots: this.#spots,
      places: this.#places,
      crews: this.#crews,
      desk: (deskId) => this.#desks.get(deskId),
      take: (player, seat) => { this.#take(player, seat); },
      lay: (deskId) => { this.#lay(deskId); },
      brought: (itemId) => {
        this.#coming.delete(itemId);
        this.#lay(itemId);
      },
      hang: (itemId) => { this.#hang(itemId); },
      close: (itemId) => { this.#close(itemId); },
      pin: (decisionId) => { this.#pin(decisionId); },
      leaves: (reason) => this.palette.labels?.left[reason] ?? null,
    });
  }

  #rolls(deskId: string): boolean {
    const desk = this.#desks.get(deskId);
    return desk !== undefined && this.#rolling.has(desk);
  }

  #playerOf(agentId: string): Player | undefined {
    const actor = this.#stage?.actors.find((candidate) => candidate.workerId === agentId);
    return actor === undefined ? undefined : this.#players.get(actor.figureId);
  }

  /** What is acted at the desks and the energy station from now on. `build` makes the room its dispensers need. */
  follow(activity: FloorActivity, words: SceneWords): void {
    this.#activity = activity;
    this.#words = words;
    this.#shows.follow(activity, words);
  }

  /** The figure of an agent in its chair, for whoever directs it there; undefined while it has none or is on its way. */
  figureOf(agentId: string): DirectedFigure | undefined {
    const player = this.#playerOf(agentId);
    const desk = player?.sits?.deskId;
    return desk === undefined || this.#rolls(desk) ? undefined : player?.robot.directed;
  }

  /**
   * Builds the room for a shift: its plan on the wall, and a place on the bench for everyone who
   * works it. A room built again, for more people, is looked at from where the last one was.
   */
  build(papers: readonly Paper[], cast: Cast, nameOf: (figure: Figure) => string): void {
    this.#shows.dispose();
    this.#shows = this.#newShows();
    this.#picture.scene.add(this.#shows.group);
    if (this.#words !== null) this.#shows.follow(this.#activity, this.#words);
    const stood = this.#stage === null ? null : this.#whereAllStand();
    for (const part of this.#built) discard(part);
    for (const [id, desk] of this.#desks) this.#remove(id, desk);
    this.#players.clear();
    this.#stage = null;
    this.#plan = null;
    this.#coming.clear();
    this.#crews.dismiss();
    this.#unwritten.clear();
    const layout = layoutOf({ papers: papers.length, figures: cast.figures.length, places: cast.seating.places, activity: this.#activity });
    const { size, plan, seats } = layout;
    const { width, depth } = size;
    this.#places = layout.places;
    this.#station = layout.station;
    this.#stood = stood;
    this.#resizeTo(size);
    const wall = -depth / 2 + WALL_AT;
    this.#room = new Room(this.#size, EDGE + plan + 0.2, width / 2 - EDGE - plan - SHELF / 2);
    this.#board = new Board(papers, layout.board, this.palette);
    at(this.#board.group, width / 2 - EDGE - plan / 2, 0, wall + 0.16);
    this.#board.group.updateMatrixWorld(true);
    const bench = new Bench(cast.figures.length);
    const benchX = width / 2 - EDGE - plan - SHELF - seats / 2;
    at(bench.group, benchX, 0, -depth / 2 + BENCH_AT);
    this.#built = [this.#room.group, this.#board.group, bench.group];
    this.#spots = new Spots({ size, places: layout.places, benchX, bench, board: this.#board });
    this.#acts = this.#newActs();
    cast.figures.forEach((figure, place) => {
      const robot = new Robot(figure, nameOf(figure));
      this.#players.set(figure.id, { figure, robot, errands: new Errands(robot), place, where: new Vector3(), sits: null, satAt: null });
      this.#built.push(robot.group);
    });
    this.#picture.scene.add(...this.#built);
    for (const paper of papers) {
      const parts = this.#board.partsOf(paper.itemId);
      if (parts !== undefined) mark({ kind: "station", itemId: paper.itemId }, parts.face);
    }
    this.#light();
    this.#picture.reach();
  }

  /**
   * Shows the floor at one moment: acted out from the moment before where `acted`, else as it stands.
   * In a room built again there is no moment before: everyone and every desk then moves from where it was.
   * While nobody can see the page nothing is acted out: a night of moments would all wait for the person to come back.
   */
  show(moment: Stage, moves: boolean): void {
    const acted = moves && !this.reducedMotion && !document.hidden;
    const stood = acted ? this.#stood : null;
    this.#stood = null;
    // A desk nobody has brought into the room or sits at yet comes with whoever sits down there.
    const stage = stood === null ? moment : { ...moment, desks: moment.desks.filter(({ id }) => stood.desks.has(id) || moment.actors.some((actor) => actor.seat?.deskId === id)) };
    const before = stood === null ? this.#stage : beforeDesks(stage, stood.desks);
    this.#stage = stage;
    this.#plan = null;
    this.#ranOn = acted ? 0 : RUN_ON_MS;
    this.#papers = new Map(stage.papers.map((paper) => [paper.itemId, paper]));
    this.#room?.dim(stage.paused ? this.palette.paused : null);
    for (const actor of stage.actors) this.#name(actor);
    this.#picture.frame();
    if (before === null || !acted) {
      this.#settle(stage);
      return;
    }
    if (stood !== null) this.#moveIn(stood, before, stage);
    const trips = tripsBetween(before, stage);
    const handed = handedOn(before, stage);
    for (const [id, was] of handed) this.#handOn(was, id);
    const rolls = rolledIn(before, stage, handed);
    // A desk that is not in the room yet waits for whoever rolls it in, now or since an earlier moment.
    for (const desk of stage.desks) this.#stand(desk, [...rolls.values()].includes(desk) || this.#desks.get(desk.id)?.gone === true);
    const [hung, taken] = [[...trips.values()].flatMap((trip) => trip.hang), [...trips.values()].flatMap((trip) => trip.take)];
    for (const itemId of taken) this.#coming.add(itemId);
    this.#placePapers(hung, taken, stage.papers);
    const notes = this.#notesBetween(before, stage);
    this.#park();
    this.#actOut(before, stage, { trips, notes, rolls });
    this.#behind = true;
  }

  /** Has everyone do what brings them from one moment to the next. */
  #actOut(before: Stage, stage: Stage, { trips, notes, rolls }: Readonly<{ trips: ReturnType<typeof tripsBetween>; notes: ReadonlyMap<string, Notes>; rolls: ReturnType<typeof rolledIn> }>): void {
    // Those who leave go first, so whoever comes for them knows to wait.
    const leaving = new Set(stage.departures.filter((each) => !before.departures.some((known) => known.id === each.id)).map((each) => each.figureId));
    for (const actor of stage.actors.toSorted((left, right) => Number(leaving.has(right.figureId)) - Number(leaving.has(left.figureId)))) {
      const was = before.actors.find((candidate) => candidate.figureId === actor.figureId);
      const departure = stage.departures.find((each) => each.figureId === actor.figureId && !before.departures.some((known) => known.id === each.id));
      const player = this.#players.get(actor.figureId);
      if (was !== undefined && player !== undefined) this.#acts.act(player, was, actor, { trip: trips.get(actor.figureId) ?? NO_TRIP, notes: notes.get(actor.figureId), departure, rolls: rolls.get(actor.figureId) });
    }
  }

  /** Lights the workshop for the moment it shows, on the person's own clock. */
  setTime(time: number): void {
    this.#room?.setTime(time);
    const sky = skyAt(time);
    this.#lamps = sky.lamps;
    this.#picture.light(sky);
    this.#light();
  }

  /** Follows a change of theme. */
  repaint(palette: FloorPalette): void {
    this.palette = palette;
    if (this.#stage !== null) this.#refresh(this.#stage);
  }

  dispose(): void {
    cancelAnimationFrame(this.#frame);
    document.removeEventListener("visibilitychange", this.#look);
    this.#shows.dispose();
    this.#timer.dispose();
    this.#picture.dispose();
  }

  #light(): void {
    this.#room?.light(this.#lamps);
    for (const desk of this.#desks.values()) desk.light(this.#lamps);
  }

  /** Who a figure is in the shift just now: what a click on it opens, what it is there for, and whether it wears the cap. */
  #name(actor: Actor): void {
    const player = this.#players.get(actor.figureId);
    if (player === undefined) return;
    mark(actor.workerId === null ? null : { kind: "worker", workerId: actor.workerId }, player.robot.group, player.robot.body);
    player.robot.wearCap(actor.coordinates);
    player.robot.task(actor.role === null ? null : this.#titleOf(actor.role, actor));
    // Whoever looks into a screen has its back to the person, and its name there, so nothing hangs before the screens.
    player.robot.namedBehind = actor.seat?.side === SIDES.near;
  }

  /** Its role, with the number of its candidate, and its character when it has one. */
  #titleOf(role: WorkerRole, { number, character }: Actor): string {
    const title = this.palette.labels?.role(role, number) ?? `${role} ${number === null ? "" : String(number)}`.trim();
    const named = character === null ? "" : `${character.mark} ${character.name}`.trim();
    return character === null ? title : `${title} · ${named}`;
  }

  /** Hangs papers that stay on the board, and lays desks whose papers are not being carried back. */
  #placePapers(hung: readonly string[], taken: readonly string[], papers: readonly Paper[]): void {
    for (const paper of papers) if (!hung.includes(paper.itemId) && !taken.includes(paper.itemId)) this.#hang(paper.itemId);
    // A desk whose paper is being taken back to the board stands until it has been.
    for (const id of this.#desks.keys()) if (!hung.includes(id)) this.#lay(id);
  }

  /** Draws an item's paper on the board as it stands now. */
  #hang(itemId: string): void {
    const paper = this.#papers.get(itemId);
    const parts = this.#board?.partsOf(itemId);
    if (paper === undefined || parts === undefined) return;
    const [holder] = paper.holders;
    this.#board?.show(paper, holder === undefined ? null : (this.#players.get(holder)?.figure.colour ?? null), this.palette);
    mark(decisionPick([paper]), parts.note);
  }

  /** Pins up the notes of every decision waiting at this moment, but those somebody is still on the way to pin. */
  #park(): void {
    const ids = this.#stage?.decisionIds.filter((id) => !this.#unwritten.has(id)) ?? [];
    this.#board?.showParking(ids, (decisionId, note) => { mark({ kind: "decision", decisionId }, note); });
  }

  /** A decision's note is on the board: whoever brought it has pinned it. */
  #pin(decisionId: string): void {
    this.#unwritten.delete(decisionId);
    this.#park();
  }

  /** Gives a desk nobody sits at any more to another item, with nothing left on it. */
  #handOn(was: string, id: string): void {
    const desk = this.#desks.get(was);
    if (desk === undefined || this.#desks.has(id)) return;
    this.#desks.delete(was);
    this.#desks.set(id, desk);
    desk.empty(this.palette);
  }

  /** A desk of the moment, standing in its place or about to be rolled there, with a chair for everyone at it. */
  #stand(standing: StandingDesk, rolled = false): Desk {
    const { id, itemId, place } = standing;
    let desk = this.#desks.get(id);
    // A desk only ever grows, so a moment it was smaller at, such as one before it on a seek, has a new one.
    if (desk?.exceeds(standing) === true) {
      this.#remove(id, desk);
      desk = undefined;
    }
    const before = desk;
    if (desk === undefined) {
      desk = new Desk(id, itemId === null, this.palette);
      desk.light(this.#lamps);
      this.#desks.set(id, desk);
      this.#picture.scene.add(desk.group);
    }
    this.#spots.put(id, place);
    desk.fit(standing);
    const number = itemId === null ? undefined : this.#papers.get(itemId)?.number;
    desk.sign(number === undefined ? null : (this.palette.labels?.item(number) ?? String(number)));
    mark(itemId === null ? { kind: "worker", workerId: LEAD_DESK } : { kind: "station", itemId }, desk.group, ...desk.screens);
    if (rolled) return desk;
    const { x, z } = this.#places.at(place);
    if (before === undefined) desk.push(x, z, 0);
    desk.place(x, z);
    desk.bring(true);
    return desk;
  }

  /** Lays a desk's item on it as it stands now, but a paper still on its way; a desk nobody needs any more goes. */
  #lay(deskId: string): void {
    const desk = this.#desks.get(deskId);
    if (desk === undefined) return;
    if (this.#stage?.desks.some((standing) => standing.id === deskId) !== true) {
      desk.show(null, this.palette);
      desk.bring(false);
      return;
    }
    const known = this.#coming.has(deskId) ? undefined : this.#papers.get(deskId);
    // With nobody on it, and nobody who left it there, the paper hangs on the board.
    const paper = known !== undefined && (known.holders.length > 0 || known.left !== null) ? known : undefined;
    desk.show(paper ?? null, this.palette);
    mark(paper === undefined ? null : decisionPick([paper]), desk.bubble, desk.speech);
  }

  #refresh(stage: Stage): void {
    for (const paper of stage.papers) this.#hang(paper.itemId);
    for (const id of this.#desks.keys()) this.#lay(id);
    this.#park();
    this.#behind = false;
  }

  /** Puts everyone where they are at this moment, with no walking. */
  #settle(stage: Stage): void {
    for (const burst of this.#bursts) discard(burst.group);
    this.#bursts = [];
    // A jump drops every errand on the way, so nobody waits on a paper or a note any more.
    this.#coming.clear();
    this.#crews.dismiss();
    this.#unwritten.clear();
    this.#rolling.clear();
    const standing = new Set(stage.desks.map((desk) => desk.id));
    for (const [id, desk] of this.#desks) if (!standing.has(id)) this.#remove(id, desk);
    for (const each of stage.desks) {
      const desk = this.#stand(each);
      desk.clear();
      const { x, z } = this.#places.at(each.place);
      desk.place(x, z, true);
    }
    for (const actor of stage.actors) {
      const player = this.#players.get(actor.figureId);
      if (player === undefined) continue;
      const spot = this.#spots.of(actor, player.place);
      player.robot.release();
      player.robot.say(null);
      player.robot.wearBandage(actor.bandaged);
      player.errands.jump(spot);
      player.where = spot.at;
      player.sits = null;
      this.#take(player, actor.seat);
      player.satAt = null;
    }
    this.#refresh(stage);
  }

  /** Where everyone is just now, and every desk that has come into the room. */
  #whereAllStand(): Stood {
    const spotOf = ({ position, rotation }: Object3D) => ({ at: position.clone(), facing: rotation.y });
    return {
      desks: new Map([...this.#desks].filter(([, desk]) => !desk.gone).map(([id, desk]) => [id, spotOf(desk.group)])),
      figures: new Map([...this.#players].map(([id, { robot, sits }]) => [id, { ...spotOf(robot.group), seated: robot.seated, sits }])),
    };
  }

  /** Gives the room its size. It grows from the corner the plan hangs in, and the view goes along, so what stands there is seen to stay. */
  #resizeTo(size: { readonly width: number; readonly depth: number; readonly height: number }): void {
    const shift = new Vector3((size.width - this.#size.width) / 2, 0, (this.#size.depth - size.depth) / 2);
    this.#size = size;
    for (const { at } of [...(this.#stood?.desks.values() ?? []), ...(this.#stood?.figures.values() ?? [])]) at.add(shift);
    this.#picture.shift(shift);
  }

  /**
   * Puts everyone and every desk back where they were in the last room, on the way to their places at
   * `before` in this one. Whoever has another place at `stage` sets out for that from there instead.
   */
  #moveIn(stood: Stood, before: Stage, stage: Stage): void {
    this.#settle(before);
    for (const { id, place } of before.desks) {
      const [desk, from, to] = [this.#desks.get(id), stood.desks.get(id), this.#places.at(place)];
      if (desk === undefined || from === undefined || Math.hypot(from.at.x - to.x, from.at.z - to.z) < STANDS) continue;
      desk.push(from.at.x, from.at.z, from.facing);
      desk.place(to.x, to.z);
      this.#rolling.set(desk, to);
    }
    for (const [index, actor] of before.actors.entries()) {
      const [player, from] = [this.#players.get(actor.figureId), stood.figures.get(actor.figureId)];
      if (player === undefined || from === undefined) continue;
      player.robot.group.position.copy(from.at);
      player.robot.group.rotation.y = from.facing;
      if (from.seated && sameChair(from.sits, actor.seat)) {
        player.errands.settle(this.#spots.of(actor, player.place));
        continue;
      }
      this.#take(player, null);
      player.where = from.at;
      if (sameChair(actor.seat, stage.actors[index]?.seat ?? null)) this.#acts.sitDown(player, actor, []);
    }
  }

  /** Takes everyone who sits at a desk on its way along on their chairs, until it stands. */
  #ride(): void {
    for (const [desk, to] of this.#rolling) {
      const left = desk.group.position.clone().sub(new Vector3(to.x, 0, to.z));
      if (left.length() < STANDS) {
        left.setScalar(0);
        this.#rolling.delete(desk);
        this.#seated += 1;
      }
      for (const { robot, sits } of this.#players.values()) if (sits !== null && robot.seated && this.#desks.get(sits.deskId) === desk) robot.group.position.copy(this.#spots.seatAt(sits)).add(left);
    }
  }

  #remove(id: string, desk: Desk): void {
    discard(desk.group);
    this.#rolling.delete(desk);
    this.#desks.delete(id);
    this.#spots.forget(id);
  }

  /** Sits a figure on a chair, or has it get up from the one it has. */
  #take(player: Player, seat: DeskSeat | null): void {
    if (player.sits !== null && !sameChair(player.sits, seat)) this.#desks.get(player.sits.deskId)?.seat(player.sits, null);
    if (player.sits !== null && seat === null) player.robot.release();
    player.sits = seat;
    player.satAt = seat === null ? null : this.clock.at;
    this.#seated += 1;
    if (seat !== null) this.#desks.get(seat.deskId)?.seat(seat, player.figure.colour);
  }

  /**
   * Every decision parked since the moment before, as the notes each figure brings to the board. Those
   * who bring one stand side by side there; a decision nobody at a desk can bring is pinned at once.
   */
  #notesBetween(before: Stage, now: Stage): ReadonlyMap<string, Notes> {
    const known = new Set(before.decisionIds);
    const byNoter = new Map<string, string[]>();
    for (const decisionId of now.decisionIds) {
      const noter = now.notedBy.get(decisionId);
      if (known.has(decisionId) || noter === undefined || !this.#players.has(noter)) continue;
      byNoter.set(noter, [...(byNoter.get(noter) ?? []), decisionId]);
      this.#unwritten.add(decisionId);
    }
    const parking = this.#spots.atParking();
    const places = sideBySide(parking, byNoter.size);
    return new Map([...byNoter].map(([noter, decisionIds], index) => [noter, { decisionIds, at: places[index] ?? parking }]));
  }

  /** Hangs a paper back up, and cheers when it is done. */
  #close(itemId: string): void {
    this.#hang(itemId);
    if (this.#board === null || this.#papers.get(itemId)?.state !== STATION_STATES.done) return;
    const { middle, width } = this.#board.spread;
    const allDone = [...this.#papers.values()].every((paper) => paper.state === STATION_STATES.done);
    const burst = allDone ? new Burst(middle, width, CHEERS.plan) : new Burst(this.#board.placeOf(itemId), 0, CHEERS.item);
    this.#bursts.push(burst);
    this.#picture.scene.add(burst.group);
  }

  /** Where something happens just now: everyone on the way or in a scene, and each crew with whom it carries. */
  *#action(): Generator<Vector3> {
    for (const { robot, errands } of this.#players.values()) if (errands.busy || robot.engaged) yield robot.group.position;
    yield* this.#crews.positions;
  }

  /** The scenes at the desks and the energy station, at the instant on screen. */
  #play(): void {
    const { plan, clock } = this;
    if (plan === null) return;
    for (const { robot } of this.#players.values()) robot.eases = !clock.still;
    this.#shows.show({ plan, clock, timing: this.#timing, seated: this.#seated, station: this.#station });
  }

  /** How far out the floor is in use just now: to the front row anybody has a desk in, and to the energy station. */
  get #front(): number {
    const rows = (this.#stage?.desks ?? []).map(({ place }) => this.#places.at(place).z + FRONT);
    const station = this.#station.width === 0 ? [] : [this.#station.z + STATION_AT];
    return Math.max(-this.#size.depth / 2 + FIRST_ROW + FRONT, ...rows, ...station);
  }

  /** What there is to see: the room, as far out as it is in use, and as high as the highest thing at its wall. */
  get #shown(): Omit<Shown, "aspect"> {
    const { height } = this.#size;
    const tall = this.#activity.competitions.size > 0 ? Math.max(height, BOARD.middle + BOARD.height / 2) : height;
    return { room: this.#size, front: this.#front, tall };
  }

  /** Nothing is drawn while nobody can see it. */
  readonly #look = (): void => {
    cancelAnimationFrame(this.#frame);
    if (!document.hidden) this.#loop();
  };

  readonly #loop = (): void => {
    if (document.hidden) return;
    this.#frame = requestAnimationFrame(this.#loop);
    this.#timer.update();
    this.#live();
    this.#play();
    for (const { robot, sits } of this.#players.values()) if (robot.seated && sits !== null) this.#desks.get(sits.deskId)?.face(sits, robot.group.rotation.y);
    this.#picture.draw([...this.#players.values()].map(({ robot }) => robot.plate), this.reducedMotion ? null : this.#timer.getDelta());
  };

  /** Moves the figures, desks, crews and bursts on by one frame, unless motion is reduced. */
  #live(): void {
    if (this.reducedMotion) return;
    const passed = Math.min(this.#timer.getDelta(), LONGEST_FRAME);
    const time = this.#timer.getElapsed();
    if (!this.busy) this.#ranOn = Math.min(RUN_ON_MS, this.#ranOn + passed * SECOND_MS);
    for (const { robot, errands } of this.#players.values()) {
      errands.live(passed, this.pace);
      robot.live(time, passed);
    }
    for (const [id, desk] of this.#desks) {
      desk.live(time, passed * this.pace);
      if (desk.gone && this.#stage?.desks.some((standing) => standing.id === id) !== true) this.#remove(id, desk);
    }
    this.#ride();
    this.#crews.live(time, passed, this.pace);
    this.#picture.live(() => this.#action(), passed);
    this.#bursts = this.#bursts.filter((burst) => {
      if (burst.live(passed)) return true;
      discard(burst.group);
      return false;
    });
    if (this.#behind && !this.busy && this.#stage !== null) this.#refresh(this.#stage);
  }
}
