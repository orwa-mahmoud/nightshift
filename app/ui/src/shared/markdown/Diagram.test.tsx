import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { Blocks } from "./Blocks";
import { parseBlocks } from "./parse";

const fence = (text: string) => parseBlocks(`\`\`\`mermaid\n${text}\n\`\`\``);

it("draws a mermaid block as a picture and opens it at its full size", async () => {
  renderWithProviders(<Blocks blocks={fence("flowchart LR\n  app[Application] --> core[Core]")} />);
  const picture = await screen.findByRole("img", { name: "Diagram" }, { timeout: 10_000 });
  const svg = decodeURIComponent(picture.getAttribute("src") ?? "");
  expect(svg).toContain("Application");
  expect(svg).toMatch(/<svg[^>]* width="[1-9]/);
  await userEvent.click(screen.getByRole("button", { name: "Open the diagram at full size" }));
  expect(await screen.findByRole("dialog")).toBeInTheDocument();
});

it("draws a dashed arrow written with an empty label", async () => {
  renderWithProviders(<Blocks blocks={fence("flowchart LR\n  app[Application] -. .-> core[Core]")} />);
  expect(await screen.findByRole("img", { name: "Diagram" }, { timeout: 10_000 })).toBeInTheDocument();
});

it("shows the text of a diagram that cannot be drawn, and says so", async () => {
  renderWithProviders(<Blocks blocks={fence("flowchart LR\n  app[ -->")} />);
  expect(await screen.findByText("This diagram could not be drawn, so its text is shown.", undefined, { timeout: 10_000 })).toBeInTheDocument();
  expect(screen.getByText(/app\[ -->/)).toBeInTheDocument();
});
