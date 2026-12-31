import { seatText } from "@contracts/agents";
import type { OldCopy, UpdatesReport } from "@contracts/updates";
import { Button, Group, Stack, Text } from "@mantine/core";
import { FixSteps, FIXES } from "@shared/agents/FixSteps";
import { useClicksOn } from "@shared/catalog/use-clicks-on";
import { StateView } from "@shared/ui/StateView";
import type { ReactNode } from "react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { UPDATE_ACTIONS } from "./use-updates";

/** What tells one copy from another: its agent, and the account it is in. */
const keyOf = ({ host, connection }: OldCopy): string => seatText({ host, ...(connection === null ? {} : { connection }) });

/** One thing to update: what it is, a line about it, and its button. */
const Row = ({ name, line, children }: Readonly<{ name: string; line: string; children?: ReactNode }>) => (
  <Group justify="space-between" wrap="nowrap" gap="md" data-testid="update">
    <div style={{ minWidth: 0 }}>
      <Text size="sm" fw={600}>
        {name}
      </Text>
      <Text size="sm" c="dimmed">
        {line}
      </Text>
    </div>
    {children}
  </Group>
);

/** Why an update did not work, under the row it belongs to. */
const Failure = ({ message }: Readonly<{ message: string | null }>) => (message === null ? null : <StateView state={{ kind: "failed", message }} />);

const reload = (): void => {
  window.location.reload();
};

/** Everything that can be updated, each with the one click that does it. */
export const UpdateList = ({ report, onUpdated = reload }: Readonly<{ report: UpdatesReport; onUpdated?: () => void }>) => {
  const { t } = useTranslation();
  // Two installs at once could write the same files, so one waits for the other.
  const { click, of } = useClicksOn("updates", "updates");
  const screens = of(UPDATE_ACTIONS.screens);
  /** The agents updated from this list; they leave the report once they are. */
  const [updated, setUpdated] = useState<readonly OldCopy[]>([]);
  const { ready, version } = report.screens;
  const { newest, old } = report.plugin;

  const updateCopy = (copy: OldCopy) => {
    void click(keyOf(copy), UPDATE_ACTIONS.plugin, { host: copy.host, ...(copy.connection === null ? {} : { connection: copy.connection }) }).then((ran) => { if (ran) setUpdated((all) => [...all, copy]); });
  };

  if (ready === null && old.length === 0 && updated.length === 0) return null;
  return (
    <Stack gap="md">
      {ready !== null && (
        <Row name={t("updates.screens.name")} line={version === null ? t("updates.screens.first", { newest: ready }) : t("updates.screens.line", { newest: ready, version })}>
          <Button size="xs" style={{ flex: "none" }} loading={screens.busy !== null} onClick={() => { void click(UPDATE_ACTIONS.screens, UPDATE_ACTIONS.screens, {}).then((ran) => { if (ran) onUpdated(); }); }}>
            {t("updates.screens.update")}
          </Button>
        </Row>
      )}
      <Failure message={screens.error} />
      {old.map((copy) => (
        <Stack key={keyOf(copy)} gap="xs">
          <Row
            name={t("updates.plugin.name", { agent: copy.title })}
            line={[t("updates.plugin.line", { newest, version: copy.version }), ...(copy.updatable ? [] : [t("updates.plugin.manual", { agent: copy.title })])].join(" ")}
          >
            {copy.updatable && (
              <Button size="xs" style={{ flex: "none" }} loading={of(keyOf(copy)).busy !== null} onClick={() => { updateCopy(copy); }}>
                {t("updates.plugin.update")}
              </Button>
            )}
          </Row>
          {!copy.updatable && <FixSteps fix={FIXES.update} host={copy.host} />}
          <Failure message={of(keyOf(copy)).error} />
        </Stack>
      ))}
      {updated.map((copy) => (
        <Stack key={keyOf(copy)} gap="xs">
          <Text size="sm" role="status">
            {t("updates.plugin.done", { agent: copy.title })}
          </Text>
          <FixSteps fix={FIXES.updated} host={copy.host} />
        </Stack>
      ))}
    </Stack>
  );
};
