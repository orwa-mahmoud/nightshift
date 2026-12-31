import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Alert, Button, Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { Folded } from "@shared/ui/Folded";
import { StateView } from "@shared/ui/StateView";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { freedBy } from "@shared/freed";
import { Fold, Part, type Where } from "@shared/ui/parts";
import { useRetentionPreview } from "./retention-api";
import { useClick } from "@shared/catalog/use-click";
import { APPLY_KEY, EXPORT_KEY, RESTORE_KEY, useRetentionActions } from "./use-retention-actions";
import { AppliedView, CandidateView, ExportResult, KeptView, PathAction, PoliciesView, RestoreResult, StorageView } from "./RetentionViews";

/**
 * Historical retention: storage by category, what the policies would expire and why, what is kept and why,
 * export and restore, and removing exactly the candidates the person approved from a preview.
 * Looking changes nothing; nothing is ever removed from Git history.
 */
export const Retention = ({ projectId, where }: Readonly<{ projectId: string; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const { click, busy, error } = useClick();
  // Each says beside its own field why it did not run.
  const exporting = useClick();
  const restoring = useClick();
  const preview = useRetentionPreview(projectId);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  const [confirming, setConfirming] = useState(false);
  const candidates = preview.data?.candidates ?? [];
  const armed = preview.data?.armed ?? null;
  const paths = candidates.map((candidate) => candidate.path);
  const approved = candidates.filter((candidate) => chosen.includes(candidate.path));
  const unrecoverable = approved.filter((candidate) => !candidate.exported).length;
  const { applied, setApplied, exported, setExported, restored, setRestored } = useRetentionActions({ projectId, candidates, armed, onApplied: () => { setChosen([]); } });

  const apply = () => {
    setConfirming(false);
    setApplied(null);
    void click(APPLY_KEY, { projectId, paths: approved.map((candidate) => candidate.path) });
  };

  const exportTo = (dir: string) => {
    setExported(null);
    void exporting.click(EXPORT_KEY, approved.length === 0 ? { projectId, dir } : { projectId, dir, paths: approved.map((candidate) => candidate.path) });
  };

  return (
    <Section title={t("retention.title")}>
      <Stack gap="md" data-testid="retention">
        <Text size="sm" c="dimmed">
          {t("retention.intro")}
        </Text>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
        {applied !== null && <AppliedView applied={applied} where={where} />}
        <QueryState isPending={preview.isPending} error={preview.error} hasData={preview.data !== undefined} onRetry={() => void preview.refetch()}>
          {preview.data !== undefined && (
            <Stack gap="md">
              {armed !== null && (
                <Alert color="orange" variant="light" data-testid="retention-armed">
                  {t("retention.armed", { shift: leftToRight(armed) })}
                </Alert>
              )}
              <Part title={t("retention.candidates")}>
                <Text size="sm" data-testid="retention-summary">
                  {candidates.length === 0 ? t("retention.nothing") : t("retention.summary", { count: candidates.length, size: format.freed(freedBy(candidates)) })}
                </Text>
                {candidates.length > 0 && (
                  <Text size="sm" c="dimmed">
                    {t("retention.gitNote")}
                  </Text>
                )}
                {candidates.length > 0 && (
                  <Group gap="sm" wrap="wrap">
                    <Button color="red" loading={busy === APPLY_KEY} disabled={approved.length === 0 || armed !== null} onClick={() => { setConfirming(true); }}>
                      {t("retention.apply")}
                    </Button>
                    <Button variant="subtle" onClick={() => { setChosen(paths); }}>
                      {t("retention.approveAll")}
                    </Button>
                  </Group>
                )}
                <Folded items={candidates}>
                  {(candidate) => (
                  <CandidateView
                    key={candidate.path}
                    candidate={candidate}
                    where={where}
                    approved={chosen.includes(candidate.path)}
                    onApprove={(on) => { setChosen((before) => (on ? [...before, candidate.path] : before.filter((path) => path !== candidate.path))); }}
                  />
                  )}
                </Folded>
              </Part>
              <Fold title={t("retention.storage")}>
                <StorageView preview={preview.data} />
              </Fold>
              <Fold title={t("retention.rules")}>
                <PoliciesView preview={preview.data} />
                <KeptView preview={preview.data} where={where} />
              </Fold>
            </Stack>
          )}
        </QueryState>
        <Fold title={t("retention.exportRestore")}>
          <Part title={t("retention.export")}>
            <Text size="sm" c="dimmed">
              {t("retention.exportIntro")}
            </Text>
            {candidates.length === 0 ? (
              <Text size="sm">{t("retention.nothing")}</Text>
            ) : (
              <>
                <Text size="sm">{t(approved.length === 0 ? "retention.exportsAll" : "retention.exportsApproved")}</Text>
                <PathAction label={t("retention.exportDir")} hint={t("retention.exportHint")} button={t("retention.exportButton")} busy={exporting.busy !== null} onRun={exportTo} />
              </>
            )}
            {exporting.error !== null && <StateView state={{ kind: "failed", message: exporting.error }} />}
            {exported !== null && <ExportResult exported={exported} where={where} />}
          </Part>
          <Part title={t("retention.restore")}>
            <Text size="sm" c="dimmed">
              {t("retention.restoreIntro")}
            </Text>
            <PathAction label={t("retention.restoreArchive")} hint={t("retention.restoreHint")} button={t("retention.restoreButton")} busy={restoring.busy !== null} onRun={(archive) => { setRestored(null); void restoring.click(RESTORE_KEY, { projectId, archive }); }} />
            {restoring.error !== null && <StateView state={{ kind: "failed", message: restoring.error }} />}
            {restored !== null && <RestoreResult restored={restored} where={where} />}
          </Part>
        </Fold>
      </Stack>
      <ConfirmDialog opened={confirming} title={t("retention.confirmTitle", { count: approved.length, size: format.freed(freedBy(approved)) })} body={
        <Stack gap="sm">
          <Text size="sm">{t("retention.confirmBody")}</Text>
          {unrecoverable > 0 && (
            <Text size="sm" c="red" data-testid="retention-confirm-unrecoverable">
              {t("retention.confirmUnrecoverable", { count: unrecoverable })}
            </Text>
          )}
        </Stack>
      } action={t("retention.confirm")} onClose={() => { setConfirming(false); }} onConfirm={apply} />
    </Section>
  );
};
