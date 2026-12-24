import "@mantine/core/styles.css";
import "@core/global.css";
import "@core/i18n-types";
import { SHIFT_STATES } from "@contracts/shifts";
import { DEFAULT_APPEARANCE } from "@contracts/settings";
import { i18n } from "@core/i18n";
import { themeWith } from "@core/theme";
import { crowdOf, pastOf, TOLD_CHARACTERS, TOLD_ITEMS, TOLD_TIMELINE, toldAt } from "@features/shifts/floor/activity.fixture";
import { FloorPage } from "@features/shifts/floor/FloorPage";
import { DirectionProvider, MantineProvider } from "@mantine/core";
import { ActionCatalog } from "@shared/catalog/catalog";
import { CatalogProvider } from "@shared/catalog/context";
import { ChatPanelProvider } from "@shared/chat/panel";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { Suspense } from "react";
import { createRoot } from "react-dom/client";
import { I18nextProvider } from "react-i18next";
import { createMemoryRouter, RouterProvider } from "react-router";

/**
 * The Floor page on the fixture whose records say everything its scenes can show, with no server. From
 * `app/`, run `npx vite --port <port>` and open `/test/floor-preview.html`. In the address: `scheme=dark`,
 * `lang=ar`, `moments=only` for the timeline without those records, and `live=20:36` to follow the shift
 * as if that minute of it were now. `agents=8&allowances=4` shows that many of each instead, and
 * `past=1500` puts so many rounds of earlier work before them.
 */
const asked = new URLSearchParams(window.location.search);
const live = asked.get("live");
const later = live === null ? 0 : Date.now() - toldAt(live);
const [agents, allowances] = [asked.get("agents"), asked.get("allowances")];
const told = agents === null ? TOLD_TIMELINE : crowdOf(Number(agents), Number(allowances ?? 1));
const past = pastOf(Number(asked.get("past") ?? 0));
const timeline = { ...told, events: [...past.events, ...told.events], records: [...past.records, ...told.records] };
const isPast = ({ at }: { readonly at: string }): boolean => live === null || Date.parse(at) <= toldAt(live);
const moved = <T extends { readonly at: string }>(moments: readonly T[]): readonly T[] => moments.filter(isPast).map((moment) => ({ ...moment, at: new Date(Date.parse(moment.at) + later).toISOString() }));
const records = moved(timeline.records).map((record) =>
  record.kind === "allowance" && record.reading.resetsAt !== null ? { ...record, reading: { ...record.reading, resetsAt: new Date(Date.parse(record.reading.resetsAt) + later).toISOString() } } : record);

const shift = {
  id: TOLD_TIMELINE.shiftId, place: "active", archive: null, filedOn: null, role: "coordinator", number: null, parentId: null, itemId: null, state: live === null ? SHIFT_STATES.ended : SHIFT_STATES.armed, title: "Choose a layout",
  open: 3, ticked: 0, stopped: 0, closed: 0, openItemId: null, tokens: { input: 0, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 }, models: [{ host: "claude", model: "claude-opus-5-5" }], time: { workingSeconds: 0, pausedSeconds: 0 },
  items: TOLD_ITEMS, receipts: [], evidence: [], snags: null, messages: null, shiftLog: null, agents: [], checks: [], checking: null, review: { findings: [], first: [], recordedOrder: false }, reviews: [], competitions: [], waitingChanges: [],
};
const answers: readonly (readonly [string, unknown])[] = [
  ["/timeline", { ...timeline, events: moved(timeline.events), seats: timeline.seats.map((seat) => ({ ...seat, from: seat.from + later / 1000 })), records: asked.get("moments") === "only" ? [] : records }],
  ["/characters", { characters: TOLD_CHARACTERS, person: null, projects: {} }],
  ["/decisions", { decisions: [] }],
  ["/labels", { priorities: [], tags: [] }],
  ["/commands", { groups: [], discrepancies: [] }],
  ["/projects", { listPath: "", projects: [{ id: TOLD_TIMELINE.projectId, name: "harbor", path: "/work/harbor", state: "ready" }] }],
];

window.fetch = (input) => {
  const { pathname } = new URL(input instanceof Request ? input.url : input, window.location.href);
  const body = answers.find(([path]) => pathname.endsWith(path))?.[1] ?? shift;
  return Promise.resolve(new Response(JSON.stringify(body), { status: 200, headers: { "content-type": "application/json" } }));
};

const root = document.getElementById("root");
if (root === null) throw new Error("the page has no #root element to draw the Floor into");
const language = asked.get("lang") ?? "en";
await i18n.changeLanguage(language);
document.documentElement.dir = i18n.dir(language);

const router = createMemoryRouter([{ path: "/projects/:projectId/shifts/:shiftId/floor", element: <FloorPage /> }], { initialEntries: [`/projects/${TOLD_TIMELINE.projectId}/shifts/${TOLD_TIMELINE.shiftId}/floor`] });
createRoot(root).render(
  <I18nextProvider i18n={i18n}>
    <MantineProvider theme={themeWith(DEFAULT_APPEARANCE, i18n.t("actions.close"))} forceColorScheme={asked.get("scheme") === "dark" ? "dark" : "light"}>
      <DirectionProvider>
        <QueryClientProvider client={new QueryClient()}>
          <CatalogProvider catalog={new ActionCatalog()}>
            <ChatPanelProvider>
              <Suspense fallback={null}>
                <RouterProvider router={router} />
              </Suspense>
            </ChatPanelProvider>
          </CatalogProvider>
        </QueryClientProvider>
      </DirectionProvider>
    </MantineProvider>
  </I18nextProvider>,
);
