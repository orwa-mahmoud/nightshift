import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { PERSON_CLICK_HEADER } from "@contracts/delegation";
import { type PersonPatch, type PersonSetting, SETTINGS_PATHS } from "@contracts/settings";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { PersonSection } from "./PersonSection";

const SIGNING_OFF: PersonSetting["signing"] = { on: false, decisions: false, plans: false, starts: false, reviews: false, fingerprint: null };

let person: PersonSetting;
let sent: unknown[];
let refuse: boolean;
/** Whether the last change came as the person's own click. */
let clicked: boolean;

const nameBox = () => screen.findByRole("textbox", { name: "Your name" });
const computerBox = () => screen.findByRole("textbox", { name: "Your computer's name" });

describe("the person's own names", () => {
  beforeEach(() => {
    person = { name: "", computer: "", gitName: "ada-git", signing: SIGNING_OFF };
    sent = [];
    refuse = false;
    clicked = false;
    stubFetch(({ url, method, body, headers }) => {
      if (url !== SETTINGS_PATHS.person) return new Response(null, { status: HTTP_STATUS.notFound });
      if (method === "PUT") {
        sent.push(body);
        clicked = headers.get(PERSON_CLICK_HEADER) === "1";
        if (refuse) return Response.json({ error: ERROR_CODES.invalidSettings }, { status: HTTP_STATUS.badRequest });
        const patch = body as PersonPatch;
        const turnedOn = patch.signing?.on === true ? { decisions: true, plans: true, starts: true, reviews: true, fingerprint: "SHA256:AbCd", keyMade: true } : {};
        person = { ...person, ...patch, signing: { ...person.signing, ...turnedOn, ...patch.signing } };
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
    expect(person).toEqual({ name: "", computer: "laptop", gitName: "ada-git", signing: SIGNING_OFF });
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

  it("turns signing on with every kind of act, shows the key's code, and leaves one kind out", async () => {
    renderWithProviders(<PersonSection />);
    const sign = await screen.findByRole("switch", { name: "Sign what I do" });
    expect(screen.queryByTestId("signing-choices")).toBeNull();
    await userEvent.click(sign);
    expect(await screen.findByText("SHA256:AbCd")).toBeInTheDocument();
    expect(sent).toEqual([{ signing: { on: true } }]);
    expect(clicked).toBe(true);
    await userEvent.click(screen.getByRole("checkbox", { name: "Starts of a shift" }));
    await waitFor(() => { expect(screen.getByRole("checkbox", { name: "Starts of a shift" })).not.toBeChecked(); });
    expect(sent.at(-1)).toEqual({ signing: { starts: false } });
    expect(screen.getByRole("checkbox", { name: "Answers to decisions" })).toBeChecked();
  });

  it("leaves signing off and says why when the key cannot be made", async () => {
    refuse = true;
    renderWithProviders(<PersonSection />);
    await userEvent.click(await screen.findByRole("switch", { name: "Sign what I do" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Enter your name");
    expect(screen.getByRole("switch", { name: "Sign what I do" })).not.toBeChecked();
  });
});
