import { Sprite, SpriteMaterial } from "three";
import { MATERIALS } from "./palette";
import { drawing, FONT } from "./shapes";

const WIDTH = 512;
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

const drawPlate = ({ name, task, word }: PlateWords, color: string, height: number) =>
  drawing(WIDTH, height, (context) => {
    context.textAlign = "center";
    context.textBaseline = "middle";
    const widthOf = (text: string, font: string): number => {
      context.font = font;
      return Math.min(WIDTH, context.measureText(text).width + PADDING * 2);
    };
    const write = (text: string, font: string, middle: number): void => {
      context.font = font;
      context.fillStyle = "#ffffff";
      context.fillText(text, WIDTH / 2, middle + 3, WIDTH - PADDING);
    };
    const fill = (width: number, top: number, tall: number, style: string, corners: number | number[]): void => {
      context.fillStyle = style;
      context.beginPath();
      context.roundRect((WIDTH - width) / 2, top, width, tall, corners);
      context.fill();
    };
    let top = 0;
    if (word !== null) {
      fill(widthOf(word, ROWS.word.font), 0, ROWS.word.height, MATERIALS.alarm, ROWS.word.height / 2);
      write(word, ROWS.word.font, ROWS.word.height / 2);
      top = ROWS.word.height + GAP;
    }
    const width = Math.max(widthOf(name, ROWS.name.font), task === null ? 0 : widthOf(task, ROWS.task.font));
    fill(width, top, ROWS.name.height, color, task === null ? CORNER : [CORNER, CORNER, 0, 0]);
    write(name, ROWS.name.font, top + ROWS.name.height / 2);
    if (task === null) return;
    fill(width, top + ROWS.name.height, ROWS.task.height, MATERIALS.ink, [0, 0, CORNER, CORNER]);
    write(task, ROWS.task.font, top + ROWS.name.height + ROWS.task.height / 2);
  });

/** The plate that names somebody and always faces the person. It stands on its place, and grows up from it. */
export class Nameplate {
  readonly sprite = new Sprite(new SpriteMaterial({ transparent: true, depthWrite: false }));
  #shown = "";
  #height = 0;
  #size = 1;

  constructor(private readonly color: string) {
    this.sprite.center.set(0.5, 0);
  }

  write(words: PlateWords): void {
    const shown = JSON.stringify(words);
    if (shown === this.#shown) return;
    this.#shown = shown;
    this.#height = ROWS.name.height + (words.task === null ? 0 : ROWS.task.height) + (words.word === null ? 0 : ROWS.word.height + GAP);
    this.sprite.material.map?.dispose();
    this.sprite.material.map = drawPlate(words, this.color, this.#height);
    this.sprite.material.needsUpdate = true;
    this.#fit();
  }

  /** How much larger than its own size it is drawn, so it can be read from where the camera is. */
  size(size: number): void {
    if (size === this.#size) return;
    this.#size = size;
    this.#fit();
  }

  #fit(): void {
    this.sprite.scale.set(WIDTH * PIXEL * this.#size, this.#height * PIXEL * this.#size, 1);
  }
}
