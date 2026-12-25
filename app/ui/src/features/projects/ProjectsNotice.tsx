import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Group, Text } from "@mantine/core";
import { AGENTS_PAGE_PATHS } from "@shared/agents/paths";
import { usePathInWords } from "@shared/projects/use-shown-path";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import type { Removed } from "./RemoveProjectDialog";

/** What the page says after something was done: in green that it was, in yellow what it still needs, in red what was not. */
const NOTICES = {
  added: { color: "teal", words: "add.added" },
  settingUp: { color: "teal", words: "add.settingUp" },
  setUpDone: { color: "teal", words: "add.setUpDone" },
  needsPlugin: { color: "yellow", words: "add.needsPlugin" },
  notAdded: { color: "red", words: "add.notAdded" },
  removed: { color: "teal", words: "removal.removed" },
  purged: { color: "teal", words: "removal.purged" },
} as const;

export interface Notice {
  readonly kind: keyof typeof NOTICES;
  readonly name: string;
  /** The folder that was deleted. */
  readonly folder?: string;
}

export const removedNotice = ({ name, deleted }: Removed): Notice => (deleted === null ? { kind: "removed", name } : { kind: "purged", name, folder: deleted });

/** Given as the `ref` of a notice: what was done to a project far down the list is said where the person looks. */
const bringIntoView = (notice: HTMLElement | null): void => { notice?.scrollIntoView({ block: "center" }); };

/** What came of the last thing done on the projects page, until it is closed. */
export const ProjectsNotice = ({ notice: { kind, name, folder }, onClose }: Readonly<{ notice: Notice; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const written = usePathInWords();
  return (
    <Alert ref={bringIntoView} color={NOTICES[kind].color} role="status" variant="light" withCloseButton onClose={onClose} data-testid="projects-notice">
      <Group gap="xs">
        <Text size="sm" style={{ overflowWrap: "anywhere" }}>{t(NOTICES[kind].words, { name, folder: folder === undefined ? undefined : written(folder) })}</Text>
        {kind === "needsPlugin" && (
          <Anchor component={Link} to={AGENTS_PAGE_PATHS.all} size="sm">
            {t("add.toAgents")}
          </Anchor>
        )}
      </Group>
    </Alert>
  );
};
