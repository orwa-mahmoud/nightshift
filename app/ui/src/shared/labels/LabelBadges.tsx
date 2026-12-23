import type { LabelsResponse } from "@contracts/drafts";
import { Badge, Group, Menu, Tooltip, UnstyledButton } from "@mantine/core";
import { IconCheck, IconFlag } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { labelChoices, labelColour, labelName } from "./use-labels";

const FLAG = 10;

/** A priority in the list that changes it: its colour as a flag, its name, and which one is set. */
const PriorityMenu = ({ labels, priority, onPick, children }: Readonly<{ labels: LabelsResponse; priority: string | null; onPick: (key: string) => void; children: ReactNode }>) => {
  const { t } = useTranslation();
  return (
    <Menu position="bottom-start" withinPortal>
      <Tooltip label={t("labels.set")} openDelay={300} disabled={priority !== null}>
        <Menu.Target>{children}</Menu.Target>
      </Tooltip>
      <Menu.Dropdown onClick={(event) => { event.stopPropagation(); }}>
        <Menu.Label>{t("labels.priority")}</Menu.Label>
        {labelChoices(labels.priorities, priority === null ? [] : [priority]).map((choice) => (
          <Menu.Item key={choice.value} leftSection={<IconFlag size={14} color={`var(--mantine-color-${labelColour(labels.priorities, choice.value)}-filled, ${labelColour(labels.priorities, choice.value)})`} />} rightSection={choice.value === priority ? <IconCheck size={14} /> : null} onClick={() => { onPick(choice.value); }}>
            {choice.label}
          </Menu.Item>
        ))}
        {priority !== null && <Menu.Item onClick={() => { onPick(""); }}>{t("labels.none")}</Menu.Item>}
      </Menu.Dropdown>
    </Menu>
  );
};

/**
 * A record's priority and tags as small badges, each by its name; the colour only repeats what the
 * word says. With `onPriority` the priority is a button that changes it where it stands.
 */
export const LabelBadges = ({ labels, priority, tags, onPriority }: Readonly<{ labels: LabelsResponse; priority: string | null; tags: readonly string[]; onPriority?: ((key: string) => void) | undefined }>) => {
  const { t } = useTranslation();
  if (priority === null && tags.length === 0 && (onPriority === undefined || labels.priorities.length === 0)) return null;
  const name = priority === null ? "" : labelName(labels.priorities, priority);
  const badge = priority === null ? null : (
    <Badge size="sm" variant="light" color={labelColour(labels.priorities, priority)} leftSection={<IconFlag size={FLAG} />} style={onPriority === undefined ? {} : { cursor: "pointer" }} data-priority={priority}>
      {name}
    </Badge>
  );
  return (
    <Group gap={4} data-testid="labels" style={{ position: "relative", zIndex: 1, width: "fit-content" }}>
      {onPriority === undefined && badge}
      {onPriority !== undefined && (
        <PriorityMenu labels={labels} priority={priority} onPick={onPriority}>
          {badge === null ? (
            <UnstyledButton aria-label={t("labels.set")} onClick={(event) => { event.stopPropagation(); }} style={{ lineHeight: 1 }}>
              <Badge size="sm" variant="default" color="gray" leftSection={<IconFlag size={FLAG} />} style={{ cursor: "pointer" }}>
                {t("labels.noPriority")}
              </Badge>
            </UnstyledButton>
          ) : (
            <UnstyledButton aria-label={t("labels.change", { name })} onClick={(event) => { event.stopPropagation(); }} style={{ lineHeight: 1 }}>
              {badge}
            </UnstyledButton>
          )}
        </PriorityMenu>
      )}
      {tags.map((tag) => (
        <Badge key={tag} size="sm" variant="outline" color={labelColour(labels.tags, tag)} data-tag={tag}>
          {labelName(labels.tags, tag)}
        </Badge>
      ))}
    </Group>
  );
};
