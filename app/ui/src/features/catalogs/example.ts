import { fencedBlock, splitSections } from "./sections";
import { type CatalogName, isCatalogName } from "./words";

/** What an entry shows as its picture: what the entry gives once it is used. */
export interface EntryExample {
  /** `example`: the entry's own Example section; `item`: the item a ready entry puts in a plan; `section`: its first section. */
  readonly kind: "example" | "item" | "section";
  readonly heading: string;
  readonly markdown: string;
}

const EXAMPLE_HEADING = /^example\b/i;

/** Whether a section is an entry's Example. */
export const isExampleHeading = (heading: string): boolean => EXAMPLE_HEADING.test(heading.trim());

/** The section that shows best what an entry of a catalog gives, when it carries no Example. */
const TELLING: Readonly<Partial<Record<CatalogName, RegExp>>> = {
  gates: /^item gate\b/i,
  evidence: /^evidence lines\b/i,
  receipts: /^sections\b/i,
};

/**
 * An entry's example, from its own text: the section headed Example when it has one, the item a ready
 * catalog's entry puts in a plan, the section that tells most for its catalog, or else its first
 * section. Null for an entry with no section.
 */
export const exampleOf = (text: string, catalog: { readonly name: string; readonly ready: boolean }): EntryExample | null => {
  const { sections } = splitSections(text);
  const own = sections.find((section) => isExampleHeading(section.heading));
  if (own !== undefined) return { kind: "example", heading: own.heading, markdown: own.body.trim() };
  if (catalog.ready) {
    for (const section of sections) {
      const item = fencedBlock(section.body);
      if (item !== null) return { kind: "item", heading: section.heading, markdown: item.trim() };
    }
  }
  const telling = isCatalogName(catalog.name) ? TELLING[catalog.name] : undefined;
  const first = sections.find((section) => telling?.test(section.heading.trim()) === true && section.body.trim() !== "") ?? sections.find((section) => section.body.trim() !== "");
  return first === undefined ? null : { kind: "section", heading: first.heading, markdown: first.body.trim() };
};
