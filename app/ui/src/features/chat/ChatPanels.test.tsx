import { DEFAULT_ASSISTANT_PLACE } from "@contracts/settings";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { clickCall, useAction, useCatalog } from "@shared/catalog/context";
import { useChatPanel } from "@shared/chat/panel";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useEffect, useState } from "react";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { ChatPanels } from "./ChatPanels";

const PROBE = "chat.probe";

/** A conversation as the panels see it: something to write in, and an action of the kind every conversation offers. */
const Conversation = ({ sessionId }: Readonly<{ sessionId: string }>) => {
  useAction(() => ({ descriptor: { key: PROBE, kind: ACTION_KINDS.read, description: "Which conversation answers.", arguments: NO_ARGUMENTS }, run: () => sessionId }), [sessionId]);
  return <textarea aria-label={`Message ${sessionId}`} />;
};
vi.mock("./ChatView", () => ({ ChatView: (props: { sessionId: string }) => <Conversation {...props} /> }));

const Asked = () => {
  const catalog = useCatalog();
  const [answer, setAnswer] = useState("");
  return <button type="button" onClick={() => void catalog.execute(clickCall(PROBE)).then((receipt) => { setAnswer(JSON.stringify(receipt)); })}>Ask {answer}</button>;
};

const WIDE = window.innerWidth;

const Opened = ({ ids }: Readonly<{ ids: readonly string[] }>) => {
  const { open } = useChatPanel();
  useEffect(() => { ids.forEach((sessionId) => { open({ sessionId }); }); }, [ids, open]);
  return null;
};

const renderPanels = async (ids: readonly string[]) => {
  const onPlace = vi.fn();
  renderWithProviders(<MemoryRouter><Asked /><Opened ids={ids} /><ChatPanels button={DEFAULT_ASSISTANT_PLACE} places={undefined} onPlace={onPlace} /></MemoryRouter>);
  await waitFor(() => { expect(screen.getAllByTestId("chat-panel")).toHaveLength(ids.length); });
  const panelOf = (id: string): HTMLElement => {
    const message = screen.getByLabelText(`Message ${id}`);
    const found = screen.getAllByTestId("chat-panel").find((panel) => panel.contains(message));
    if (found === undefined) throw new Error(`no panel holds ${id}`);
    return found;
  };
  return { onPlace, panelOf };
};

describe("chat panels next to each other", () => {
  beforeEach(() => {
    vi.stubGlobal("fetch", vi.fn(() => Promise.resolve(new Response(JSON.stringify({ sessions: [] }), { headers: { "content-type": "application/json" } }))));
  });
  afterEach(() => {
    window.innerWidth = WIDE;
    vi.unstubAllGlobals();
  });

  it("keeps what is written in one while another is put away", async () => {
    const { panelOf } = await renderPanels(["a", "b"]);
    await userEvent.type(screen.getByLabelText("Message a"), "for a");
    await userEvent.click(within(panelOf("b")).getByRole("button", { name: /^Collapse/ }));
    expect(screen.queryByLabelText("Message b")).toBeNull();
    expect(screen.getByLabelText("Message a")).toHaveValue("for a");
  });

  it("answers an agent from the one in front", async () => {
    await renderPanels(["a", "b"]);
    await userEvent.click(screen.getByLabelText("Message a"));
    await userEvent.click(screen.getByRole("button", { name: /^Ask/ }));
    expect(await screen.findByRole("button", { name: /"a"/ })).toBeInTheDocument();
  });

  it("gives each its own place when it is dragged by its bar", async () => {
    const { onPlace, panelOf } = await renderPanels(["a", "b"]);
    const bar = within(panelOf("b")).getByRole("banner");
    const before = parseFloat(panelOf("a").style.left);
    const left = parseFloat(panelOf("b").style.left);
    fireEvent.pointerDown(bar, { clientX: 100, clientY: 100, pointerId: 1 });
    fireEvent.pointerUp(bar, { clientX: 60, clientY: 100, pointerId: 1 });
    expect(onPlace).toHaveBeenCalledWith(2, expect.objectContaining({ inline: "start" }));
    expect(parseFloat(panelOf("b").style.left)).toBe(left - 40);
    expect(parseFloat(panelOf("a").style.left)).toBe(before);
  });

  it("shows one at a time in a narrow window, and the others by their names", async () => {
    window.innerWidth = 500;
    const { panelOf } = await renderPanels(["a", "b"]);
    await userEvent.type(screen.getByLabelText("Message b"), "for b");
    expect(panelOf("a")).not.toBeVisible();
    const names = within(panelOf("b")).getByRole("group", { name: "Open chats" });
    await userEvent.click(within(names).getAllByRole("button", { pressed: false })[0] ?? names);
    expect(panelOf("a")).toBeVisible();
    expect(panelOf("b")).not.toBeVisible();
    expect(screen.getByLabelText("Message b")).toHaveValue("for b");
  });
});
