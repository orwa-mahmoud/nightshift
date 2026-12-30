import type { PulledChange } from "@contracts/sharing";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { ListRow, WrappedPath } from "@shared/ui/listed";
import { Part, type Where } from "@shared/ui/parts";

/** How much of a revision tells two of them apart on screen. */
const REVISION_SHOWN = 8;

const shortRevision = (revision: string): string => leftToRight(revision.slice(0, REVISION_SHOWN));

/** The shared rules, plans and catalogs that others wrote or changed since the person's last start here. */
export const PulledList = ({ pulled, where }: Readonly<{ pulled: readonly PulledChange[]; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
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
            <ListRow key={one.path} testId="sharing-pulled">
              <WrappedPath path={where(one.path)} />
              <Text size="xs" c="dimmed">
                {t(`sharing.categories.${one.category}`)} · {t("sharing.revision", { revision: shortRevision(one.revision) })} · {one.before === null ? t("sharing.newRevision") : t("sharing.beforeRevision", { revision: shortRevision(one.before) })}
              </Text>
            </ListRow>
          ))}
        </>
      )}
    </Part>
  );
};
