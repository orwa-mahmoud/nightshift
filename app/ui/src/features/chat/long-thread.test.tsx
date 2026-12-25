import type { ChatEvent, KeptEvent } from "@contracts/chat";
import { act, screen } from "@testing-library/react";
import type { BlockContext } from "@shared/markdown/Blocks";
import { MantineProvider } from "@mantine/core";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useState } from "react";
import { renderToString } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { threadOf } from "./chat-thread";
import { Thread } from "./Thread";
import { useThread } from "./use-thread";

const AT = "2026-12-13T02:00:00Z";
const TURNS = 60;

/** A conversation of many turns, each answer with a link to a page of the app. */
const LONG: readonly KeptEvent[] = Array.from({ length: TURNS }, (_, turn): readonly ChatEvent[] => [
  { kind: "message", role: "user", text: `Question ${String(turn)}` },
  { kind: "message", role: "assistant", text: `See [the plan](/plans/${String(turn)}).` },
  { kind: "turn-end", isError: false, text: "" },
]).flatMap((events, turn) => events.map((event, index) => ({ seq: turn * 3 + index + 1, turn, at: AT, event })));

describe("a long conversation", () => {
  it("draws only the reply being written as it grows, and none of the messages before it", () => {
    const drawn: string[] = [];
    const links: BlockContext = { link: (href) => { drawn.push(href); return null; } };
    let write: (partial: string) => void = () => undefined;
    const Live = () => {
      const [partial, setPartial] = useState("");
      write = setPartial;
      // The page around a thread gives it new functions each time it is drawn.
      return <Thread items={useThread(LONG, partial, "")} host="claude" showTools links={links} onQuote={() => undefined} onReply={() => undefined} onEdit={() => Promise.resolve(true)} />;
    };
    renderWithProviders(<Live />);
    expect(new Set(drawn).size).toBe(TURNS);
    drawn.length = 0;
    act(() => { write("Look at [this](/drafts/1)"); });
    act(() => { write("Look at [this](/drafts/1) first"); });
    expect(new Set(drawn)).toEqual(new Set(["/drafts/1"]));
    expect(screen.getAllByTestId("chat-agent")).toHaveLength(TURNS + 1);
  });

  it("opens with its last messages, before the ones no screen holds are drawn", () => {
    const first = renderToString(
      <MantineProvider>
        <QueryClientProvider client={new QueryClient()}>
          <Thread items={threadOf(LONG)} host="claude" showTools />
        </QueryClientProvider>
      </MantineProvider>,
    );
    expect(first).toContain(`Question ${String(TURNS - 1)}`);
    expect(first).not.toContain("Question 0<");
  });
});
