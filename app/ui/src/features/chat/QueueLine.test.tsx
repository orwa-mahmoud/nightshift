import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import type { ChatAttachment, MessageQueue, QueueChange } from "@contracts/chat";
import { leftToRight } from "@core/direction";
import { ActionCatalog } from "@shared/catalog/catalog";
import { clickCall } from "@shared/catalog/context";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { QueueLine, useQueueActions } from "./QueueLine";

const waiting = (id: string, text: string, state: MessageQueue["messages"][number]["state"] = "waiting", attachments: readonly ChatAttachment[] = []) => ({ id, text, state, attachments });
const carried = (id: string, name: string, present: boolean): ChatAttachment => ({
  id,
  kind: "upload",
  name,
  mediaType: "image/png",
  bytes: 1024,
  path: `/conversations/s1/${id}`,
  record: null,
  present,
  delivery: present ? "image" : null,
  refusal: present ? null : { code: "missing", limit: null },
});
const QUEUE: MessageQueue = { revision: 4, mode: "each", messages: [waiting("m1", "two"), waiting("m2", "three"), waiting("m3", "four")] };

const WithActions = ({ queue }: Readonly<{ queue: MessageQueue }>) => {
  useQueueActions("s1", queue);
  return <QueueLine sessionId="s1" queue={queue} />;
};

describe("the messages waiting while the agent works", () => {
  afterEach(() => vi.unstubAllGlobals());

  /** Records each change sent and answers it with `went` or a refusal. */
  const serve = (answer: (change: QueueChange) => Response = () => Response.json({ queue: QUEUE, went: null })) => {
    const changes: QueueChange[] = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST" && url === "/api/chat/sessions/s1/queue") {
        changes.push(body as QueueChange);
        return answer(body as QueueChange);
      }
      return Response.json({});
    });
    return changes;
  };

  it("shows nothing while the line is empty", async () => {
    serve();
    renderWithProviders(<QueueLine sessionId="s1" queue={{ revision: 0, mode: "each", messages: [] }} />);
    await waitFor(() => { expect(screen.queryByTestId("queue-line")).toBeNull(); });
  });

  it("edits in place, moves, removes and sends now, each from the line as this window last read it", async () => {
    const changes = serve();
    renderWithProviders(<QueueLine sessionId="s1" queue={QUEUE} />);
    const rows = await screen.findAllByTestId("queued-message");
    expect(rows.map((row) => row.textContent)).toEqual(["two", "three", "four"]);
    expect(screen.getByRole("group", { name: "3 messages waiting" })).toBeInTheDocument();
    const second = within(rows[1] ?? document.body);

    fireEvent.click(second.getByRole("button", { name: "Edit" }));
    fireEvent.change(second.getByRole("textbox", { name: "Edit the waiting message" }), { target: { value: "three, edited" } });
    fireEvent.click(second.getByRole("button", { name: "Save" }));
    // The line comes back once the edit is kept.
    fireEvent.click(await second.findByRole("button", { name: "Move up" }));
    fireEvent.click(second.getByRole("button", { name: "Send now" }));
    fireEvent.click(second.getByRole("button", { name: "Remove" }));
    await waitFor(() => { expect(changes).toHaveLength(4); });
    expect(changes).toEqual([
      { op: "edit", id: "m2", text: "three, edited", revision: 4 },
      { op: "move", id: "m2", to: 0, revision: 4 },
      { op: "send-now", id: "m2", revision: 4 },
      { op: "remove", id: "m2", revision: 4 },
    ]);
    // The ends of the line cannot move past them.
    expect(within(rows[0] ?? document.body).getByRole("button", { name: "Move up" })).toBeDisabled();
    expect(within(rows[2] ?? document.body).getByRole("button", { name: "Move down" })).toBeDisabled();
  });

  it("keeps the edited words in their field when the edit is refused", async () => {
    serve(() => Response.json({ error: ERROR_CODES.lineChanged, queue: QUEUE }, { status: HTTP_STATUS.conflict }));
    renderWithProviders(<QueueLine sessionId="s1" queue={QUEUE} />);
    const first = within((await screen.findAllByTestId("queued-message"))[0] ?? document.body);
    fireEvent.click(first.getByRole("button", { name: "Edit" }));
    fireEvent.change(first.getByRole("textbox", { name: "Edit the waiting message" }), { target: { value: "two, and why" } });
    fireEvent.click(first.getByRole("button", { name: "Save" }));
    expect(await screen.findByTestId("queue-error")).toHaveTextContent("The line changed in another window.");
    expect(first.getByRole("textbox", { name: "Edit the waiting message" })).toHaveValue("two, and why");
  });

  it("clears all only after a confirmation, and sends all together by choice", async () => {
    const changes = serve();
    renderWithProviders(<QueueLine sessionId="s1" queue={QUEUE} />);
    fireEvent.click(await screen.findByRole("button", { name: "Clear all" }));
    expect(changes).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    fireEvent.click(screen.getByRole("button", { name: "Clear all" }));
    fireEvent.click(screen.getByRole("button", { name: "Remove all 3 messages" }));
    fireEvent.click(screen.getByRole("radio", { name: "All together" }));
    await waitFor(() => { expect(changes).toHaveLength(2); });
    expect(changes).toEqual([{ op: "clear", revision: 4 }, { op: "mode", mode: "together", revision: 4 }]);
  });

  it("says when a message asked to go now goes next, and when another window changed the line first", async () => {
    let refuse = false;
    serve(() => (refuse ? Response.json({ error: ERROR_CODES.lineChanged, queue: QUEUE }, { status: HTTP_STATUS.conflict }) : Response.json({ queue: QUEUE, went: "next" })));
    renderWithProviders(<QueueLine sessionId="s1" queue={QUEUE} />);
    const first = within((await screen.findAllByTestId("queued-message"))[0] ?? document.body);
    fireEvent.click(first.getByRole("button", { name: "Send now" }));
    expect(await screen.findByTestId("queue-next")).toHaveTextContent("cannot be redirected in the middle of a turn");
    refuse = true;
    fireEvent.click(first.getByRole("button", { name: "Remove" }));
    expect(await screen.findByTestId("queue-error")).toHaveTextContent("The line changed in another window.");
  });

  it("holds a message it cannot vouch for until the person says what happened to it", async () => {
    const changes = serve();
    renderWithProviders(<QueueLine sessionId="s1" queue={{ ...QUEUE, messages: [waiting("m1", "left, then silence", "uncertain"), waiting("m2", "three")] }} />);
    const unsure = within((await screen.findAllByTestId("queued-message"))[0] ?? document.body);
    expect(unsure.getByTestId("queued-uncertain")).toHaveTextContent("cannot tell whether the agent received it");
    // It is neither edited nor sent from the row itself: only settled.
    expect(unsure.queryByRole("button", { name: "Send now" })).toBeNull();
    fireEvent.click(unsure.getByRole("button", { name: "Send it again" }));
    fireEvent.click(unsure.getByRole("button", { name: "It arrived" }));
    await waitFor(() => { expect(changes).toHaveLength(2); });
    expect(changes).toEqual([
      { op: "settle", id: "m1", again: true, revision: 4 },
      { op: "settle", id: "m1", again: false, revision: 4 },
    ]);
  });

  it("names the file a held message is missing, and takes it off or tries again", async () => {
    const changes = serve();
    const held = waiting("m1", "compare these", "held", [carried("a1", "before.png", true), carried("a2", "after.png", false)]);
    renderWithProviders(<QueueLine sessionId="s1" queue={{ ...QUEUE, messages: [held, waiting("m2", "three")] }} />);
    const row = within((await screen.findAllByTestId("queued-message"))[0] ?? document.body);
    expect(row.getByTestId("queued-held")).toHaveTextContent("after.png");
    expect(row.getAllByTestId("attachment").map((chip) => chip.getAttribute("data-problem"))).toEqual(["false", "true"]);
    fireEvent.click(row.getByRole("button", { name: `Take ${leftToRight("after.png")} off` }));
    fireEvent.click(row.getByRole("button", { name: "Try again" }));
    await waitFor(() => { expect(changes).toHaveLength(2); });
    expect(changes).toEqual([
      { op: "edit", id: "m1", text: "compare these", attachments: ["a1"], revision: 4 },
      { op: "settle", id: "m1", again: true, revision: 4 },
    ]);
    // It still can be edited or removed, but not sent ahead of its turn.
    expect(row.getByRole("button", { name: "Remove" })).toBeInTheDocument();
    expect(row.queryByRole("button", { name: "Send now" })).toBeNull();
  });

  it("offers the line to an agent through the catalog", async () => {
    const changes = serve();
    const catalog = new ActionCatalog();
    renderWithProviders(<WithActions queue={QUEUE} />, { catalog });
    await screen.findByTestId("queue-line");
    const keys = catalog.list().map((entry) => entry.key).filter((key) => key.startsWith("chat.queue."));
    expect(keys.sort()).toEqual(["chat.queue.add", "chat.queue.clear", "chat.queue.edit", "chat.queue.list", "chat.queue.mode", "chat.queue.remove", "chat.queue.reorder", "chat.queue.sendNow"]);
    await catalog.execute(clickCall("chat.queue.reorder", { id: "m3", to: 0 }));
    await catalog.execute(clickCall("chat.queue.add", { text: "five" }));
    await catalog.execute(clickCall("chat.queue.mode", { mode: "together" }));
    await waitFor(() => { expect(changes).toHaveLength(3); });
    expect(changes).toEqual([{ op: "move", id: "m3", to: 0, revision: 4 }, { op: "add", text: "five" }, { op: "mode", mode: "together", revision: 4 }]);
  });
});
