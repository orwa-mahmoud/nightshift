import { fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { CopyLine } from "./CopyLine";

describe("the button that copies a line", () => {
  afterEach(() => { Reflect.deleteProperty(navigator, "clipboard"); });

  it("says that it copied, or that the browser did not let it", async () => {
    const writeText = vi.fn().mockResolvedValueOnce(undefined).mockRejectedValueOnce(new DOMException("denied", "NotAllowedError"));
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    renderWithProviders(<CopyLine value="claude --resume 1" />);
    fireEvent.click(screen.getByRole("button", { name: "Copy" }));
    fireEvent.click(await screen.findByRole("button", { name: "Copied" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/did not let the app copy/);
    await waitFor(() => { expect(screen.getByRole("button", { name: "Copy" })).toBeInTheDocument(); });
    expect(writeText).toHaveBeenLastCalledWith("claude --resume 1");
  });
});
