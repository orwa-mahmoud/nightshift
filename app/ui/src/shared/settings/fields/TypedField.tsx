import { NumberInput, Textarea, TextInput } from "@mantine/core";
import { useEffect, useRef, useState } from "react";
import { onEnter } from "./field";

interface Props {
  readonly label: string;
  /** What is saved now. */
  readonly start: string;
  /** Whether a whole number is typed. */
  readonly number?: boolean;
  /** Whether the words are a message of some sentences, shown in lines so all of it can be read. */
  readonly long?: boolean;
  readonly width: number | string;
  readonly disabled: boolean;
  /** What is wrong with the words, in the person's words; null when they can be sent. */
  readonly check: (typed: string) => string | null;
  readonly onSave: (typed: string) => void;
}

/**
 * Words or a whole number, sent when the person leaves the field or presses Enter. What cannot be
 * sent, or was refused, stays as it was typed.
 */
export const TypedField = ({ label, start, number = false, long = false, width, disabled, check, onSave }: Props) => {
  const [typed, setTyped] = useState(start);
  const [problem, setProblem] = useState<string | null>(null);
  /** What was sent last: leaving the field after Enter, or after a refusal, does not send it again. */
  const sent = useRef<string | null>(null);
  useEffect(() => {
    setTyped(start);
    setProblem(null);
    sent.current = null;
  }, [start]);
  const save = (again: boolean) => {
    const found = typed === start ? null : check(typed);
    setProblem(found);
    if (typed === start || found !== null || (typed === sent.current && !again)) return;
    sent.current = typed;
    onSave(typed);
  };
  const change = (next: string) => {
    setTyped(next);
    setProblem(null);
  };
  const field = {
    "aria-label": label,
    size: "xs",
    w: width,
    value: typed,
    error: problem,
    // Read-only while a value is on its way: a disabled box would lose the keyboard on Enter.
    readOnly: disabled,
    onBlur: () => { save(false); },
    onKeyDown: onEnter(() => { save(true); }),
  } as const;
  if (number) return <NumberInput {...field} allowDecimal={false} clampBehavior="none" onChange={(next) => { change(String(next)); }} />;
  if (long) return <Textarea {...field} dir="auto" autosize minRows={2} maxRows={14} onChange={(event) => { change(event.currentTarget.value); }} />;
  return <TextInput {...field} onChange={(event) => { change(event.currentTarget.value); }} />;
};
