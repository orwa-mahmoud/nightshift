import { OnwardArrow } from "@shared/ui/reading-arrows";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Stack, Text } from "@mantine/core";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { NamingList } from "./NamingList";
import { Folded } from "@shared/ui/Folded";
import { Part, PathText, Row, SensitiveList, type Where } from "./parts";
import { RoomPanel } from "./Room";
import { AppliedView, ChangeView } from "./SharingChange";
import { CategoryChoice } from "./CategoryChoice";
import type { SharingState } from "@contracts/sharing";
import { PulledList } from "./PulledList";
import { useSharingChanges } from "./use-sharing";

/** Links in shared records that lead where the others have nothing. */
const UnfollowableLinks = ({ links, where }: Readonly<{ links: SharingState["unfollowable"]; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (links.length === 0) return null;
  return (
    <Part title={t("sharing.unfollowable")}>
      <Folded items={links}>
        {(link) => (
          <Row key={`${link.from} ${link.to}`} testId="sharing-unfollowable">
            <Group gap="xs" wrap="wrap">
              <PathText path={where(link.from)} />
              <OnwardArrow size={16} />
              <PathText path={where(link.to)} />
            </Group>
            <Text size="sm" c="dimmed">
              {t(`sharing.why.${link.why}`)}
            </Text>
          </Row>
        )}
      </Folded>
    </Part>
  );
};

/** Shared files that Nightshift can write again by itself. */
const ReconstructableRecords = ({ paths, where }: Readonly<{ paths: readonly string[]; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (paths.length === 0) return null;
  return (
    <Part title={t("sharing.reconstructable")}>
      <Folded items={paths}>
        {(path) => (
          <Row key={path} testId="sharing-reconstructable">
            <PathText path={where(path)} />
          </Row>
      )}
      </Folded>
    </Part>
  );
};

/**
 * Classic Sharing: what the project shares through Git and what stays personal, a change previewed
 * before it is applied, the records that name the person's computer, the pulled instructions
 * waiting for acceptance, and the person's room.
 * Nothing here stages, untracks, commits, pushes or changes a remote.
 */
export const Sharing = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { sharing, where, naming, draft, choose, discard, preview, applied, accepted, cleaned, change, cleaning, accepting, showChange, applyChange, clean, accept } = useSharingChanges(projectId);
  const state = sharing.data;

  const namingList = (
    <>
      <NamingList naming={naming} where={where} busy={cleaning.isBusy} onClean={clean} />
      {cleaning.error !== null && <StateView state={{ kind: "failed", message: cleaning.error }} />}
      {cleaned && (
        <Alert color="teal" variant="light" role="status" data-testid="sharing-cleaned">
          {t("sharing.naming.cleaned")}
        </Alert>
      )}
    </>
  );

  return (
    <Section title={t("sharing.title")}>
      <Stack gap="md" data-testid="sharing">
        <Text size="sm" c="dimmed">
          {t("sharing.intro")}
        </Text>
        <QueryState isPending={sharing.isPending} error={sharing.error} hasData={state !== undefined} onRetry={() => void sharing.refetch()}>
          {state !== undefined && (
            <Stack gap="md">
              {state.repository === null ? (
                <Text size="sm">{t("sharing.noRepository")}</Text>
              ) : (
                <Text size="sm" data-testid="sharing-repository">
                  {t("sharing.repository")}: <PathText path={state.repository} />
                </Text>
              )}
              {state.solo && (
                <Text size="sm" data-testid="sharing-solo">
                  {t("sharing.solo")}
                </Text>
              )}
              {state.categories.map((category) => (
                <CategoryChoice key={category.category} category={category} state={state} draft={draft} where={where} disabled={change.isBusy} onChoose={choose} />
              ))}
              <Group gap="sm" wrap="wrap">
                <Text size="sm" data-testid="sharing-pending" {...(draft.length === 0 ? { c: "dimmed" } : {})}>
                  {draft.length === 0 ? t("sharing.noChange") : t("sharing.pending", { count: draft.length })}
                </Text>
                <Button variant="default" loading={change.previewing} disabled={draft.length === 0} onClick={showChange}>
                  {t("sharing.preview")}
                </Button>
                <Button variant="subtle" disabled={draft.length === 0} onClick={discard}>
                  {t("sharing.discard")}
                </Button>
              </Group>
              {change.error !== null && <StateView state={{ kind: "failed", message: change.error }} />}
              {preview !== null && (
                <Part title={t("sharing.change")}>
                  <ChangeView answer={preview.answer} where={where} />
                  {namingList}
                  <Group>
                    <Button loading={change.applying} onClick={() => { applyChange(preview.set); }}>
                      {t("sharing.apply")}
                    </Button>
                  </Group>
                </Part>
              )}
              {applied !== null && <AppliedView answer={applied} where={where} />}
              <SensitiveList testId="sharing-sensitive" paths={state.sensitive} where={where} />
              {preview === null && namingList}
              <UnfollowableLinks links={state.unfollowable} where={where} />
              <ReconstructableRecords paths={state.reconstructable} where={where} />
              {accepted && (
                <Alert color="teal" variant="light" role="status" data-testid="sharing-accepted">
                  {t("sharing.accepted")}
                </Alert>
              )}
              <PulledList pulled={state.pulled} where={where} busy={accepting.isBusy} onAccept={accept} />
              {accepting.error !== null && <StateView state={{ kind: "failed", message: accepting.error }} />}
            </Stack>
          )}
        </QueryState>
        <RoomPanel projectId={projectId} where={where} />
      </Stack>
    </Section>
  );
};
