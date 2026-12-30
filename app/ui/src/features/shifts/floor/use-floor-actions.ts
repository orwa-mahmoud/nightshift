import { ACTION_KINDS } from "@contracts/catalog";
import { isoOf } from "@core/time";
import { enumOf } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import type { FloorPick } from "./floor-scene";
import type { spanOf } from "./replay";
import type { storyOf } from "./story";
import type { useFloorPlayback } from "./use-floor-playback";

interface FloorInHand {
  readonly span: ReturnType<typeof spanOf>;
  readonly story: ReturnType<typeof storyOf>;
  readonly playback: ReturnType<typeof useFloorPlayback>;
  readonly stationIds: readonly string[];
  readonly decisionIds: readonly string[];
  /** The newest moment there is at a time. */
  readonly lastAt: (time: number) => unknown;
  readonly onPick: (pick: FloorPick) => void;
}

/** What an agent can do on the floor: move to a moment, play and pause, and open a station or a decision. */
export const useFloorActions = ({ span, story, playback, stationIds, decisionIds, lastAt, onPick }: FloorInHand): void => {
  const { playing, at } = playback;
  useAction(
    () => ({
      descriptor: {
        key: "floor.seek",
        kind: ACTION_KINDS.navigate,
        description: "Show the shift on the floor as it stood at one moment: an ISO time, or the id of a moment from the timeline.",
        arguments: { type: "object", properties: { to: { type: "string", description: "An ISO time, or a moment's id." } }, required: ["to"], additionalProperties: false },
      },
      isAvailable: () => span !== null,
      run: (args) => {
        const to = String(args.to);
        const moment = story.find((line) => line.id === to);
        const time = Date.parse(moment?.at ?? to);
        if (Number.isNaN(time)) throw new Error(`${to} is neither a time nor a moment of this shift`);
        playback.seek(time);
        return { at: isoOf(time), last: lastAt(time) };
      },
    }),
    [story, span?.from, span?.to],
  );
  useAction(
    () => ({
      descriptor: { key: "floor.play", kind: ACTION_KINDS.navigate, description: "Play the shift on the floor from the moment shown.", arguments: { type: "object", properties: {}, required: [], additionalProperties: false } },
      isAvailable: () => span !== null && !playing,
      run: playback.togglePlay,
    }),
    [span?.from, span?.to, playing, at],
  );
  useAction(
    () => ({
      descriptor: { key: "floor.pause", kind: ACTION_KINDS.navigate, description: "Pause the floor's playback.", arguments: { type: "object", properties: {}, required: [], additionalProperties: false } },
      isAvailable: () => playing,
      run: () => { playback.pause(); },
    }),
    [playing],
  );
  useAction(
    () => ({
      descriptor: {
        key: "floor.station",
        kind: ACTION_KINDS.navigate,
        description: "Open one station of the floor: its item and receipt.",
        arguments: { type: "object", properties: { itemId: { type: "string", enum: enumOf(stationIds), description: "The item." } }, required: ["itemId"], additionalProperties: false },
      },
      isAvailable: () => stationIds.length > 0,
      run: (args) => { onPick({ kind: "station", itemId: String(args.itemId) }); },
    }),
    [stationIds.join("|")],
  );
  useAction(
    () => ({
      descriptor: {
        key: "floor.decision",
        kind: ACTION_KINDS.navigate,
        description: "Open a decision lit on the floor, to read and answer it.",
        arguments: { type: "object", properties: { decisionId: { type: "string", enum: enumOf(decisionIds), description: "The decision." } }, required: ["decisionId"], additionalProperties: false },
      },
      isAvailable: () => decisionIds.length > 0,
      run: (args) => { onPick({ kind: "decision", decisionId: String(args.decisionId) }); },
    }),
    [decisionIds.join("|")],
  );
};
