import { OnwardArrow } from "@shared/ui/reading-arrows";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Stack, Text } from "@mantine/core";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { HeldInView } from "@shared/ui/HeldInView";
import { StateView } from "@shared/ui/StateView";
import { IconLock, IconUsers } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { NamingList } from "./NamingList";
import { SecretList } from "./SecretList";
import { Folded } from "@shared/ui/Folded";
import { ListRow, WrappedPath } from "@shared/ui/listed";
import { Fold, Part, type Where } from "@shared/ui/parts";
import { SensitiveList } from "./SensitiveList";
import { RoomPanel } from "./Room";
import { AppliedView, ChangeView } from "./SharingChange";
import { CategoryChoice } from "./CategoryChoice";
import type { SharingState } from "@contracts/sharing";
import { PulledList } from "./PulledList";
import classes from "./sharing.module.css";
import { useSharingChanges } from "./use-sharing";

const ICON = 18;

/** Links in shared records that lead where the others have nothing. */
const UnfollowableLinks = ({ links, where }: Readonly<{ links: SharingState["unfollowable"]; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (links.length === 0) return null;
  return (
    <Part title={t("sharing.unfollowable")}>
      <Folded items={links}>
        {(link) => (
          <ListRow key={`${link.from} ${link.to}`} testId="sharing-unfollowable">
            <Group gap="xs" wrap="wrap">
              <WrappedPath path={where(link.from)} />
              <OnwardArrow size={16} />
              <WrappedPath path={where(link.to)} />
            </Group>
            <Text size="sm" c="dimmed">
              {t(`sharing.why.${link.why}`)}
            </Text>
          </ListRow>
        )}
      </Folded>
    </Part>
  );
};

/** Shared files of one kind, a path on each row; nothing when there are none. */
const SharedFiles = ({ title, paths, where, testId }: Readonly<{ title: string; paths: readonly string[]; where: Where; testId: string }>) => {
  if (paths.length === 0) return null;
  return (
    <Part title={title}>
      <Folded items={paths}>
        {(path) => (
          <ListRow key={path} testId={testId}>
            <WrappedPath path={where(path)} />
          </ListRow>
      )}
      </Folded>
    </Part>
  );
};

/** Who has the project's records now: the person alone, or everybody who gets the repository that holds them. */
const WhoHasThem = ({ state }: Readonly<{ state: SharingState }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (state.repository === null) {
    return (
      <Alert color="gray" variant="light" icon={<IconLock size={ICON} />} title={t("sharing.onlyYou")} data-testid="sharing-only-you">
        {t("sharing.noRepository")}
      </Alert>
    );
  }
  return (
    <Alert color="blue" variant="light" icon={<IconUsers size={ICON} />} title={t("sharing.throughGit")}>
      <Text size="sm">{t("sharing.how")}</Text>
      <Text size="sm" data-testid="sharing-repository">
        {t("sharing.repository")}: <WrappedPath path={state.repository} />
      </Text>
      {state.solo && (
        <Text size="sm" data-testid="sharing-solo">
          {t("sharing.solo")}
        </Text>
      )}
    </Alert>
  );
};

/**
 * What the people who work on the project with the person get of its records, and what stays theirs
 * alone: a choice for each kind, previewed before it is applied, what to look at before a push, what
 * others changed, and the person's private folder.
 * Nothing here stages, untracks, commits, pushes or changes a remote.
 */
export const Sharing = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { sharing, where, naming, secrets, draft, choose, discard, preview, applied, cleaned, change, cleaning, showChange, applyChange, clean } = useSharingChanges(projectId);
  const state = sharing.data;

  const toClean = (
    <>
      {state?.secretProblem != null && <Alert color="red" variant="light" title={t("sharing.secrets.problem")}>{state.secretProblem}</Alert>}
      <SecretList projectId={projectId} secrets={secrets} where={where} busy={cleaning.isBusy} onClean={clean} />
      <NamingList naming={naming} where={where} busy={cleaning.isBusy} onClean={clean} />
      {cleaning.error !== null && <StateView state={{ kind: "failed", message: cleaning.error }} />}
      {cleaned && (
        <Alert color="teal" variant="light" role="status" data-testid="sharing-cleaned">
          {t("sharing.naming.cleaned")}
        </Alert>
      )}
    </>
  );

  /** The choices, and the change they make once it is previewed. */
  const choices = (now: SharingState) => (
    <Stack gap="md">
      <div className={classes.kinds}>
        {now.categories.map((category) => (
          <CategoryChoice key={category.category} category={category} state={now} draft={draft} where={where} disabled={change.isBusy} onChoose={choose} />
        ))}
      </div>
      <HeldInView>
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
      </HeldInView>
      {change.error !== null && <StateView state={{ kind: "failed", message: change.error }} />}
      {preview !== null && (
        <Part title={t("sharing.change")}>
          <Group>
            <Button loading={change.applying} onClick={() => { applyChange(preview.set); }}>
              {t("sharing.apply")}
            </Button>
          </Group>
          <ChangeView projectId={projectId} answer={preview.answer} where={where} />
          {toClean}
        </Part>
      )}
      {applied !== null && <AppliedView projectId={projectId} answer={applied} where={where} />}
    </Stack>
  );

  /** What to put right before the records reach others. */
  const toPutRight = (now: SharingState) => (
    <>
      <SensitiveList testId="sharing-sensitive" paths={now.sensitive} where={where} />
      {preview === null && toClean}
      <UnfollowableLinks links={now.unfollowable} where={where} />
    </>
  );

  /** What the choices leave with the person, or let others rebuild. */
  const restOfFiles = (now: SharingState) => (
    <>
      <SharedFiles title={t("sharing.own")} paths={now.own ?? []} where={where} testId="sharing-own" />
      <SharedFiles title={t("sharing.reconstructable")} paths={now.reconstructable} where={where} testId="sharing-reconstructable" />
      <Text size="sm" c="dimmed">{t("sharing.staysYours")} {t("sharing.secrets.mayMiss")}</Text>
    </>
  );

  return (
    <Stack gap="md" data-testid="sharing">
      <Section title={t("sharing.title")}>
        <Stack gap="md">
          <Text size="sm" c="dimmed">
            {t("sharing.intro")}
          </Text>
          <QueryState isPending={sharing.isPending} error={sharing.error} hasData={state !== undefined} onRetry={() => void sharing.refetch()}>
            {state !== undefined && (
              <Stack gap="md">
                <WhoHasThem state={state} />
                {/* With nobody to share with, all of it waits: it counts once a repository holds the records. */}
                {state.repository === null ? (
                  <Fold title={t("sharing.later")}>
                    {toPutRight(state)}
                    {choices(state)}
                    {restOfFiles(state)}
                  </Fold>
                ) : (
                  <>
                    {toPutRight(state)}
                    {choices(state)}
                    {restOfFiles(state)}
                    <PulledList pulled={state.pulled} where={where} />
                  </>
                )}
              </Stack>
            )}
          </QueryState>
        </Stack>
      </Section>
      <Section title={t("room.title")}>
        <RoomPanel projectId={projectId} where={where} />
      </Section>
    </Stack>
  );
};
