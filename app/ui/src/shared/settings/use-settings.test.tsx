import type { SettingsPatch, SettingsResponse } from "@contracts/settings";
import { DEFAULT_APPEARANCE } from "@contracts/settings";
import { act, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { useSettings, useUpdateSettings } from "./use-settings";

let change: (patch: SettingsPatch) => void = () => undefined;
const shown: (number | undefined)[] = [];

const Probe = () => {
  const scale = useSettings().data?.settings.textScale;
  const update = useUpdateSettings();
  change = update.mutate;
  if (shown.at(-1) !== scale) shown.push(scale);
  return <p>{scale}</p>;
};

describe("settings changed one right after the other", () => {
  afterEach(() => { vi.unstubAllGlobals(); });

  it("end at the last one chosen, without going back to the one before it", async () => {
    let kept = { settings: { ...DEFAULT_APPEARANCE }, hasOwnBackground: false } as SettingsResponse;
    const answers: (() => void)[] = [];
    stubFetch(({ method, body }) => {
      if (method !== "PUT") return Response.json(kept);
      kept = { ...kept, settings: { ...kept.settings, ...(body as Partial<SettingsResponse["settings"]>) } };
      const answer = Response.json(kept);
      return new Promise<Response>((resolve) => { answers.push(() => { resolve(answer); }); });
    });
    renderWithProviders(<Probe />);
    await screen.findByText(String(DEFAULT_APPEARANCE.textScale));
    act(() => { change({ textScale: 110 }); });
    act(() => { change({ textScale: 120 }); });
    // The last one sent answers first, as long as there is more than one on its way.
    await waitFor(() => {
      answers.pop()?.();
      expect(screen.getByText("120")).toBeInTheDocument();
    });
    answers.pop()?.();
    await act(async () => { await Promise.resolve(); });
    expect(shown).toEqual([DEFAULT_APPEARANCE.textScale, 120]);
  });
});
