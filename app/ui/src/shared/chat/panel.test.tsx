import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ASSISTANT, ChatPanelProvider, useChatPanel } from "./panel";

const panels = () => {
  const { result, unmount } = renderHook(() => useChatPanel(), { wrapper: ChatPanelProvider });
  return {
    now: () => result.current,
    open: (sessionId: string) => { act(() => { result.current.open({ sessionId }); }); },
    keyOf: (sessionId: string | null) => result.current.chats.find((chat) => chat.sessionId === sessionId)?.key ?? "",
    showing: () => (result.current.opened ? result.current.chats.map((chat) => chat.sessionId) : []),
    unmount,
  };
};

describe("the panel, when a conversation begins after a wait", () => {
  const begun = () => {
    const all = panels();
    act(() => { all.now().open({ ...ASSISTANT }); });
    return { ...all, key: all.keyOf(null) };
  };

  it("holds it for the next opening, when the person put the panel away meanwhile", () => {
    const { now, key, showing } = begun();
    act(() => { now().collapse(key); });
    act(() => { now().show(key, "s1"); });
    expect(showing()).toEqual([]);
    act(() => { now().toggle(); });
    expect(showing()).toEqual(["s1"]);
  });

  it("begins in its own panel, beside the one the person opened meanwhile", () => {
    const { now, key, open, showing } = begun();
    open("other");
    act(() => { now().show(key, "s1"); });
    expect(showing()).toEqual(["s1", "other"]);
  });
});

describe("several conversations open at once", () => {
  it("opens each beside the others, and one already open only comes to the front", () => {
    const { open, showing } = panels();
    open("a");
    open("b");
    open("a");
    expect(showing()).toEqual(["b", "a"]);
  });

  it("puts one away and leaves the others where they stand", () => {
    const { now, open, keyOf, showing } = panels();
    open("a");
    open("b");
    open("c");
    act(() => { now().collapse(keyOf("a")); });
    expect(showing()).toEqual(["b", "c"]);
    expect(now().chats.map((chat) => chat.slot)).toEqual([1, 2]);
    open("d");
    expect(now().chats.find((chat) => chat.sessionId === "d")?.slot).toBe(0);
  });

  it("puts all away and brings them back with the assistant's button", () => {
    const { now, open, showing } = panels();
    open("a");
    open("b");
    act(() => { now().toggle(); });
    expect(showing()).toEqual([]);
    act(() => { now().toggle(); });
    expect(showing()).toEqual(["a", "b"]);
  });

  it("makes room by putting away the one left alone the longest", () => {
    // The window of the tests, 1024 wide, has room for three.
    const { open, showing } = panels();
    ["a", "b", "c", "a", "d"].forEach(open);
    expect(showing()).toEqual(["c", "a", "d"]);
  });

  it("has them open again after the page is loaded again", () => {
    const { open, unmount } = panels();
    open("a");
    open("b");
    unmount();
    expect(panels().showing()).toEqual(["a", "b"]);
  });

  it("closes the panel of a conversation that was deleted", () => {
    const { now, open, showing } = panels();
    open("a");
    open("b");
    act(() => { now().drop("b"); });
    expect(showing()).toEqual(["a"]);
  });
});
