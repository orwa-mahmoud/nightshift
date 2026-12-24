import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ASSISTANT, ChatPanelProvider, useChatPanel } from "./panel";

describe("the panel, when a conversation begins after a wait", () => {
  const panel = () => {
    const { result } = renderHook(() => useChatPanel(), { wrapper: ChatPanelProvider });
    act(() => { result.current.open({ ...ASSISTANT }); });
    return { now: () => result.current, begun: result.current.target.key };
  };

  it("holds it for the next opening, when the person closed the panel meanwhile", () => {
    const { now, begun } = panel();
    act(() => { now().close(); });
    act(() => { now().show(begun, "s1"); });
    expect([now().opened, now().target.sessionId]).toEqual([false, "s1"]);
  });

  it("stays with the conversation the person opened meanwhile", () => {
    const { now, begun } = panel();
    act(() => { now().open({ sessionId: "other" }); });
    act(() => { now().show(begun, "s1"); });
    expect(now().target.sessionId).toBe("other");
  });
});
