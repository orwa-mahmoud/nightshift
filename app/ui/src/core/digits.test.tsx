import { NumberInput } from "@mantine/core";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../test/render";

const Hours = () => {
  const [hours, setHours] = useState<number | string>("");
  return <><NumberInput label="Hours" value={hours} onChange={setHours} /><output>{JSON.stringify(hours)}</output></>;
};

describe("a number's box", () => {
  it.each([["Arabic", "٢٥"], ["Persian", "۲۵"], ["Devanagari", "२५"], ["Latin", "25"]])("takes %s digits", async (_script, typed) => {
    renderWithProviders(<Hours />);
    await userEvent.type(screen.getByLabelText("Hours"), typed);
    expect(screen.getByLabelText("Hours")).toHaveValue("25");
    expect(screen.getByRole("status")).toHaveTextContent("25");
  });

  it("puts a digit where the person types it", async () => {
    renderWithProviders(<Hours />);
    const box = screen.getByLabelText("Hours");
    await userEvent.type(box, "15");
    await userEvent.type(box, "٣", { initialSelectionStart: 1, initialSelectionEnd: 1 });
    expect(box).toHaveValue("135");
  });
});
