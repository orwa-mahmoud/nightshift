import { screen } from "@testing-library/react";
import { useState } from "react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { useAgents } from "./use-agents";

const Reader = ({ fresh = false }: Readonly<{ fresh?: boolean }>) => {
  const { agents } = useAgents({ fresh });
  return <p>{agents.map((agent) => agent.host).join(",") || "none"}</p>;
};

/** One reader now, and a second one, as a new picker opening, after the first has its answer. */
const Screen = ({ fresh }: Readonly<{ fresh: boolean }>) => {
  const [second, setSecond] = useState(false);
  return (
    <>
      <Reader />
      <button type="button" onClick={() => { setSecond(true); }}>
        open
      </button>
      {second && <Reader fresh={fresh} />}
    </>
  );
};

const asked = (urls: string[], path: string) => urls.filter((url) => url === path).length;

describe("reading the agents", () => {
  afterEach(() => vi.unstubAllGlobals());

  const start = async (fresh: boolean) => {
    const urls: string[] = [];
    stubFetch(({ url }) => {
      urls.push(url);
      if (url === "/api/agents") return Response.json(overviewOf(["cursor"]));
      return Response.json(agentOf("cursor"));
    });
    renderWithProviders(<Screen fresh={fresh} />);
    await screen.findByText("cursor");
    await userEvent.click(screen.getByRole("button", { name: "open" }));
    await screen.findAllByText("cursor");
    return urls;
  };

  it("lets a new reader use the answer a minute old, without running the agent's CLI again", async () => {
    const urls = await start(false);
    expect(asked(urls, "/api/agents/cursor")).toBe(1);
  });

  it("asks afresh for a screen that wants the agents as they are now", async () => {
    const urls = await start(true);
    await vi.waitFor(() => { expect(asked(urls, "/api/agents/cursor")).toBe(2); });
  });
});
