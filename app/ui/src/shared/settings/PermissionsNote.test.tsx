import type { PermissionsResponse } from "@contracts/plans";
import { cleanup, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { PermissionsNote } from "./PermissionsNote";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

it("asks for what is about to be chosen, and says who allows and who denies", async () => {
  const asked: string[] = [];
  const answer: PermissionsResponse = {
    profile: "Night",
    permissions: [
      { category: "sudo", allowed: false, by: "project", profile: null },
      { category: "containers", allowed: true, by: "profile", profile: "Night" },
      { category: "daemons", allowed: false, by: "project", profile: null },
    ],
  };
  stubFetch(({ url }) => {
    asked.push(url);
    return Response.json(answer);
  });
  renderWithProviders(<PermissionsNote projectId="p1" place={{ kind: "plan", planKey: "the import" }} asked={{ settings: "mina" }} />);
  const note = await screen.findByTestId("permissions-note");
  expect(note).toHaveTextContent("The profile Night allows: Containers");
  expect(note).toHaveTextContent("The project does not allow: Administrator commands (sudo), Background services");
  const query = new URL(asked[0] ?? "", "http://app").searchParams;
  expect([query.get("plan"), query.get("settings"), query.get("profile")]).toEqual(["the import", "mina", null]);
});
