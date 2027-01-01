import { ALERT_PATHS, type ControlAlert, DEFAULT_ALERTS } from "@contracts/alerts";
import { SETTINGS_PATHS } from "@contracts/settings";
import { QUERY_KEYS } from "@core/constants";
import { type QueryClient, useQueryClient } from "@tanstack/react-query";
import { act } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { stubFetch } from "../../../../test/fetch-stub";
import { renderWithProviders } from "../../../../test/render";
import { AlertNotices } from "./AlertNotices";

const alert = (warned: number): ControlAlert => ({ kind: "largeConversation", level: warned > 0 ? "warning" : "notice", bytes: 2_000_000_000, count: 3, warned, agents: ["claude"], after: null, processes: [] });

afterEach(() => vi.unstubAllGlobals());

it("tells of a warning that came since the last look, and of none that stood before", async () => {
  const told: string[] = [];
  const Shown = Object.assign(vi.fn(function (_title: string, { tag }: NotificationOptions) { told.push(tag ?? ""); }), { permission: "granted" });
  vi.stubGlobal("Notification", Shown);
  vi.spyOn(document, "hasFocus").mockReturnValue(false);
  let warned = 1;
  let looks = 0;
  stubFetch(({ url }) => {
    if (url.endsWith(SETTINGS_PATHS.settings)) return Response.json({ settings: { alerts: { ...DEFAULT_ALERTS, notify: true } }, hasOwnBackground: false });
    if (url.endsWith(ALERT_PATHS.now)) {
      looks += 1;
      return Response.json({ alerts: [alert(warned)], aside: 0, at: looks });
    }
    return Response.json({ hosts: [] });
  });
  const client: { current: QueryClient | null } = { current: null };
  const Held = () => {
    client.current = useQueryClient();
    return <AlertNotices />;
  };
  renderWithProviders(<Held />);
  /** One more look, drawn before it goes on: the cache hands its answer to the page a tick later. */
  const look = () => act(async () => {
    await client.current?.invalidateQueries({ queryKey: QUERY_KEYS.alerts });
    await new Promise((drawn) => { setTimeout(drawn); });
  });
  await vi.waitFor(() => { expect(looks).toBe(1); });
  await look();
  expect(told).toEqual([]);
  warned = 2;
  await look();
  expect(told).toEqual(["largeConversation"]);
  await look();
  expect(told).toHaveLength(1);
});
