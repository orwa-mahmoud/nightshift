import type { PulledChange } from "@contracts/sharing";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Button, Checkbox, Group, Text } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Part, Row, type Where } from "./parts";

/** How much of a revision tells two of them apart on screen. */
const REVISION_SHOWN = 8;

const shortRevision = (revision: string): string => leftToRight(revision.slice(0, REVISION_SHOWN));

/** Pulled rules, plans and catalogs that changed since the person accepted them: data until accepted. */
export const PulledList = ({ pulled, where, busy, onAccept }: Readonly<{ pulled: readonly PulledChange[]; where: Where; busy: boolean; onAccept: (paths: readonly string[]) => void }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  const picked = chosen.filter((path) => pulled.some((one) => one.path === path));
  return (
    <Part title={t("sharing.pulled")}>
      {pulled.length === 0 ? (
        <Text size="sm" c="dimmed">
          {t("sharing.noPulled")}
        </Text>
      ) : (
        <>
          <Text size="sm">{t("sharing.pulledIntro")}</Text>
          {pulled.map((one) => (
            <Row key={one.path} testId="sharing-pulled">
              <Checkbox
                label={t("sharing.acceptPath", { path: leftToRight(where(one.path)) })}
                checked={picked.includes(one.path)}
                onChange={(event) => {
                  const on = event.currentTarget.checked;
                  setChosen((before) => (on ? [...before, one.path] : before.filter((path) => path !== one.path)));
                }}
              />
              <Text size="xs" c="dimmed">
                {t(`sharing.categories.${one.category}`)} · {t("sharing.revision", { revision: shortRevision(one.revision) })} · {one.accepted === null ? t("sharing.neverAccepted") : t("sharing.acceptedRevision", { revision: shortRevision(one.accepted) })}
              </Text>
            </Row>
          ))}
          <Group>
            <Button size="xs" loading={busy} disabled={picked.length === 0} onClick={() => { onAccept(picked); }}>
              {t("sharing.accept")}
            </Button>
          </Group>
        </>
      )}
    </Part>
  );
};
