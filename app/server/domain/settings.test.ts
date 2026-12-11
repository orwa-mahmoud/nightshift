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

  it("takes a ready-made colour by name or the person's own as #rrggbb, and each part of the look from its scale", () => {
    expect(
      parseSettingsPatch({ colors: { primary: "teal", secondary: "#ff8800" }, textScale: 135, corners: "round", density: "compact", contrast: "high", motion: "reduced" }),
    ).toEqual({ colors: { primary: "teal", secondary: "#ff8800" }, textScale: 135, corners: "round", density: "compact", contrast: "high", motion: "reduced" });
    expect(applySettingsPatch(DEFAULT_SETTINGS, { colors: { secondary: "#ff8800" } }).colors).toEqual({ primary: "indigo", secondary: "#ff8800" });
    for (const colors of [{ primary: "beige" }, { primary: "#FFF" }, { secondary: "rgb(0,0,0)" }, { accent: "red" }]) {
      expect(() => parseSettingsPatch({ colors }), JSON.stringify(colors)).toThrow(InvalidSettingsError);
    }
    for (const textScale of [75, 155, 102, "120", 110.5]) expect(() => parseSettingsPatch({ textScale }), String(textScale)).toThrow(/textScale/);
    expect(() => parseSettingsPatch({ corners: "pointy" })).toThrow(/corners/);
    expect(() => parseSettingsPatch({ motion: "full" })).toThrow(/motion/);
    const place = { inline: "start", inlineOffset: 340, block: "top", blockOffset: 120 };
    expect(parseSettingsPatch({ assistantPlace: place })).toEqual({ assistantPlace: place });
    for (const assistantPlace of [{ ...place, inline: "left" }, { ...place, blockOffset: -1 }, { ...place, inlineOffset: 12.5 }, { inline: "end", block: "top" }, "top-start"]) {
      expect(() => parseSettingsPatch({ assistantPlace }), JSON.stringify(assistantPlace)).toThrow(/assistantPlace/);
    }
  });
});
