import { sendJson } from "@shared/api/client";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { stubFetch } from "../../test/fetch-stub";
import { renderWithProviders } from "../../test/render";
import { UnsignedNotice } from "./UnsignedNotice";

it("says why an act was saved without a signature, until the person closes it", async () => {
  let answer: Readonly<Record<string, string>> = { decision: "saved" };
  stubFetch(() => Response.json(answer));
  renderWithProviders(<UnsignedNotice />);
  await sendJson("/api/any", "POST", {});
  expect(screen.queryByTestId("unsigned-notice")).toBeNull();
  answer = { ...answer, warning: "the key is locked" };
  await sendJson("/api/any", "POST", {});
  expect(await screen.findByTestId("unsigned-notice")).toHaveTextContent("the key is locked");
  await userEvent.click(screen.getByRole("button", { name: "Close" }));
  expect(screen.queryByTestId("unsigned-notice")).toBeNull();
});
