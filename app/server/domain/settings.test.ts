import { describe, expect, it } from "vitest";
import { applySettingsPatch, DEFAULT_SETTINGS, InvalidSettingsError, parseSettingsPatch, settingsFromStored } from "./settings.js";

describe("settings", () => {
  it("accepts each field it knows and refuses anything else by name", () => {
    expect(parseSettingsPatch({ theme: "dark", language: "zh-TW", dock: { side: "left" }, background: "none" })).toEqual({
      theme: "dark",
      language: "zh-TW",
      dock: { side: "left" },
      background: "none",
    });
    expect(() => parseSettingsPatch({ theme: "purple" })).toThrow(InvalidSettingsError);
    expect(() => parseSettingsPatch({ dock: { side: "middle" } })).toThrow(/dock.side/);
    expect(() => parseSettingsPatch({ colour: "red" })).toThrow(/colour/);
    expect(() => parseSettingsPatch({ language: "../etc" })).toThrow(/language/);
  });

  it("changes only what the patch names", () => {
    const next = applySettingsPatch(DEFAULT_SETTINGS, { dock: { visibility: "auto-hide" } });
    expect(next.dock).toEqual({ side: "bottom", visibility: "auto-hide" });
    expect(next.theme).toBe(DEFAULT_SETTINGS.theme);
  });

  it("keeps every stored field that is still valid and names the ones that are not", () => {
    expect(settingsFromStored({ theme: "light", dock: { side: "nowhere" } })).toEqual({
      settings: { ...DEFAULT_SETTINGS, theme: "light" },
      dropped: ["dock.side"],
    });
    expect(settingsFromStored(undefined)).toEqual({ settings: DEFAULT_SETTINGS, dropped: [] });
  });
});
