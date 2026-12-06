import { createContext, type ReactNode, useContext, useMemo, useState } from "react";

interface FocusMode {
  readonly active: boolean;
  readonly enter: () => void;
  readonly exit: () => void;
}

const FocusModeContext = createContext<FocusMode | undefined>(undefined);

/**
 * Focus mode hides the dock and leaves one close button. The page stays mounted underneath, so
 * leaving focus mode returns to exactly where the person was, unsaved text included.
 */
export const FocusModeProvider = ({ children }: Readonly<{ children: ReactNode }>) => {
  const [active, setActive] = useState(false);
  const value = useMemo<FocusMode>(() => ({ active, enter: () => { setActive(true); }, exit: () => { setActive(false); } }), [active]);
  return <FocusModeContext.Provider value={value}>{children}</FocusModeContext.Provider>;
};

export const useFocusMode = (): FocusMode => {
  const value = useContext(FocusModeContext);
  if (value === undefined) throw new Error("useFocusMode is used outside FocusModeProvider");
  return value;
};
