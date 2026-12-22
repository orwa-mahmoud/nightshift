import { Select } from "@mantine/core";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";

describe("a list that can be searched", () => {
  it("looks for what is typed in place of the choice it shows", async () => {
    const onChange = vi.fn();
    renderWithProviders(<Select label="Agent" searchable defaultValue="first" data={[{ value: "first", label: "The first one" }, { value: "codex", label: "Codex" }]} onChange={onChange} />);
    await userEvent.click(screen.getByRole("combobox", { name: "Agent" }));
    await userEvent.keyboard("Codex");
    await userEvent.click(await screen.findByRole("option", { name: "Codex" }));
    expect(onChange.mock.calls[0]?.[0]).toBe("codex");
  });
});
