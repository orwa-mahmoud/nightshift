import { useState } from "react";
import { type EntryParts, type EntrySection, joinSections, splitSections } from "./sections";

/** A section while it is edited, with an id that stays with it as others come and go. */
interface EditedSection extends EntrySection {
  readonly id: number;
}

/** The parts of a text while they are edited. */
interface EditedParts extends EntryParts {
  readonly sections: readonly EditedSection[];
}

const withIds = (parts: EntryParts): EditedParts => ({ ...parts, sections: parts.sections.map((section, id) => ({ ...section, id })) });

const nextId = (parts: EditedParts): number => Math.max(-1, ...parts.sections.map((section) => section.id)) + 1;

/** A Markdown text open for editing by its sections, or as it is written: `text` is always the whole of it. */
export const useSections = (written: string) => {
  const [parts, setParts] = useState<EditedParts>(() => withIds(splitSections(written)));
  const [raw, setRaw] = useState<string | null>(null);
  const startFrom = (text: string) => {
    setParts(withIds(splitSections(text)));
    setRaw(null);
  };
  return {
    parts,
    raw,
    text: raw ?? joinSections(parts),
    /** Whether a section has no heading, so it could not be found again by one. */
    unnamed: raw === null && parts.sections.some((section) => section.heading.trim() === ""),
    setRaw,
    setIntro: (intro: string) => { setParts((current) => ({ ...current, intro })); },
    setSection: (id: number, change: Partial<EntrySection>) => {
      setParts((current) => ({ ...current, sections: current.sections.map((section) => (section.id === id ? { ...section, ...change } : section)) }));
    },
    addSection: () => { setParts((current) => ({ ...current, sections: [...current.sections, { id: nextId(current), heading: "", body: "\n" }] })); },
    removeSection: (id: number) => {
      setParts((current) => ({ ...current, sections: current.sections.filter((each) => each.id !== id) }));
    },
    showRaw: () => { setRaw(joinSections(parts)); },
    showFields: () => { startFrom(raw ?? ""); },
    /** Lets go of what was edited, and edits this text instead. */
    startFrom,
  };
};

export type SectionsEdit = ReturnType<typeof useSections>;
