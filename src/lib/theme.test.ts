import { describe, expect, it } from "vitest";
import { THEMES, contrastRatio, normalizeSettings, resolveTheme, themeKey, DEFAULT_SETTINGS } from "./theme";

describe("themes", () => {
  it("Ember is the default and is called just Ember", () => {
    expect(DEFAULT_SETTINGS.theme).toBe("ember");
    expect(THEMES.ember.label).toBe("Ember");
    expect(Object.values(THEMES).some((t) => /tektribe/i.test(t.label))).toBe(false);
  });
  it("old 'TekTribe Ember' settings still load as Ember", () => {
    expect(themeKey("TekTribe Ember")).toBe("ember");
    expect(themeKey("Jungle")).toBe("jungle");
    expect(themeKey(42)).toBe("ember");
  });
  it("Jungle uses the exact requested colours", () => {
    const j = THEMES.jungle.vars;
    expect([j.text, j.accent, j.bg3, j.button]).toEqual(["#ffffff", "#55ff00", "#00aa00", "#00ff7f"]);
    expect(contrastRatio(j.buttonText, j.button)).toBeGreaterThan(7);
  });
  it("custom colours sit on top of the preset and stay readable", () => {
    const v = resolveTheme(normalizeSettings({ theme: "ember", custom: { text: null, accent: null, background: null, button: "#ffee00" } }));
    expect(v.button).toBe("#ffee00");
    expect(v.buttonText).toBe("#111111");
    const light = resolveTheme(normalizeSettings({ custom: { text: null, accent: null, background: "#fafafa", button: null } }));
    expect(light.light).toBe(true);
    expect(contrastRatio(light.text, "#fafafa")).toBeGreaterThan(7);
  });
  it("update check is off unless switched on, and junk settings are cleaned", () => {
    const s = normalizeSettings({ updateCheck: "yes" as unknown as boolean, fontSize: 999, custom: { text: "red", accent: null, background: null, button: null } });
    expect(s.updateCheck).toBe(false);
    expect(s.fontSize).toBe(24);
    expect(s.custom.text).toBeNull();
  });
});
