import type { PlanSection } from "@contracts/plans";
import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { REMOVES } from "@core/theme";
import { ActionIcon, Badge, Group, Paper, Spoiler, Stack, Text, Tooltip } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import { Blocks, PROSE } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseBlocks, plainWords } from "@shared/markdown/parse";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconArrowDown, IconArrowUp, type Icon, IconPencil, IconTrash } from "@tabler/icons-react";
import { type Ref, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "../action-keys";
import planItem from "../plan-item.module.css";
import { useFresh } from "../use-fresh";
import { GATES_HEADING, isSameHeading } from "./section";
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

/** A part of a plan's contract to read, changed where it stands: the words above its sections, or a section, which can also move and go. */
export const SectionCard = ({ projectId, planKey, section, place, taken, editing, onEdit }: Readonly<{
  projectId: string;
  planKey: string;
  section: PlanSection;
  /** Its place among the sections and how many there are; null for the opening, which stays first. */
  place: { readonly at: number; readonly of: number } | null;
  taken: readonly string[];
  editing: boolean;
  onEdit: (editing: boolean) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const [removing, setRemoving] = useState(false);
  const moving = useActionClick(PLAN_ACTIONS.moveSection);
  const taking = useActionClick(PLAN_ACTIONS.removeSection);
  const editButton = useOpenerFocus(editing);
  const fresh = useFresh(section.revision);
  const blocks = useMemo(() => parseBlocks(section.text), [section.text]);
  const name = place === null ? t("contractOpening") : plainWords(section.heading);
  const named = { projectId, planKey, heading: section.heading, revision: section.revision };
  const problem = moving.problem ?? taking.problem;
  /** What the shift does with a section it reads; null for one it does not. */
  const read = (): "gates" | "settings" | null => {
    if (section.reads !== true) return null;
    return isSameHeading(section.heading, GATES_HEADING) ? "gates" : "settings";
  };
  const use = read();
  return (
    <Paper p="md" radius="lg" className={classNames(surfaces.solid, fresh ? planItem.fresh : "")} data-testid="plan-section" data-heading={section.heading}>
      <Stack gap="sm">
        <Group justify="space-between" wrap="nowrap" align="flex-start">
          <Group gap="xs" miw={0}>
            <Text component="h3" fw={600} size="md" m={0} style={{ overflowWrap: "anywhere" }}>
              {place === null ? name : <InlineText text={section.heading} />}
            </Text>
            {use !== null && <Badge variant="light" tt="none">{t(`section.reads.${use}`)}</Badge>}
          </Group>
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
        </Group>
        {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
        {editing && <SectionForm projectId={projectId} planKey={planKey} part={place === null ? "opening" : "section"} section={section} taken={taken} onClose={() => { onEdit(false); }} />}
        {!editing && blocks.length === 0 && <Text size="sm" c="dimmed">{t("section.empty")}</Text>}
        {!editing && blocks.length > 0 && (
          <Spoiler maxHeight={TEXT_FOLD} showLabel={tCommon("longText.more")} hideLabel={tCommon("longText.less")}>
            <Text component="div" size="sm">
              <Blocks blocks={blocks} context={PROSE} />
            </Text>
          </Spoiler>
        )}
      </Stack>
      <ConfirmDialog opened={removing} title={t("section.deleteTitle", { heading: name })} body={t(use === null ? "section.loses.rules" : `section.loses.${use}`)} action={t("section.delete")} onClose={() => { setRemoving(false); }} onConfirm={() => { taking.send(named); }} />
    </Paper>
  );
};
