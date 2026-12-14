import { EVENT_TYPES } from "@contracts/events";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createStream, type StreamSource } from "./use-app-events";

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

/** One lock at a time, granted in the order asked, as the browser's Web Locks are. */
const fakeLocks = () => {
  const waiting: { grant: () => void; signal: AbortSignal | undefined }[] = [];
  let held = false;
  const next = () => {
    const turn = waiting.shift();
    if (turn !== undefined) turn.grant();
  };
  return {
    request: (_name: string, options: { signal?: AbortSignal }, callback: () => Promise<void>) =>
      new Promise<void>((resolve, reject) => {
        const grant = () => {
          held = true;
          void callback().then(() => {
            held = false;
            resolve();
            next();
          });
        };
        options.signal?.addEventListener("abort", () => {
          const at = waiting.findIndex((turn) => turn.grant === grant);
          if (at >= 0) {
            waiting.splice(at, 1);
            reject(new DOMException("withdrawn", "AbortError"));
          }
        });
        if (held) waiting.push({ grant, signal: options.signal });
        else grant();
      }),
  };
};

const settle = () => new Promise((resolve) => setTimeout(resolve, 10));

describe("the live stream", () => {
  beforeEach(() => { vi.stubGlobal("navigator", { locks: fakeLocks() }); });
  afterEach(() => { vi.unstubAllGlobals(); });

  it("keeps one connection for every tab, and hands it on when the tab that kept it closes", async () => {
    const sources: ReturnType<typeof fakeSource>[] = [];
    const open = () => {
      const made = fakeSource();
      sources.push(made);
      return made.source;
    };
    const [first, second] = [createStream(open, true), createStream(open, true)];
    const heard: [string, string][] = [];
    const leaveFirst = first.subscribe((event) => heard.push(["first", event.type]));
    second.subscribe((event) => heard.push(["second", event.type]));
    await settle();
    expect(sources).toHaveLength(1);

    const type = EVENT_TYPES.recordsChanged;
    sources[0]?.fire(type, JSON.stringify({ type }));
    await settle();
    expect(heard.toSorted()).toEqual([["first", type], ["second", type]]);

    leaveFirst();
    await settle();
    expect(sources[0]?.isClosed()).toBe(true);
    expect(sources).toHaveLength(2);
  });

  it("hands the stream to another tab when the one keeping it loses it for good", async () => {
    const sources: ReturnType<typeof fakeSource>[] = [];
    const open = () => {
      const made = fakeSource();
      sources.push(made);
      return made.source;
    };
    const [first, second] = [createStream(open, true), createStream(open, true)];
    const heard: string[] = [];
    first.subscribe(() => undefined);
    second.subscribe((event) => heard.push(event.type));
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
});
