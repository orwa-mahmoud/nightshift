import type { RuleSetting } from "@contracts/plans";
import { isComposing } from "@shared/hooks/composing";
import type { KeyboardEvent } from "react";

/** Sends a setting's new value; `saved` is called once it stands, so a refused one leaves what was typed. */
export type Save = (value: unknown, saved?: () => void) => void;

/** What the field of a setting is given. */
export interface FieldProps {
  readonly projectId: string;
  readonly setting: RuleSetting;
  /** The setting's name in the person's words. */
  readonly label: string;
  readonly disabled: boolean;
  /** Why the last value sent was refused, for a dialog that covers the field. */
  readonly refusal: string | null;
  readonly onSave: Save;
}

/** Runs `press` when Enter is pressed, but not the Enter that only takes a word while one is being composed. */
export const onEnter =
  (press: () => void) =>
  (event: KeyboardEvent): void => {
    if (event.key !== "Enter" || isComposing(event.nativeEvent)) return;
    event.preventDefault();
    press();
  };

/** The words a setting's list holds. */
export const wordsIn = (value: unknown): readonly string[] => (Array.isArray(value) ? value.filter((word): word is string => typeof word === "string") : []);

/** The text a setting or a field of an entry holds; empty for one that holds none. */
export const textIn = (value: unknown): string => (typeof value === "string" || typeof value === "number" ? String(value) : "");
