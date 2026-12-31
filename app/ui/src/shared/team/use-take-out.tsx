import type { Assignment } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { useFormat } from "@shared/format";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { LineRef } from "./lines";
import { seatSaid } from "./said";
import { useAgentWords } from "./use-words";

/** An agent a plan names, and the line that names it. */
export interface NamedAgent {
  readonly line: LineRef;
  readonly said: Assignment;
}

/**
 * Asks before a change takes agents the plan names out of it: `askFirst` makes one that takes nobody
 * out at once, and lists the agents of any other. `answers` goes up with each answer, for a field
 * that has to show what the plan says again. The question stays mounted, so its dialog gives the
 * focus back to where it was.
 */
export const useTakeOut = (projectId: string) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const { role, nameOf } = useAgentWords(projectId);
  const [asked, setAsked] = useState<{ readonly out: readonly NamedAgent[]; readonly change: () => void } | null>(null);
  const [asking, setAsking] = useState(false);
  const [answers, setAnswers] = useState(0);
  const nameAt = ({ line, said }: NamedAgent): string => {
    const seat = seatSaid(said);
    return seat === null ? role(line) : `${role(line)}: ${nameOf(seat)}`;
  };
  return {
    answers,
    askFirst: (out: readonly NamedAgent[], change: () => void) => {
      if (out.length === 0) {
        change();
        return;
      }
      setAsked({ out, change });
      setAsking(true);
    },
    question: (
      <ConfirmDialog
        opened={asking}
        title={t("takeOut.title")}
        body={t("takeOut.body", { who: format.list((asked?.out ?? []).map(nameAt)) })}
        action={t("takeOut.go")}
        onClose={() => { setAsking(false); setAnswers((before) => before + 1); }}
        onConfirm={() => { asked?.change(); }}
      />
    ),
  };
};
