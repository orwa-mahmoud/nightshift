import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { CHAT_PATHS } from "@contracts/chat";
import { ActionCatalog } from "@shared/catalog/catalog";
import { act } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../test/fetch-stub";
import { renderWithProviders } from "../../test/render";
import { CatalogBridge } from "./CatalogBridge";

const reopened: (() => void)[] = [];
vi.mock("@shared/api/use-app-events", () => ({ useAppEvents: () => undefined, useAppStreamOpened: (listener: () => void) => { reopened.push(listener); } }));

/** Longer than the page waits before it reports. */
const REPORTED_MS = 1000;

describe("the screen agents act in", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    localStorage.clear();
    reopened.length = 0;
  });

  /** Shows the page, and answers its catalog with how often it reported since last asked. */
  const show = async () => {
    let reports = 0;
    stubFetch(({ url, method }) => {
      if (url === CHAT_PATHS.catalogEntries && method === "PUT") reports += 1;
      return new Response(null, { status: 204 });
    });
    const catalog = new ActionCatalog();
    renderWithProviders(<CatalogBridge />, { catalog });
    const sent = async () => {
      await act(() => vi.advanceTimersByTimeAsync(REPORTED_MS));
      const since = reports;
      reports = 0;
      return since;
    };
    const change = () => { act(() => { catalog.register({ descriptor: { key: "plan.start", kind: ACTION_KINDS.write, description: "Start it.", arguments: NO_ARGUMENTS }, run: () => Promise.resolve() }); }); };
    expect(await sent()).toBe(1);
    return { sent, change };
  };

  /** What another tab leaves in the storage they share, and what this one hears of it. */
  const otherTab = (is: string | null) => {
    const key = localStorage.key(0) ?? "";
    if (is === null) localStorage.removeItem(key);
    else localStorage.setItem(key, is);
    act(() => { window.dispatchEvent(new StorageEvent("storage", { key, newValue: is })); });
  };

  it("offers its actions again to an app that started again, with nobody at the computer", async () => {
    const { sent } = await show();
    act(() => { reopened.at(-1)?.(); });
    expect(await sent()).toBe(1);
  });

  it("stays the tab the person was in last while another one changes, and follows them back", async () => {
    const { sent, change } = await show();
    otherTab("another tab");
    change();
    expect(await sent()).toBe(0);
    act(() => { window.dispatchEvent(new Event("focus")); });
    expect(await sent()).toBe(1);
  });

  it("takes the place of the tab the agents acted in once that one is closed", async () => {
    const { sent } = await show();
    otherTab("another tab");
    expect(await sent()).toBe(0);
    otherTab(null);
    expect(await sent()).toBe(1);
  });
});
