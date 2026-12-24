import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { EvidenceImage } from "./EvidenceImage";

const stateOf = (frame: HTMLElement) => frame.getAttribute("data-state");

/** A page that shows one image, then another when asked: one record, then the next. */
const Switching = ({ images, optional = false }: Readonly<{ images: readonly { src: string; label: string; fileName: string }[]; optional?: boolean }>) => {
  const [at, setAt] = useState(0);
  const image = images[at] ?? images[0];
  return (
    <>
      <button type="button" onClick={() => { setAt((was) => was + 1); }}>
        Next record
      </button>
      {image !== undefined && <EvidenceImage {...image} optional={optional} />}
    </>
  );
};

describe("an image a record names", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("keeps its place, label and file name when the file is missing, says so, and shows it once the file is back", async () => {
    let onDisk = false;
    const asked = stubFetch(() => new Response(null, { status: onDisk ? 200 : 404 }));
    renderWithProviders(<EvidenceImage src="/api/projects/p1/shifts/r1/images/01-a/before.png" label="Before the change" fileName="01-a/before.png" />);
    const frame = await screen.findByTestId("evidence-image");
    fireEvent.error(within(frame).getByRole("img"));
    await waitFor(() => { expect(stateOf(frame)).toBe("missing"); });
    expect(within(frame).getByRole("alert")).toHaveTextContent("This file is not in the shift's records.");
    expect(frame).toHaveTextContent("Before the change");
    expect(frame).toHaveTextContent("01-a/before.png");
    expect(asked).toHaveBeenCalledTimes(1);

    onDisk = true;
    await userEvent.click(within(frame).getByRole("button", { name: "Try again" }));
    const retried = within(frame).getByRole("img");
    expect(retried.getAttribute("src")).not.toBe("/api/projects/p1/shifts/r1/images/01-a/before.png");
    fireEvent.load(retried);
    expect(stateOf(frame)).toBe("shown");
    expect(within(frame).queryByRole("alert")).toBeNull();
    expect(frame).toHaveTextContent("Before the change");
  });

  it("shows a picture that is made only after the page was opened", async () => {
    let onDisk = false;
    stubFetch(() => new Response(null, { status: onDisk ? 200 : 404 }));
    const Live = () => {
      const [version, setVersion] = useState(1);
      return (
        <>
          <button type="button" onClick={() => { setVersion(version + 1); }}>
            A minute later
          </button>
          <EvidenceImage src="/img/timeline.svg" label="Timeline" version={version} optional />
        </>
      );
    };
    renderWithProviders(<Live />);
    fireEvent.error(within(await screen.findByTestId("evidence-image")).getByRole("img"));
    await waitFor(() => { expect(screen.queryByTestId("evidence-image")).toBeNull(); });
    onDisk = true;
    await userEvent.click(screen.getByRole("button", { name: "A minute later" }));
    expect(within(await screen.findByTestId("evidence-image")).getByRole("img")).toHaveAttribute("src", "/img/timeline.svg?version=2");
  });

  it("tells a file that is there but did not load from one that is missing", async () => {
    stubFetch(() => new Response("broken", { status: 200 }));
    renderWithProviders(<EvidenceImage src="/img/a.png" label="A" fileName="a.png" />);
    const frame = await screen.findByTestId("evidence-image");
    fireEvent.error(within(frame).getByRole("img"));
    await waitFor(() => { expect(stateOf(frame)).toBe("failed"); });
    expect(within(frame).getByRole("alert")).toHaveTextContent("The image is there but did not load.");
    expect(within(frame).getByRole("button", { name: "Try again" })).toBeInTheDocument();
  });

  it("reads a request that never reached the server as a failed load, not a missing file", async () => {
    vi.stubGlobal("fetch", vi.fn(() => Promise.reject(new TypeError("offline"))));
    renderWithProviders(<EvidenceImage src="/img/a.png" label="A" fileName="a.png" />);
    const frame = await screen.findByTestId("evidence-image");
    fireEvent.error(within(frame).getByRole("img"));
    await waitFor(() => { expect(stateOf(frame)).toBe("failed"); });
  });

  it("starts fresh for another image, so one record's error never shows on the next", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    renderWithProviders(<Switching images={[{ src: "/img/first.png", label: "First", fileName: "first.png" }, { src: "/img/second.png", label: "Second", fileName: "second.png" }]} />);
    const frame = await screen.findByTestId("evidence-image");
    fireEvent.error(within(frame).getByRole("img"));
    await waitFor(() => { expect(stateOf(frame)).toBe("missing"); });
    await userEvent.click(screen.getByRole("button", { name: "Next record" }));
    const next = await screen.findByTestId("evidence-image");
    expect(next).toHaveTextContent("second.png");
    expect(stateOf(next)).toBe("loading");
    expect(within(next).queryByRole("alert")).toBeNull();
    expect(within(next).getByRole("img")).toHaveAttribute("src", "/img/second.png");
  });

  it("shows nothing for an optional image that was never made, and a failure for one that did not load", async () => {
    let status = 404;
    stubFetch(() => new Response(null, { status }));
    renderWithProviders(<Switching optional images={[{ src: "/img/timeline.svg", label: "Timeline", fileName: "timeline.svg" }, { src: "/img/other/timeline.svg", label: "Timeline", fileName: "timeline.svg" }]} />);
    const absent = await screen.findByTestId("evidence-image");
    fireEvent.error(within(absent).getByRole("img"));
    // Never made, so nothing is shown and nothing is said.
    await waitFor(() => { expect(screen.queryByTestId("evidence-image")).toBeNull(); });
    expect(screen.queryByRole("alert")).toBeNull();

    status = 500;
    await userEvent.click(screen.getByRole("button", { name: "Next record" }));
    const failing = await screen.findByTestId("evidence-image");
    fireEvent.error(within(failing).getByRole("img"));
    await waitFor(() => { expect(stateOf(screen.getByTestId("evidence-image"))).toBe("failed"); });
    expect(screen.getByRole("alert")).toHaveTextContent("The image is there but did not load.");
  });
});
