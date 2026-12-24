import { type RefObject, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

/** What a date-and-time field takes, and whether it holds only part of one. */
export interface HalfTyped {
  readonly field: { readonly ref: RefObject<HTMLInputElement | null>; readonly onInput: () => void };
  /** Reads the field as it stands; asked when the form is sent. */
  readonly check: () => boolean;
  /** What to say beside the field; null while it is whole or empty. */
  readonly problem: string | null;
}

/**
 * For an optional date-and-time field: a date without its time reads as empty, as if the person had
 * left the field out, and only the browser knows that something is typed there.
 */
export const useHalfTyped = (): HalfTyped => {
  const { t } = useTranslation();
  const ref = useRef<HTMLInputElement>(null);
  const [isHalf, setIsHalf] = useState(false);
  const check = (): boolean => {
    const found = ref.current?.validity.badInput === true;
    setIsHalf(found);
    return found;
  };
  return { field: { ref, onInput: () => { if (isHalf) check(); } }, check, problem: isHalf ? t("timeHalfTyped") : null };
};
