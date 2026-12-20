import { EVENT_TYPES } from "@contracts/events";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createStream, STREAM_CHANNEL, type StreamSource } from "./use-app-events";

/** A source the test fires by hand, as the server's stream would. */
const fakeSource = () => {
  const handlers = new Map<string, ((message: MessageEvent<string>) => void)[]>();
  let closed = false;
  let readyState = 1;
  const source: StreamSource = {
    addEventListener: (type, listener) => { handlers.set(type, [...(handlers.get(type) ?? []), listener]); },
    close: () => { closed = true; },
    get readyState() { return readyState; },
  };
  const fire = (type: string, data = "") => { for (const handler of handlers.get(type) ?? []) handler(new MessageEvent(type, { data })); };
  /** The browser gives up on the stream, as it does when the server refuses it. */
  const fail = () => {
    readyState = 2;
    fire("error");
  };
  return { source, fire, fail, isClosed: () => closed };
};

/** Quick enough for a test, with the same order of things: an answer comes well before the next question. */
const QUICK = { answerMs: 20, everyMs: 60 };
const settle = (ms = 50) => new Promise((resolve) => setTimeout(resolve, ms));

describe("the live stream", () => {
  const leaving: (() => void)[] = [];
  afterEach(() => { for (const leave of leaving.splice(0)) leave(); });

  it("keeps one connection for every tab, and hands it on when the tab that kept it closes", async () => {
    const sources: ReturnType<typeof fakeSource>[] = [];
    const open = () => {
      const made = fakeSource();
      sources.push(made);
      return made.source;
    };
    const [first, second] = [createStream(open, true, QUICK), createStream(open, true, QUICK)];
    const heard: [string, string][] = [];
    const leaveFirst = first.subscribe((event) => heard.push(["first", event.type]));
    await settle();
    leaving.push(second.subscribe((event) => heard.push(["second", event.type])));
    await settle();
    expect(sources).toHaveLength(1);

    const type = EVENT_TYPES.recordsChanged;
    sources[0]?.fire(type, JSON.stringify({ type }));
    await settle();
    expect(heard.toSorted()).toEqual([["first", type], ["second", type]]);

    leaveFirst();
    await vi.waitFor(() => { expect(sources).toHaveLength(2); });
    expect(sources[0]?.isClosed()).toBe(true);
  });

  it("hands the stream to another tab when the one keeping it loses it for good", async () => {
    const sources: ReturnType<typeof fakeSource>[] = [];
    const open = () => {
      const made = fakeSource();
      sources.push(made);
      return made.source;
    };
    const [first, second] = [createStream(open, true, QUICK), createStream(open, true, QUICK)];
    const heard: string[] = [];
    leaving.push(first.subscribe(() => undefined));
    await settle();
    leaving.push(second.subscribe((event) => heard.push(event.type)));
    await settle();
    expect(sources).toHaveLength(1);

    sources[0]?.fail();
    await settle();
    expect(sources[0]?.isClosed()).toBe(true);
    expect(sources).toHaveLength(2);

    const type = EVENT_TYPES.chat;
    sources[1]?.fire(type, JSON.stringify({ type }));
    await settle();
    expect(heard).toEqual([type]);
  });

  it("keeps a stream itself when the tab that kept it falls silent, and reads again what it missed", async () => {
    // A tab the browser put to sleep: it said it keeps the stream, and answers nothing after that.
    const asleep = new BroadcastChannel(STREAM_CHANNEL);
    let awake = true;
    asleep.onmessage = ({ data }: MessageEvent<{ kind: string }>) => { if (awake && data.kind === "who") asleep.postMessage({ kind: "here", from: "0" }); };
    const sources: ReturnType<typeof fakeSource>[] = [];
    const stream = createStream(() => {
      const made = fakeSource();
      sources.push(made);
      return made.source;
    }, true, QUICK);
    let reread = 0;
    leaving.push(stream.reopened(() => { reread += 1; }), stream.subscribe(() => undefined), () => { asleep.close(); });
    await settle(100);
    expect(sources).toHaveLength(0);

    awake = false;
    await settle(150);
    expect(sources).toHaveLength(1);
    sources[0]?.fire("open");
    expect(reread).toBe(1);
  });

  it("leaves one stream when two tabs start at the same moment", async () => {
    const sources: ReturnType<typeof fakeSource>[] = [];
    const open = () => {
      const made = fakeSource();
      sources.push(made);
      return made.source;
    };
    for (const tab of [createStream(open, true, QUICK), createStream(open, true, QUICK)]) leaving.push(tab.subscribe(() => undefined));
    await settle(150);
    expect(sources.filter((source) => !source.isClosed())).toHaveLength(1);
  });
});
