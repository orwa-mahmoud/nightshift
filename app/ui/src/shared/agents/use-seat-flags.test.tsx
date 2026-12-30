import { screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ModelFlag } from "./ModelFlag";

const SEATS = [{ host: "claude", model: "opus-new" }, { host: "claude", model: "opus-new", effort: "high" }];

/** An app whose kept list has only the old model, and an agent that lists `now` when it is asked again. */
const open = async (now: string) => {
  const asked: string[] = [];
  let models = "opus-old";
  stubFetch(({ url }) => {
    if (url === "/api/agents") return Response.json(overviewOf(["claude"]));
    if (url.endsWith("/confirm-model")) {
      asked.push(url);
      models = now;
    }
    return Response.json(agentOf("claude", [models]));
  });
  renderWithProviders(<>{SEATS.map((seat) => <ModelFlag key={seat.effort ?? ""} seat={seat} />)}</>);
  await waitFor(() => { expect(asked).toHaveLength(1); });
  return asked;
};

afterEach(() => vi.unstubAllGlobals());

it("says nothing of a model its agent lists once it is asked again", async () => {
  await open("opus-new");
  await new Promise((done) => { setTimeout(done, 50); });
  expect(screen.queryByTestId("model-flag")).toBeNull();
});

it("says that a model is gone once the agent, asked again once, still does not list it", async () => {
  const asked = await open("opus-old");
  expect(await screen.findAllByTestId("model-flag")).toHaveLength(SEATS.length);
  expect(asked).toHaveLength(1);
});
