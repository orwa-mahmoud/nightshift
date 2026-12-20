import { useCallback, useState } from "react";
import { READER_SURFACES, type ReaderSurface } from "../records/RecordReader";
import { type Answer, decisionKey, type ProjectDecision } from "./answer";

interface Opened {
  readonly openKey: string | null;
  readonly surface: ReaderSurface;
  /** The answer its form opens on. */
  readonly startAnswer?: Answer | undefined;
}

const NOTHING: Opened = { openKey: null, surface: READER_SURFACES.dialog };

/**
 * The decision a page has open in its reader, and how it was opened: from its card as a dialog, or
 * filling the screen. `scope` names what the page is about, such as one shift: another opens with nothing.
 */
export const useOpenedDecision = (scope = "") => {
  const [held, setHeld] = useState({ scope, opened: NOTHING });
  const hold = useCallback((next: (was: Opened) => Opened) => { setHeld((was) => ({ scope, opened: next(was.scope === scope ? was.opened : NOTHING) })); }, [scope]);
  const openCard = useCallback((decision: ProjectDecision, answer?: Answer) => { hold(() => ({ openKey: decisionKey(decision), surface: READER_SURFACES.dialog, startAnswer: answer })); }, [hold]);
  const openFull = useCallback((decision: ProjectDecision) => { hold(() => ({ openKey: decisionKey(decision), surface: READER_SURFACES.full })); }, [hold]);
  /** Moves the reader to another decision of its list, or closes it with null. */
  const onOpen = useCallback((key: string | null) => { hold((was) => (key === null ? NOTHING : { openKey: key, surface: was.surface })); }, [hold]);
  return { opened: held.scope === scope ? held.opened : NOTHING, openCard, openFull, onOpen };
};
