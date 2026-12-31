import type { Freed } from "@contracts/health";
import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text, UnstyledButton } from "@mantine/core";
import { freedBy, NOTHING_FREED, sumFreed } from "@shared/freed";
import { useFormat } from "@shared/format";
import { useViewParam } from "@shared/hooks/use-view-param";
import { pathInProject } from "@shared/projects/path-in-project";
import { useProjectStorage } from "@shared/projects/use-project-storage";
import { projectById, useProjects } from "@shared/projects/use-projects";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconEraser, IconHistory, IconStack2, type TablerIcon } from "@tabler/icons-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useCleanPreview } from "./api";
import classes from "./health.module.css";
import { Maintenance } from "./Maintenance";
import { Retention } from "./Retention";
import { useRetentionPreview } from "./retention-api";
import { freeableIn } from "./shift-room";
import { type Archiving, ShiftFolders, StorageOverview, useGives, useShiftRooms } from "./Storage";

/** What can be tidied, what frees most first. */
const PARTS = { folders: "folders", leftovers: "leftovers", history: "history" } as const;
type TidyPart = (typeof PARTS)[keyof typeof PARTS];
const PART_PARAM = "tidy";
const ICONS: Readonly<Record<TidyPart, TablerIcon>> = { [PARTS.folders]: IconStack2, [PARTS.leftovers]: IconEraser, [PARTS.history]: IconHistory };
const ICON = 18;

/** One part of tidying: what it is and how much it frees, which opens it below. */
const PartCard = ({ part, active, freeable, onOpen }: Readonly<{ part: TidyPart; active: boolean; /** The room it frees; undefined while it is read. */ freeable: Freed | undefined; onOpen: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const Icon = ICONS[part];
  const frees = (() => {
    if (freeable === undefined) return t("tidy.reading");
    return freeable.most === 0 ? t("tidy.nothing") : t("storage.frees", { size: format.freed(freeable) });
  })();
  return (
    <UnstyledButton className={classNames(classes.part, surfaces.glass)} data-active={active} aria-pressed={active} onClick={onOpen} data-testid="tidy-part" data-part={part}>
      <Stack gap={4}>
        <Group gap="xs" wrap="nowrap">
          <Icon size={ICON} aria-hidden />
          <Text size="sm" fw={600}>{t(`tidy.parts.${part}`)}</Text>
        </Group>
        <Text fw={600}>{frees}</Text>
        <Text size="xs" c="dimmed">{t(`tidy.says.${part}`)}</Text>
      </Stack>
    </UnstyledButton>
  );
};

/** Everything that gives room back, on one screen: the whole figure, what each part frees, and the part that is open. */
export const TidyUp = ({ projectId, archiving }: Readonly<{ projectId: string; archiving: Archiving }>) => {
  const [open, show] = useViewParam<TidyPart>(PART_PARAM, Object.values(PARTS));
  /** The part just pressed, to bring in sight: where the cards stand under each other it opens below the window. */
  const [pressed, setPressed] = useState<TidyPart | null>(null);
  const opened = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (pressed === null) return;
    setPressed(null);
    if (opened.current !== null && opened.current.getBoundingClientRect().top > window.innerHeight / 2) opened.current.scrollIntoView({ block: "start" });
  }, [pressed]);
  const projectPath = projectById(useProjects().data, projectId)?.path ?? null;
  const storage = useProjectStorage(projectId);
  const inFolders = freeableIn(useShiftRooms(projectId), useGives(projectId));
  const leftovers = useCleanPreview(projectId, null).data?.candidates;
  const history = useRetentionPreview(projectId).data?.candidates;
  const freeable: Readonly<Record<TidyPart, Freed | undefined>> = {
    [PARTS.folders]: storage.data === undefined ? undefined : inFolders,
    [PARTS.leftovers]: leftovers === undefined ? undefined : freedBy(leftovers),
    [PARTS.history]: history === undefined ? undefined : freedBy(history),
  };
  const all = sumFreed(Object.values(freeable).map((freed) => freed ?? NOTHING_FREED));
  return (
    <Stack gap="md">
      <StorageOverview projectId={projectId} freeable={all} />
      <div className={classes.parts}>
        {Object.values(PARTS).map((part) => <PartCard key={part} part={part} active={part === open} freeable={freeable[part]} onOpen={() => { show(part); setPressed(part); }} />)}
      </div>
      <div ref={opened}>
      {/* Each part loads at once and stays while another shows, so its actions stay reachable. */}
      <div hidden={open !== PARTS.folders}><ShiftFolders projectId={projectId} archiving={archiving} /></div>
      <div hidden={open !== PARTS.leftovers}><Maintenance projectId={projectId} /></div>
      <div hidden={open !== PARTS.history}><Retention projectId={projectId} where={(path) => pathInProject(projectPath, path)} /></div>
      </div>
    </Stack>
  );
};
