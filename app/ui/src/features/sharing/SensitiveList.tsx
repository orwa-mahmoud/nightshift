import type { SensitiveKind, SensitivePath } from "@contracts/sharing";
import { NAMESPACES } from "@core/constants";
import { Badge, Group } from "@mantine/core";
import { Folded } from "@shared/ui/Folded";
import { ListRow, WrappedPath } from "@shared/ui/listed";
import { Part, type Where } from "@shared/ui/parts";
import { useTranslation } from "react-i18next";

/** The files of shifts at work, which matter least of what should not be shared. */
const LEAST_GRAVE: SensitiveKind = "runtime";

/** Paths that would be shared and should not be, each with what it is: secrets and the like before the files of a shift at work. */
export const SensitiveList = ({ paths, where, testId }: Readonly<{ paths: readonly SensitivePath[]; where: Where; testId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (paths.length === 0) return null;
  const gravestFirst = [...paths.filter((one) => one.kind !== LEAST_GRAVE), ...paths.filter((one) => one.kind === LEAST_GRAVE)];
  return (
    <Part title={t("sharing.sensitive")}>
      <Folded items={gravestFirst}>
        {(one) => (
          <ListRow key={one.path} testId={testId}>
            <Group gap="xs" wrap="wrap">
              <WrappedPath path={where(one.path)} />
              <Badge size="sm" color="red" variant="light" tt="none">
                {t(`sharing.sensitiveKinds.${one.kind}`)}
              </Badge>
            </Group>
          </ListRow>
        )}
      </Folded>
    </Part>
  );
};
