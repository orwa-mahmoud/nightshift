import type { AssistantPlace, ChatPanelPlace } from "@contracts/settings";
import { useDirection } from "@mantine/core";
import { useDrag } from "@shared/hooks/use-drag";
import { type KeyboardEvent, type PointerEvent, useState } from "react";
import type { Room } from "./assistant-place";
import { boxOf, type Hold, panelPlaceOf, pull, rowPlace, WHOLE } from "./panel-place";

/** How far an arrow key moves a panel or its edge, in pixels. */
const KEY_STEP = 24;
const ARROWS: Readonly<Record<string, readonly [number, number]>> = { ArrowLeft: [-KEY_STEP, 0], ArrowRight: [KEY_STEP, 0], ArrowUp: [0, -KEY_STEP], ArrowDown: [0, KEY_STEP] };

/** The panel's lower corner that Shift and the arrow keys pull. */
const CORNER: Hold = { x: 1, y: 1 };

export interface PanelStand {
  /** The assistant's button, which panels never moved stand beside. */
  readonly button: AssistantPlace;
  /** Where the person put this panel; absent while they never moved it. */
  readonly kept: ChatPanelPlace | undefined;
  /** Which of the panels in the row it is, from 0, and how many there are. */
  readonly slot: number;
  readonly count: number;
  readonly room: Room;
  readonly onPlace: (place: ChatPanelPlace) => void;
}

/** Where a panel stands: the person moves it as a whole and pulls its edges and corners, by the pointer or the arrow keys. */
export const usePanelBox = ({ button, kept, slot, count, room, onPlace }: PanelStand) => {
  const { dir } = useDirection();
  /** Where it was put, until the settings say so too. */
  const [put, setPut] = useState<{ readonly place: ChatPanelPlace; readonly over: ChatPanelPlace | undefined } | null>(null);
  const place = put !== null && put.over === kept ? put.place : (kept ?? rowPlace(button, slot, count, room));
  const box = boxOf(place, room, dir);
  const change = (hold: Hold, dx: number, dy: number): void => {
    const next = panelPlaceOf(pull(box, hold, dx, dy, room), room, dir);
    setPut({ place: next, over: kept });
    onPlace(next);
  };
  const { drag, handlers } = useDrag<HTMLElement, Hold>(
    (event: PointerEvent<HTMLElement>) => {
      const { x, y } = event.currentTarget.dataset;
      if (x !== undefined && y !== undefined) return { x: Number(x), y: Number(y) } as Hold;
      // The top bar moves the panel; the buttons in it keep their own press.
      return event.target instanceof Element && event.target.closest("button, a") !== null ? null : WHOLE;
    },
    ({ taken, dx, dy }) => { change(taken, dx, dy); },
  );
  const onArrow = (event: KeyboardEvent<HTMLElement>): void => {
    const step = ARROWS[event.key];
    if (step === undefined) return;
    event.preventDefault();
    change(event.shiftKey ? CORNER : WHOLE, ...step);
  };
  return { box: drag === null ? box : pull(box, drag.taken, drag.dx, drag.dy, room), dragging: drag !== null, handlers, onArrow };
};
