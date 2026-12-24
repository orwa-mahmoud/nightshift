import { replaceEqualDeep } from "@tanstack/react-query";
import { useRef } from "react";

/**
 * `value`, with every part of it that says the same as before being the same object as before. A long
 * list worked out again on each change then draws only the entries that changed.
 */
export const useSteady = <T>(value: T): T => {
  const before = useRef(value);
  before.current = replaceEqualDeep(before.current, value);
  return before.current;
};
