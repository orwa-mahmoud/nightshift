import type { Catalog, CatalogEntry, CatalogGroup } from "@contracts/catalogs";
import { CATALOG_SCOPES, CATALOG_SOURCES } from "@contracts/catalogs";
import { describe, expect, it } from "vitest";
import { buildTree, entriesUnder, joinHeading, NO_FILTER, readingList, splitHeading } from "./tree";

const entry = (key: string, over: Partial<CatalogEntry> = {}): CatalogEntry => ({
  key,
  title: key,
  description: "",
  when: "",
  facts: [],
  source: CATALOG_SOURCES.shipped,
  sourceLabel: null,
  replaced: [],
  hiddenFor: [],
  location: `${key}.md`,
  ...over,
});

const group = (key: string, title = key): CatalogGroup => ({ key, title, description: "", source: CATALOG_SOURCES.shipped, heldBy: [CATALOG_SOURCES.shipped], hiddenFor: [] });

const catalog: Catalog = {
  name: "gates",
  factNames: ["match"],
  ready: false,
  groups: [group("languages", "Languages"), group("languages/php", "PHP family"), group("house")],
  entries: [
    entry("none"),
    entry("languages/go", { when: "A go.mod at the top level." }),
    entry("languages/php", { title: "PHP" }),
    entry("languages/php/laravel", { title: "Laravel", facts: [{ name: "match", value: "plugin" }] }),
    entry("house/lint", { source: CATALOG_SOURCES.team, hiddenFor: [CATALOG_SCOPES.person] }),
  ],
  problems: [],
};

const keys = (entries: readonly CatalogEntry[]) => entries.map((candidate) => candidate.key);

describe("a catalog's tree", () => {
  it("puts each entry in its folder, a folder's own entry first, and keeps an empty folder", () => {
    const root = buildTree(catalog, NO_FILTER);
    expect(keys(root.entries)).toEqual(["none"]);
    expect(root.folders.map((folder) => folder.key)).toEqual(["languages", "house"]);
    const languages = root.folders[0];
    expect(keys(languages?.entries ?? [])).toEqual(["languages/go"]);
    expect(keys(languages?.folders[0]?.entries ?? [])).toEqual(["languages/php", "languages/php/laravel"]);
    // The only entry of `house` is hidden for the person, so the folder shows empty.
    expect(root.folders[1]?.entries).toEqual([]);
    expect(keys(buildTree(catalog, { ...NO_FILTER, showHidden: true }).folders[1]?.entries ?? [])).toEqual(["house/lint"]);
  });

  it("searches every level: an entry's words, a fact, and a folder's name for all it holds", () => {
    const found = (text: string) => keys(entriesUnder(buildTree(catalog, { ...NO_FILTER, text })));
    expect(found("go.mod")).toEqual(["languages/go"]);
    expect(found("match plugin")).toEqual(["languages/php/laravel"]);
    expect(found("php family")).toEqual(["languages/php", "languages/php/laravel"]);
    expect(found("nothing like it")).toEqual([]);
    expect(buildTree(catalog, { ...NO_FILTER, text: "laravel" }).folders.map((folder) => folder.key)).toEqual(["languages"]);
  });

  it("filters by source", () => {
    const team = buildTree(catalog, { text: "", sources: [CATALOG_SOURCES.team], showHidden: true });
    expect(keys(entriesUnder(team))).toEqual(["house/lint"]);
    expect(team.folders.map((folder) => folder.key)).toEqual(["house"]);
  });

  it("moves through the open entry's folder, or through the filtered list while a filter is set", () => {
    const root = buildTree(catalog, NO_FILTER);
    expect(keys(readingList(root, NO_FILTER, "languages/php/laravel"))).toEqual(["languages/php", "languages/php/laravel"]);
    const filter = { ...NO_FILTER, text: "languages" };
    expect(keys(readingList(buildTree(catalog, filter), filter, "languages/go"))).toEqual(["languages/go", "languages/php", "languages/php/laravel"]);
  });

  it("takes an entry's heading line out for the form and puts one back", () => {
    const text = "<!-- note -->\n# Go — go.mod\n\n## Detect\n\nMatch: stack\n";
    const split = splitHeading(text);
    expect(split).toEqual({ before: "<!-- note -->", after: "\n## Detect\n\nMatch: stack\n" });
    expect(joinHeading(split, "Golang")).toBe("<!-- note -->\n# Golang\n\n## Detect\n\nMatch: stack\n");
    expect(joinHeading(splitHeading("# Only\nbody"), "New")).toBe("# New\nbody");
    expect(splitHeading("no heading")).toEqual({ before: "", after: "no heading" });
  });
});
