import { useEffect, useRef, useState } from "react";

export interface SavedNumber<Value extends number | null> {
  /** The number that is saved; null for a setting that has none, which an empty box shows. */
  readonly value: Value;
  /** A change is on its way. */
  readonly saving: boolean;
  /** Whether what the box holds can be saved; null is a box left empty, and NaN is text that is no number. */
  readonly takes: (value: number | null) => value is Value;
  readonly onSave: (value: Value) => void;
}

/**
 * A number typed in a box and saved when the person leaves it or presses Enter. One that cannot be
 * saved stays as it was typed and is `refused`, for the box to say what to type.
 */
export const useSavedNumber = <Value extends number | null>({ value, saving, takes, onSave }: SavedNumber<Value>) => {
  const [typed, setTyped] = useState<number | string>(value ?? "");
  const [refused, setRefused] = useState(false);
  /** The number on its way, so leaving the box after Enter does not send it a second time. */
  const sent = useRef<{ readonly value: Value } | null>(null);
  useEffect(() => { setTyped(value ?? ""); setRefused(false); }, [value]);
  useEffect(() => { if (!saving) sent.current = null; }, [saving]);
  const type = (next: number | string) => {
    setTyped(next);
    setRefused(false);
  };
  const send = (again: boolean) => {
    const next = typed === "" ? null : Number(typed);
    if (!takes(next)) {
      setRefused(true);
      return;
    }
    setRefused(false);
    if (next === value || (next === sent.current?.value && (saving || !again))) return;
    sent.current = { value: next };
    onSave(next);
  };
  return {
    typed,
    refused,
    type,
    /** Enter: it goes out, a second time too when the first was not saved. */
    save: () => { send(true); },
    /** Leaving the box: it goes out unless Enter sent it. */
    leave: () => { send(false); },
  };
};

/** Whether a box holds a whole number from `min` to `max`. */
export const isWholeWithin =
  (min: number, max = Number.MAX_SAFE_INTEGER) =>
  (value: number | null): value is number =>
    value !== null && Number.isInteger(value) && value >= min && value <= max;
