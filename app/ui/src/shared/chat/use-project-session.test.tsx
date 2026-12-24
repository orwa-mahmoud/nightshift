import { SESSION_PURPOSES } from "@contracts/chat";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { useProjectSession } from "./use-project-session";

const Ask = () => {
  const { start, failure } = useProjectSession("p1", SESSION_PURPOSES.plan, "No agent can");
  return <button type="button" onClick={() => { start.mutate("Plan it"); }}>{failure ?? "Start"}</button>;
};

afterEach(() => { vi.unstubAllGlobals(); });

it("waits for an agent that is slow to answer instead of saying that none can start", async () => {
  let answer: (() => void) | undefined;
  const started: unknown[] = [];
  stubFetch(({ url, method, body }) => {
    if (url === "/api/agents") return Response.json(overviewOf(["claude"]));
    if (url === "/api/agents/claude") return new Promise((resolve) => { answer = () => { resolve(Response.json(agentOf("claude"))); }; });
    if (method === "POST" && url === "/api/chat/sessions") {
      started.push(body);
      return Response.json({ id: "s1" });
    }
    return Response.json({ sessions: [] });
  });
  renderWithProviders(<Ask />);
  await waitFor(() => { expect(answer).toBeDefined(); });
  await userEvent.click(screen.getByRole("button", { name: "Start" }));
  expect(started).toEqual([]);
  answer?.();
  await waitFor(() => { expect(started).toEqual([{ host: "claude", purpose: "plan", projectId: "p1" }]); });
  expect(screen.queryByText("No agent can")).toBeNull();
});
