import type { SharingChangeAnswer } from "@contracts/sharing";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Alert, Code, Group, Stack, Text } from "@mantine/core";
import { Trans, useTranslation } from "react-i18next";
import { Folded } from "@shared/ui/Folded";
import { WrappedPath } from "@shared/ui/listed";
import { Fold, Part, type Where } from "@shared/ui/parts";
import { SensitiveList } from "./SensitiveList";
import { SignOffer } from "./SignOffer";
import { TakeOutOfGit } from "./TakeOutOfGit";

/** Paths, one per row, or a quiet "none". */
const PathList = ({ paths, where, testId }: Readonly<{ paths: readonly string[]; where: Where; testId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (paths.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        {t("sharing.nothing")}
      </Text>
    );
  }
  return (
    <Stack gap={4}>
      <Folded items={paths}>
        {(path) => (
          <Group key={path} data-testid={testId}>
            <WrappedPath path={where(path)} />
          </Group>
        )}
      </Folded>
    </Stack>
  );
};

/** A managed ignore block, as lines. */
const Block = ({ title, lines }: Readonly<{ title: string; lines: readonly string[] }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return (
    <Stack gap={2}>
      <Text size="xs" c="dimmed">
        {title}
      </Text>
      <Code block dir="ltr">
        {lines.length === 0 ? t("sharing.emptyBlock") : lines.join("\n")}
      </Code>
    </Stack>
  );
};

/** What the person chose to share and Git still leaves out, with the line that does it when one leaves out the whole folder. */
const Unshareable = ({ answer: { unshareable, leftOutBy }, where }: Readonly<{ answer: SharingChangeAnswer; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (unshareable.length === 0) return null;
  return (
    <Alert color="yellow" variant="light" title={t("sharing.unshareable")} data-testid="sharing-unshareable">
      <Stack gap="xs">
        <PathList paths={unshareable} where={where} testId="sharing-unshareable-path" />
        <Text size="sm">
          {leftOutBy === null ? t("sharing.unshareableNote") : <Trans t={t} i18nKey="sharing.leftOutBy" values={{ line: leftToRight(leftOutBy.line), file: leftToRight(leftOutBy.file) }} components={{ code: <Code /> }} />}
        </Text>
      </Stack>
    </Alert>
  );
};

/** What a change would do, or did: what it shares and keeps, what Git still holds, and the managed block before and after. */
export const ChangeView = ({ projectId, answer, where }: Readonly<{ projectId: string; answer: SharingChangeAnswer; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return (
    <Stack gap="sm" data-testid="sharing-change">
      <Part title={t("sharing.willShare")}>
        <PathList paths={answer.sharing} where={where} testId="sharing-will-share" />
      </Part>
      <Part title={t("sharing.willKeep")}>
        <PathList paths={answer.keeping} where={where} testId="sharing-will-keep" />
      </Part>
      {answer.stillTracked.length > 0 && (
        <Alert color="orange" variant="light" title={t("sharing.stillTracked")} data-testid="sharing-still-tracked">
          <Stack gap="xs">
            <PathList paths={answer.stillTracked} where={where} testId="sharing-tracked" />
            <Text size="sm">{t("sharing.stillTrackedNote")}</Text>
            <TakeOutOfGit projectId={projectId} files={answer.stillTracked} />
          </Stack>
        </Alert>
      )}
      <Unshareable answer={answer} where={where} />
      <SensitiveList testId="sharing-sensitive" paths={answer.sensitive} where={where} />
      <Fold title={t("sharing.managed")}>
        <Group grow align="flex-start">
          <Block title={t("sharing.managedBefore")} lines={answer.managedBefore} />
          <Block title={t("sharing.managedAfter")} lines={answer.managedAfter} />
        </Group>
      </Fold>
    </Stack>
  );
};

/** What an apply left in the index: tracked files the change did not choose to share. */
export const AppliedView = ({ projectId, answer, where }: Readonly<{ projectId: string; answer: SharingChangeAnswer; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return (
    <Stack gap="xs" data-testid="sharing-applied">
      <Alert color="teal" variant="light" role="status">
        {t("sharing.applied")}
      </Alert>
      <Unshareable answer={answer} where={where} />
      {answer.unexpected.length === 0 ? (
        <Text size="sm" c="dimmed">
          {t("sharing.noUnexpected")}
        </Text>
      ) : (
        <Alert color="orange" variant="light" title={t("sharing.unexpected")} data-testid="sharing-unexpected">
          <Stack gap="xs">
            <PathList paths={answer.unexpected} where={where} testId="sharing-unexpected-path" />
            <Text size="sm">{t("sharing.unexpectedNote")}</Text>
            <TakeOutOfGit projectId={projectId} files={answer.unexpected} />
          </Stack>
        </Alert>
      )}
      <SensitiveList testId="sharing-sensitive" paths={answer.sensitive} where={where} />
      {answer.offerSigning === true && <SignOffer projectId={projectId} />}
    </Stack>
  );
};
