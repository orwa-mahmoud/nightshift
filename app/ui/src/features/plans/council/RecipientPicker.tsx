import type { CouncilParticipant } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { MultiSelect } from "@mantine/core";
import { useClearButton } from "@shared/ui/use-clear-button";
import { useTranslation } from "react-i18next";
import { groupRecipient, groupsOf, isPresent, participantRecipient } from "./requests";

/**
 * Picks who something goes to among a council's participants still in it, and, when `groups` is
 * on, its groups. Values are kept apart by kind (see `recipientsOf`), in the order picked.
 */
export const RecipientPicker = ({ participants, groups, label, description, placeholder, value, onChange }: Readonly<{
  participants: readonly CouncilParticipant[];
  groups: boolean;
  label: string;
  description?: string | undefined;
  /** Shown while nobody is picked. */
  placeholder?: string | undefined;
  value: readonly string[];
  onChange: (picked: string[]) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const clearButtonProps = useClearButton({ label });
  const data = [
    { group: t("council.composer.participants"), items: participants.filter(isPresent).map((participant) => ({ value: participantRecipient(participant.id), label: participant.label })) },
    { group: t("council.composer.groups"), items: groups ? groupsOf(participants).map((name) => ({ value: groupRecipient(name), label: name })) : [] },
  ].filter((group) => group.items.length > 0);
  return (
    <MultiSelect
      label={label}
      description={description}
      placeholder={value.length === 0 ? placeholder : undefined}
      data={data}
      value={[...value]}
      onChange={onChange}
      clearable
      clearButtonProps={clearButtonProps}
      searchable
      nothingFoundMessage={tCommon("states.noMatch")}
    />
  );
};
