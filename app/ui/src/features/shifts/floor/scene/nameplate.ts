import { Sprite, SpriteMaterial, Vector3 } from "three";
import { MATERIALS } from "./palette";
import { DRAWN, drawing, FONT } from "./shapes";

/** How wide a plate gets, in the pixels it is drawn with; longer words are written narrower. */
const MOST_WIDE = 512;
const PADDING = 30;
const CORNER = 24;
/** The rows of a plate from the top, in the pixels they are drawn with. */
const ROWS = { word: { height: 72, font: `700 46px ${FONT}` }, name: { height: 82, font: `700 54px ${FONT}` }, task: { height: 62, font: `600 42px ${FONT}` } } as const;
/** The room left between the word and the name under it. */
const GAP = 10;
/** The size of one of those pixels in the room. */
const PIXEL = 0.0031;

/** What is written over somebody. */
export interface PlateWords {
  readonly name: string;
  /** What it is there for; null for nothing. */
  readonly task: string | null;
  /** How it fares, such as why it left; null for nothing to say. */
  readonly word: string | null;
}

/** As wide as the widest of its rows, so a click beside the words is not one on the plate. */
const widthOf = ({ name, task, word }: PlateWords): number => {
  const ruler = document.createElement("canvas").getContext("2d");
  if (ruler === null) return MOST_WIDE;
  const across = ([text, font]: readonly [string | null, string]): number => {
    if (text === null) return 0;
    ruler.font = font;
    return ruler.measureText(text).width + PADDING * 2;
  };
  return Math.min(MOST_WIDE, Math.ceil(Math.max(across([name, ROWS.name.font]), across([task, ROWS.task.font]), across([word, ROWS.word.font]))));
};

const drawPlate = ({ name, task, word }: PlateWords, color: string, width: number, height: number) =>
  drawing(width, height, (context) => {
    context.textAlign = "center";
    context.textBaseline = "middle";
    const row = (text: string, { font, height: tall }: (typeof ROWS)[keyof typeof ROWS], top: number, behind: string, corners: number | number[]): void => {
      context.fillStyle = behind;
      context.beginPath();
      context.roundRect(0, top, width, tall, corners);
      context.fill();
      context.font = font;
      context.fillStyle = "#ffffff";
      context.fillText(text, width / 2, top + tall / 2 + 3, width - PADDING);
    };
    let top = 0;
    if (word !== null) {
      row(word, ROWS.word, 0, MATERIALS.alarm, ROWS.word.height / 2);
      top = ROWS.word.height + GAP;
    }
    row(name, ROWS.name, top, color, task === null ? CORNER : [CORNER, CORNER, 0, 0]);
    if (task !== null) row(task, ROWS.task, top + ROWS.name.height, MATERIALS.ink, [0, 0, CORNER, CORNER]);
  });

/** The plate that names somebody and always faces the person. It stands on its place and grows up from it, or hangs down from it. */
export class Nameplate {
  readonly sprite = new Sprite(new SpriteMaterial({ transparent: true, depthWrite: false }));
  /** Where it stands on whoever it names, before it makes room for others. */
  readonly place = new Vector3();
  #raised = 0;
  #written = "";
  #across = 0;
  #height = 0;
  #size = 1;

  constructor(private readonly color: string) {
    this.sprite.renderOrder = DRAWN.names;
    this.hang(false);
  }

  /** Has it hang from its place, or stand on it. */
  hang(on: boolean): void {
    this.sprite.center.set(0.5, on ? 1 : 0);
  }

  get hangs(): boolean {
    return this.sprite.center.y === 1;
  }

  write(words: PlateWords): void {
    const shown = JSON.stringify(words);
    if (shown === this.#written) return;
    this.#written = shown;
    this.#height = ROWS.name.height + (words.task === null ? 0 : ROWS.task.height) + (words.word === null ? 0 : ROWS.word.height + GAP);
    this.sprite.material.map?.dispose();
    this.#across = widthOf(words);
    this.sprite.material.map = drawPlate(words, this.color, this.#across, this.#height);
    this.sprite.material.needsUpdate = true;
    this.#fit();
  }

  /** Whether it is in the room to be seen. */
  get shown(): boolean {
    return this.sprite.visible && this.sprite.parent?.visible === true;
  }

  /** How wide and high it is in the room. */
  get width(): number {
    return this.#across * PIXEL * this.#size * this.#drawn;
  }

  get height(): number {
    return this.#height * PIXEL * this.#size * this.#drawn;
  }

  /** How high the row of its name is, before it is drawn any larger. */
  get row(): number {
    return ROWS.name.height * PIXEL * this.#drawn;
  }

  /** How much larger whoever it names is drawn. */
  get #drawn(): number {
    return this.sprite.parent?.scale.x ?? 1;
  }

  /** Its place in the room, without what it is raised by. */
  anchor(into: Vector3): Vector3 {
    this.sprite.parent?.updateWorldMatrix(true, false);
    return into.copy(this.place).applyMatrix4(this.sprite.parent?.matrixWorld ?? this.sprite.matrixWorld);
  }

  /** Goes `share` of the way to standing `height` over its place, straight up in the room. */
  raise(height: number, share: number): void {
    this.#raised += (height - this.#raised) * share;
    const { parent } = this.sprite;
    this.anchor(this.sprite.position).y += this.#raised;
    parent?.worldToLocal(this.sprite.position);
  }

  /** How much larger than its own size it is drawn, so it can be read from where the camera is. */
  size(size: number): void {
    if (size === this.#size) return;
    this.#size = size;
    this.#fit();
  }

  #fit(): void {
    this.sprite.scale.set(this.#across * PIXEL * this.#size, this.#height * PIXEL * this.#size, 1);
  }
}
