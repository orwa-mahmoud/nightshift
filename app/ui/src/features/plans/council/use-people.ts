import type { CouncilParticipant } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { withSaved } from "@shared/ui/choices";
import { useTranslation } from "react-i18next";
import { isPresent, nameIn } from "./requests";

/** The council's participants to pick from. */
export const usePeople = (participants: readonly CouncilParticipant[]) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const people = participants.filter(isPresent).map((participant) => ({ value: participant.id, label: participant.label }));
  return {
    named: people.length > 0,
    /** Everyone to pick from, with whoever is chosen and has left since, said as such. */
    peopleWith: (chosen: readonly string[]) => withSaved(people, chosen, (id) => t("council.settings.whoLeft", { label: nameIn(participants, id) })),
  };
};
