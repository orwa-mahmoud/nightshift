import { createContext, useCallback, useContext, useEffect, useId, useRef } from "react";

/** Told by each form in an agent's dialog whether it holds what the person typed and has not saved. */
type Tell = (form: string, isTyped: boolean) => void;

export const TypedForms = createContext<Tell>(() => undefined);

/** Joins what the forms open in one dialog say: `setTyped` hears whether any of them holds something unsaved. */
export const useTypedForms = (setTyped: (isTyped: boolean) => void): Tell => {
  const typed = useRef(new Set<string>());
  return useCallback(
    (form: string, isTyped: boolean) => {
      if (isTyped) typed.current.add(form);
      else typed.current.delete(form);
      setTyped(typed.current.size > 0);
    },
    [setTyped],
  );
};

/** Says whether this form holds something unsaved, for as long as it is open. */
export const useTypedForm = (isTyped: boolean): void => {
  const tell = useContext(TypedForms);
  const form = useId();
  useEffect(() => {
    tell(form, isTyped);
    return () => { tell(form, false); };
  }, [tell, form, isTyped]);
};
