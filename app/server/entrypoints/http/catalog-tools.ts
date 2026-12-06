import type { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { z } from "zod";
import type { ActionCall, CatalogEntry, Receipt } from "../../../contracts/catalog.js";
import { CATALOG_TOOLS } from "../../../contracts/catalog.js";
import { NoScreenError } from "../../application/chat/catalog-bridge.js";
import type { SessionTool } from "../../domain/chat/session-tools.js";

/** What a door onto the open screen's catalog needs: the actions it may call now, and a way to call one. */
export interface CatalogDoor {
  hasScreen(): boolean;
  tools(): readonly SessionTool[];
  call(call: ActionCall): Promise<Receipt>;
}

export const toolText = (value: unknown, isError = false) => ({
  content: [{ type: "text" as const, text: typeof value === "string" ? value : JSON.stringify(value) }],
  ...(isError ? { isError: true } : {}),
});

const entriesOf = (tools: readonly SessionTool[]): CatalogEntry[] =>
  tools.map(({ descriptor: { key, kind, description } }) => ({ key, kind, description })).sort((a, b) => a.key.localeCompare(b.key));

/**
 * Three tools that stay the same while the screen changes: list what the open screen offers, describe
 * one action, run one. An MCP client reads its tools once, so one tool per action would go stale the
 * moment the person or the agent moves to another page.
 */
export const registerCatalogTools = (server: McpServer, door: CatalogDoor): void => {
  server.registerTool(
    CATALOG_TOOLS.catalog,
    {
      description:
        "Lists the actions the open screen offers right now, each with its key, kind and one sentence. The list changes as the screen changes, so read it again after a page changes. Describe one, then execute it.",
      inputSchema: {},
    },
    async () => (door.hasScreen() ? toolText({ screenOpen: true, actions: entriesOf(door.tools()) }) : toolText({ screenOpen: false, actions: [], detail: new NoScreenError().message })),
  );

  server.registerTool(
    CATALOG_TOOLS.describe,
    {
      description: "Returns one action's kind and arguments. key is an action key from catalog.",
      inputSchema: { key: z.string().describe("The action key from catalog, such as dock.move.") },
    },
    async ({ key }) => {
      if (!door.hasScreen()) return toolText(new NoScreenError().message, true);
      const tool = door.tools().find((candidate) => candidate.descriptor.key === key);
      return tool === undefined ? toolText(`no action ${key} is on the open screen; read catalog again`, true) : toolText({ ...tool.descriptor, arguments: tool.schema });
    },
  );

  server.registerTool(
    CATALOG_TOOLS.execute,
    {
      description:
        "Runs one action on the open screen and returns its receipt. Pass expectedRevision from the last receipt so a stale call is refused, and your own idempotencyKey so the same key runs once. A write waits for approval in the app, and the receipt then says awaiting-approval.",
      inputSchema: {
        key: z.string().describe("The action key from catalog."),
        args: z.record(z.string(), z.unknown()).optional().describe("The action's arguments. Omit them when it takes none."),
        expectedRevision: z.number().int().optional().describe("The revision from the last receipt. An older one is refused."),
        idempotencyKey: z.string().describe("Your replay id. The same key runs once."),
      },
    },
    async ({ key, args, expectedRevision, idempotencyKey }) => {
      if (!door.hasScreen()) return toolText(new NoScreenError().message, true);
      // An action the screen does not offer still reaches it, so the answer is its receipt: rejected, unknown-action.
      const bound = door.tools().find((candidate) => candidate.descriptor.key === key)?.bound ?? {};
      try {
        const receipt = await door.call({
          key,
          // Bound arguments, such as a project session's own project, always win over what the agent sent.
          args: { ...(args ?? {}), ...bound },
          ...(expectedRevision === undefined ? {} : { expectedRevision }),
          idempotencyKey,
        });
        return toolText(receipt);
      } catch (error) {
        return toolText(error instanceof Error ? error.message : String(error), true);
      }
    },
  );
};
