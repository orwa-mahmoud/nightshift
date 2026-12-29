import { ACTION_KINDS } from "@contracts/catalog";
import { ASSISTANT_OFFSET_MAX, BLOCK_EDGES, CHAT_PANEL_SIZE, CHAT_PANELS_MAX, type ChatPanelPlace, DOCK_SIDES, DOCK_VISIBILITY, INLINE_EDGES, isAssistantPlace, type SettingsPatch } from "@contracts/settings";
import { useAction } from "@shared/catalog/context";

/** The arguments that say where something floats, measured from the window's nearer edges. */
const FLOATS = {
  inline: { type: "string", enum: Object.values(INLINE_EDGES), description: "The side to measure from: start or end, in the reading direction." },
  inlineOffset: { type: "number", minimum: 0, maximum: ASSISTANT_OFFSET_MAX, description: "Pixels from that side." },
  block: { type: "string", enum: Object.values(BLOCK_EDGES), description: "The edge to measure from: top or bottom." },
  blockOffset: { type: "number", minimum: 0, maximum: ASSISTANT_OFFSET_MAX, description: "Pixels from that edge." },
} as const;
const FLOATS_REQUIRED = ["inline", "inlineOffset", "block", "blockOffset"] as const;

/** Where the app's own parts stand: the dock's edge and how it shows, the assistant's button and the chat panels. */
export const usePlaceActions = (save: (patch: SettingsPatch) => Promise<unknown>): void => {
  useAction(
    () => ({
      descriptor: {
        key: "dock.move",
        kind: ACTION_KINDS.preference,
        description: "Move the dock to an edge of the screen.",
        arguments: {
          type: "object",
          properties: { side: { type: "string", enum: Object.values(DOCK_SIDES), description: "The edge to put the dock on." } },
          required: ["side"],
          additionalProperties: false,
        },
      },
      run: async (args) => save({ dock: { side: args.side as (typeof DOCK_SIDES)[keyof typeof DOCK_SIDES] } }),
    }),
    [save],
  );

  useAction(
    () => ({
      descriptor: {
        key: "dock.visibility",
        kind: ACTION_KINDS.preference,
        description: "Show the dock, collapse it, or hide it until the pointer reaches its edge.",
        arguments: {
          type: "object",
          properties: {
            visibility: { type: "string", enum: Object.values(DOCK_VISIBILITY), description: "How the dock shows." },
          },
          required: ["visibility"],
          additionalProperties: false,
        },
      },
      run: async (args) =>
        save({ dock: { visibility: args.visibility as (typeof DOCK_VISIBILITY)[keyof typeof DOCK_VISIBILITY] } }),
    }),
    [save],
  );

  useAction(
    () => ({
      descriptor: {
        key: "assistant.move",
        kind: ACTION_KINDS.preference,
        description:
          "Move the assistant's button: how far, in pixels, from the start or end side of the window, and from its top or bottom. Its panel opens beside it.",
        arguments: {
          type: "object",
          properties: FLOATS,
          required: FLOATS_REQUIRED,
          additionalProperties: false,
        },
      },
      run: async (args) => {
        if (!isAssistantPlace(args)) throw new Error("the place needs whole pixel offsets and a start or end side and a top or bottom edge");
        return save({ assistantPlace: args });
      },
    }),
    [save],
  );

  useAction(
    () => ({
      descriptor: {
        key: "chat.place",
        kind: ACTION_KINDS.preference,
        description: "Move a chat panel and set its size. Each of the panels that open next to each other keeps a place and a size of its own.",
        arguments: {
          type: "object",
          properties: {
            panel: { type: "number", minimum: 1, maximum: CHAT_PANELS_MAX, description: "Which panel: 1 for the first, 2 for the one opened beside it, and so on." },
            ...FLOATS,
            width: { type: "number", minimum: CHAT_PANEL_SIZE.minWidth, maximum: ASSISTANT_OFFSET_MAX, description: "Its width in pixels." },
            height: { type: "number", minimum: CHAT_PANEL_SIZE.minHeight, maximum: ASSISTANT_OFFSET_MAX, description: "Its height in pixels." },
          },
          required: ["panel", ...FLOATS_REQUIRED, "width", "height"],
          additionalProperties: false,
        },
      },
      run: async ({ panel, ...place }) => save({ chatPanels: { [String(panel)]: place as unknown as ChatPanelPlace } }),
    }),
    [save],
  );
};
