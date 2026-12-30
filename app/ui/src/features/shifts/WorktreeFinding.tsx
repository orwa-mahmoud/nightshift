import { NAMESPACES } from "@core/constants";
import { Code, Radio, Stack, Text } from "@mantine/core";
import { pathInProject } from "@shared/projects/path-in-project";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { Folded } from "@shared/ui/Folded";
import { WrappedPath } from "@shared/ui/listed";
import { RunningPrograms } from "@shared/worktrees/RunningPrograms";
import { useTranslation } from "react-i18next";
import { canGo, type Finding, programsOf } from "./worktree-findings";

const STAYS = "stays";
const GOES = "goes";

/** Why the folder stays when there is nothing to choose about it. */
const StaysAnyway = ({ finding }: Readonly<{ finding: Finding }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: health } = useTranslation(NAMESPACES.health);
  return (
    <Text size="sm">
      {t(finding.kept ? "archiving.worktree.staysSet" : "archiving.worktree.stays")}
      {!finding.kept && finding.stays !== null && <> {health(`worktrees.stays.${finding.stays}`)}</>}
    </Text>
  );
};

/** What was found in one worktree before its shift is archived, and what the person chooses about it. */
export const WorktreeFinding = ({ projectId, finding, stays, onChoose }: Readonly<{ projectId: string; finding: Finding; stays: boolean | undefined; onChoose: (stays: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const projectPath = projectById(useProjects().data, projectId)?.path ?? null;
  const { running, files, commits, path } = finding;
  const goes = [
    ...(programsOf(finding).length > 0 ? [t("archiving.worktree.shutDown")] : []),
    ...(files.length > 0 ? [t("archiving.worktree.deleteToo")] : []),
    ...(commits.length > 0 ? [t("archiving.worktree.toBranch")] : []),
  ].join(" · ");
  const chosen = stays === true ? STAYS : GOES;
  return (
    <Stack gap="sm" data-testid="worktree-finding">
      <WrappedPath path={pathInProject(projectPath, path)} />
      {running.length > 0 && (
        <Stack gap="xs">
          <Text size="sm">{t("archiving.worktree.runs")}</Text>
          <RunningPrograms projectId={projectId} running={running} asksFirst={false} />
        </Stack>
      )}
      {!finding.kept && files.length > 0 && (
        <Stack gap={2}>
          <Text size="sm">{t("archiving.worktree.files")}</Text>
          <Folded items={files}>{(file) => <WrappedPath key={file} path={file} />}</Folded>
        </Stack>
      )}
      {!finding.kept && commits.length > 0 && (
        <Stack gap={2}>
          <Text size="sm">{t("archiving.worktree.commits")}</Text>
          <Folded items={commits}>{({ commit, short, subject }) => <Text key={commit} size="sm" style={{ overflowWrap: "anywhere" }}><Code dir="ltr">{short}</Code> <bdi>{subject}</bdi></Text>}</Folded>
        </Stack>
      )}
      {canGo(finding) ? (
        <Radio.Group label={t("archiving.worktree.ask")} value={stays === undefined ? null : chosen} onChange={(value) => { onChoose(value === STAYS); }}>
          <Stack gap={6} mt={6}>
            <Radio size="sm" value={GOES} label={goes} />
            <Radio size="sm" value={STAYS} label={t("archiving.worktree.keep")} />
          </Stack>
        </Radio.Group>
      ) : (
        <StaysAnyway finding={finding} />
      )}
    </Stack>
  );
};
