import type { PlanSection } from "@contracts/plans";
import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { REMOVES } from "@core/theme";
import { ActionIcon, Group, Spoiler, Stack, Text, Tooltip } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import { Blocks, PROSE } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseBlocks, plainWords } from "@shared/markdown/parse";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { StateView } from "@shared/ui/StateView";
import { IconArrowDown, IconArrowUp, type Icon, IconPencil, IconTrash } from "@tabler/icons-react";
import { type Ref, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import landed from "@shared/ui/fresh.module.css";
import { useFresh } from "@shared/hooks/use-fresh";
import type { EditedList } from "@shared/plans/edited-list";
import classes from "./contract.module.css";
import { SectionForm } from "./SectionForm";

const ICON = 14;
/** A long section folds to its first lines, so the contract can be read down. */
const TEXT_FOLD = 220;

/** One thing a click does with a section, named with the section for who hears the button alone. */
const Act = ({ icon: Mark, label, about, color, disabled = false, onClick, ref }: Readonly<{ icon: Icon; label: string; about: string; color?: string; disabled?: boolean; onClick: () => void; ref?: Ref<HTMLButtonElement> }>) => (
  <Tooltip label={label}>
    <ActionIcon ref={ref} variant="subtle" size="sm" {...(color === undefined ? {} : { color })} disabled={disabled} aria-label={`${label}: ${about}`} onClick={onClick}>
      <Mark size={ICON} />
    </ActionIcon>
  </Tooltip>
);

/** The place of a section among the others, and how many there are. */
interface Place {
  readonly at: number;
  readonly of: number;
}

/** What a person does with a part that can change: moves it, opens its form, or takes it out. */
const Acts = ({ list, section, place, name, editing, onEdit, onProblem }: Readonly<{
  list: EditedList;
  section: PlanSection;
  place: Place | null;
  name: string;
  editing: boolean;
  onEdit: (editing: boolean) => void;
  onProblem: (problem: string | null) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [removing, setRemoving] = useState(false);
  const moving = useActionClick(list.actions.moveSection);
  const taking = useActionClick(list.actions.removeSection);
  const editButton = useOpenerFocus(editing);
  const named = { ...list.on, heading: section.heading, revision: section.revision };
  const problem = moving.problem ?? taking.problem;
  useEffect(() => { onProblem(problem); }, [problem, onProblem]);
  return (
    <>
      {!editing && (
        <Group gap={4} wrap="nowrap" style={{ flex: "none" }}>
          {place !== null && place.of > 1 && (
            <>
              <Act icon={IconArrowUp} label={t("edit.up")} about={name} disabled={place.at === 1 || moving.pending} onClick={() => { moving.send({ ...named, place: place.at - 1 }); }} />
              <Act icon={IconArrowDown} label={t("edit.down")} about={name} disabled={place.at === place.of || moving.pending} onClick={() => { moving.send({ ...named, place: place.at + 1 }); }} />
            </>
          )}
          <Act ref={editButton} icon={IconPencil} label={t("changeRoles")} about={name} onClick={() => { onEdit(true); }} />
          {place !== null && <Act icon={IconTrash} color={REMOVES} label={t("section.delete")} about={name} onClick={() => { setRemoving(true); }} />}
        </Group>
      )}
      <ConfirmDialog opened={removing} title={t("section.deleteTitle", { heading: name })} body={t("section.loses")} action={t("section.delete")} onClose={() => { setRemoving(false); }} onConfirm={() => { taking.send(named); }} />
    </>
  );
};

/** A part of a contract to read, changed where it stands: the words above its sections, or a section, which can also move and go. */
export const ContractSection = ({ list, section, place, taken, editing, onEdit }: Readonly<{
  /** The list it is changed on; null when it can only be read. */
  list: EditedList | null;
  section: PlanSection;
  /** Null for the opening, which stays first. */
  place: Place | null;
  taken: readonly string[];
  editing: boolean;
  onEdit: (editing: boolean) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const [problem, setProblem] = useState<string | null>(null);
  const fresh = useFresh(section.revision);
  const blocks = useMemo(() => parseBlocks(section.text), [section.text]);
  const name = place === null ? t("contractOpening") : plainWords(section.heading);
  const isWritten = editing && list !== null;
  return (
    <div className={classNames(classes.section, fresh ? landed.fresh : "")} data-testid="plan-section" data-heading={section.heading}>
      <Stack gap="sm">
        <Group justify="space-between" wrap="nowrap" align="flex-start">
          <Text component="h3" fw={600} size="md" m={0} miw={0} style={{ overflowWrap: "anywhere" }}>
            {place === null ? name : <InlineText text={section.heading} />}
          </Text>
          {list !== null && <Acts list={list} section={section} place={place} name={name} editing={editing} onEdit={onEdit} onProblem={setProblem} />}
        </Group>
        {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
        {isWritten && <SectionForm list={list} part={place === null ? "opening" : "section"} section={section} taken={taken} onClose={() => { onEdit(false); }} />}
        {!isWritten && blocks.length === 0 && <Text size="sm" c="dimmed">{t("section.empty")}</Text>}
        {!isWritten && blocks.length > 0 && (
          <Spoiler maxHeight={TEXT_FOLD} showLabel={tCommon("longText.more")} hideLabel={tCommon("longText.less")}>
            <Text component="div" size="sm">
              <Blocks blocks={blocks} context={PROSE} />
            </Text>
          </Spoiler>
        )}
      </Stack>
    </div>
  );
};
