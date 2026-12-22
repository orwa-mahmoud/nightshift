import { type ComponentType, createContext, useContext } from "react";

export interface ShiftTargetProps {
  readonly projectId: string;
  readonly shiftId: string;
  /** The action asked about, and what it does in a person's words. */
  readonly action: string;
  readonly does: string;
}

/** Draws exactly what a call on a shift acts on. The app gives it, since it reads a shift as the shift's own pages do. */
const ShiftTargetContext = createContext<ComponentType<ShiftTargetProps> | null>(null);
export const ShiftTargetProvider = ShiftTargetContext.Provider;

export const useShiftTarget = (): ComponentType<ShiftTargetProps> => {
  const target = useContext(ShiftTargetContext);
  if (target === null) throw new Error("useShiftTarget needs a ShiftTargetProvider above it");
  return target;
};
