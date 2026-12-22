import { i18n } from "@core/i18n";
import { NAMESPACES } from "@core/constants";
import { act, screen } from "@testing-library/react";
import { useTranslation } from "react-i18next";
import { afterEach, describe, expect, it } from "vitest";
import { stubFetch } from "../../test/fetch-stub";
import { renderWithProviders } from "../../test/render";
import { Preferences } from "./Preferences";

const drawn: string[] = [];
const Page = () => {
  const { t } = useTranslation(NAMESPACES.common);
  drawn.push(`${document.documentElement.dir} ${t("nav.projects")}`);
  return <p>{t("nav.projects")}</p>;
};

describe("the person's preferences", () => {
  afterEach(async () => {
    drawn.length = 0;
    document.documentElement.dir = "ltr";
    document.documentElement.lang = "en";
    await act(() => i18n.changeLanguage("en"));
  });

  it("draws the first page in the chosen language and direction, never in another one first", async () => {
    stubFetch(() => Response.json({ settings: { language: "ar", theme: "light" } }));
    renderWithProviders(<Preferences><Page /></Preferences>);
    expect(await screen.findByText("المشاريع")).toBeInTheDocument();
    expect(new Set(drawn)).toEqual(new Set(["rtl المشاريع"]));
  });

  it("draws the page when the settings cannot be read", async () => {
    stubFetch(() => { throw new TypeError("Failed to fetch"); });
    renderWithProviders(<Preferences><Page /></Preferences>);
    expect(await screen.findByText("Projects")).toBeInTheDocument();
  });

  it("draws the page when the settings never answer", async () => {
    stubFetch(() => new Promise<Response>(() => undefined));
    renderWithProviders(<Preferences><Page /></Preferences>);
    expect(await screen.findByText("Projects", {}, { timeout: 4000 })).toBeInTheDocument();
  });
});
