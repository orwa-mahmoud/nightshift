import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { type PersonSetting, SETTINGS_PATHS } from "@contracts/settings";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { PersonSection } from "./PersonSection";

let person: PersonSetting;
let sent: unknown[];
let refuse: boolean;

const nameBox = () => screen.findByRole("textbox", { name: "Your name" });
const computerBox = () => screen.findByRole("textbox", { name: "Your computer's name" });

describe("the person's own names", () => {
  beforeEach(() => {
    person = { name: "", computer: "", gitName: "ada-git" };
    sent = [];
    refuse = false;
    stubFetch(({ url, method, body }) => {
      if (url !== SETTINGS_PATHS.person) return new Response(null, { status: HTTP_STATUS.notFound });
      if (method === "PUT") {
        sent.push(body);
        if (refuse) return Response.json({ error: ERROR_CODES.invalidSettings }, { status: HTTP_STATUS.badRequest });
        person = { ...person, ...(body as Partial<PersonSetting>) };
      }
      return Response.json(person);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("shows the Git name used while none is set, saves each name on its own, and takes one off", async () => {
    renderWithProviders(<PersonSection />);
    expect(await nameBox()).toHaveAttribute("placeholder", "ada-git");
    await userEvent.type(await nameBox(), "Ada  Lovelace{Enter}");
    await waitFor(() => { expect(sent).toEqual([{ name: "Ada Lovelace" }]); });
    await userEvent.type(await computerBox(), "laptop");
    await userEvent.tab();
    await waitFor(() => { expect(sent.at(-1)).toEqual({ computer: "laptop" }); });
    await userEvent.clear(await nameBox());
    await userEvent.tab();
    await waitFor(() => { expect(sent.at(-1)).toEqual({ name: "" }); });
    expect(await nameBox()).toHaveAttribute("placeholder", "ada-git");
    expect(person).toEqual({ name: "", computer: "laptop", gitName: "ada-git" });
  });

  it("keeps a name the records cannot hold in its box with the reason, until it is put right", async () => {
    refuse = true;
    renderWithProviders(<PersonSection />);
    await userEvent.type(await nameBox(), "Ada · laptop{Enter}");
    await waitFor(async () => { expect(await nameBox()).toBeInvalid(); });
    expect(await nameBox()).toHaveValue("Ada · laptop");
    refuse = false;
    await userEvent.clear(await nameBox());
    await userEvent.type(await nameBox(), "Ada{Enter}");
    await waitFor(async () => { expect(await nameBox()).toBeValid(); });
    expect(person.name).toBe("Ada");
  });
});
