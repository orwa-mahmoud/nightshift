import type { Draft } from "@contracts/drafts";
import { DRAFT_KINDS, DRAFT_STATES } from "@contracts/drafts";
import { ITEM_CLOSINGS } from "@contracts/punch-list";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Menu } from "@mantine/core";
import { IconArchive, IconArrowBackUp, IconBan, IconCheck, IconClipboardPlus, IconMessagePlus, IconPencil } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import type { Over } from "./DraftDialogs";
import { MoreMenu } from "./MoreMenu";

/** The ways to close a draft on the archived shift it came from. */
const CLOSINGS = [
  { closing: ITEM_CLOSINGS.alreadyDone, icon: IconCheck },
  { closing: ITEM_CLOSINGS.notNeeded, icon: IconBan },
] as const;

/** Something a draft's button starts: whether it runs for this draft now, and whether it can be started. */
export interface DraftWork {
  readonly busy: boolean;
  readonly blocked: boolean;
  readonly run: () => void;
}

interface DraftToolsProps {
  readonly draft: Draft;
  readonly workOut: DraftWork;
  readonly reopen: DraftWork;
  readonly onOver: (over: Over) => void;
}

/** What can be done with a draft where it is listed or read. */
export const DraftTools = ({ draft, workOut, reopen, onOver }: DraftToolsProps) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tShifts } = useTranslation(NAMESPACES.shifts);
  // One a plan took is worked there; any other from an archived shift can be closed on that shift.
  const closings = draft.archivedShift === null || draft.state === DRAFT_STATES.planned ? [] : CLOSINGS;
  const closingItems = closings.map(({ closing, icon: Icon }) => (
    <Menu.Item key={closing} leftSection={<Icon size={16} />} onClick={() => { onOver({ kind: "close", draft, closing }); }}>
      {tShifts(`closings.${closing}`)}
    </Menu.Item>
  ));
  if (draft.state !== DRAFT_STATES.open) {
    return (
      <Group gap={6} wrap="nowrap" onClick={(event) => { event.stopPropagation(); }}>
        <Button size="xs" variant="light" leftSection={<IconArrowBackUp size={14} />} loading={reopen.busy} onClick={reopen.run}>
          {t("actions.reopen")}
        </Button>
        {closingItems.length > 0 && <MoreMenu draft={draft}>{closingItems}</MoreMenu>}
      </Group>
    );
  }
  const plan = { icon: IconClipboardPlus, label: t("actions.toPlan"), blocked: false, busy: false, run: () => { onOver({ kind: "plan", drafts: [draft] }); } };
  const work = { icon: IconMessagePlus, label: t("actions.workOut"), ...workOut };
  // An idea is worked out before it is planned, so that comes first for it.
  const [first, second] = draft.kind === DRAFT_KINDS.idea ? [work, plan] : [plan, work];
  return (
    <Group gap={6} wrap="nowrap" onClick={(event) => { event.stopPropagation(); }}>
      <Button size="xs" variant="light" leftSection={<first.icon size={14} />} loading={first.busy} disabled={first.blocked} onClick={first.run}>
        {first.label}
      </Button>
      <MoreMenu draft={draft}>
        <Menu.Item leftSection={<IconPencil size={16} />} onClick={() => { onOver({ kind: "edit", draft }); }}>
          {t("actions.edit")}
        </Menu.Item>
        <Menu.Item leftSection={<second.icon size={16} />} disabled={second.blocked} onClick={second.run}>
          {second.label}
        </Menu.Item>
        <Menu.Item leftSection={<IconArchive size={16} />} onClick={() => { onOver({ kind: "drop", drafts: [draft] }); }}>
          {t("actions.drop")}
        </Menu.Item>
        {closingItems}
      </MoreMenu>
    </Group>
  );
};
