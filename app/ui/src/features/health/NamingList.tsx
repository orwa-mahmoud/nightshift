import type { NamingRecord } from "@contracts/sharing";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Alert, Button, Checkbox, Group, Text } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Folded } from "@shared/ui/Folded";
import { ListRow, WrappedPath } from "@shared/ui/listed";
import { Part, type Where } from "./parts";

/** The records of `naming` that can be cleaned, by their paths. */
export const cleanable = (naming: readonly NamingRecord[]): string[] => naming.filter((one) => one.fixed === null).map((one) => one.path);

/** What names the person's computer in the records others get, and the person's choice of which to clean. Nothing shows when none does. */
export const NamingList = ({ naming, where, busy, onClean }: Readonly<{ naming: readonly NamingRecord[]; where: Where; busy: boolean; onClean: (paths: readonly string[]) => void }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  if (naming.length === 0) return null;
  const all = cleanable(naming);
  const picked = all.filter((path) => chosen.includes(path));
  const holds = (one: NamingRecord) =>
    [one.paths ? t("sharing.naming.path") : "", one.conversations > 0 ? t("sharing.naming.conversations", { count: one.conversations }) : ""].filter((part) => part !== "").join(" · ");
  return (
    <Part title={t("sharing.naming.title")}>
      <Alert color="orange" variant="light">{t("sharing.naming.intro")}</Alert>
      {all.length > 1 && (
        <Checkbox
          label={t("sharing.naming.all", { count: all.length })}
          checked={picked.length === all.length}
          indeterminate={picked.length > 0 && picked.length < all.length}
          onChange={(event) => { setChosen(event.currentTarget.checked ? all : []); }}
        />
      )}
      <Folded items={naming}>
        {(one) => (
          <ListRow key={one.path} testId="sharing-naming">
            {one.fixed === null ? (
              <Checkbox
                label={t("sharing.naming.choose", { path: leftToRight(where(one.path)) })}
                checked={picked.includes(one.path)}
                onChange={(event) => {
                  const on = event.currentTarget.checked;
                  setChosen(on ? [...picked, one.path] : picked.filter((path) => path !== one.path));
                }}
              />
            ) : (
              <WrappedPath path={where(one.path)} />
            )}
            <Text size="xs" c="dimmed">{holds(one)}</Text>
            {one.fixed !== null && <Text size="xs">{t(`sharing.naming.fixed.${one.fixed}`)}</Text>}
          </ListRow>
        )}
      </Folded>
      {all.length > 0 && (
        <Group>
          <Button size="xs" loading={busy} disabled={picked.length === 0} onClick={() => { onClean(picked); }}>
            {t("sharing.naming.clean")}
          </Button>
        </Group>
      )}
    </Part>
  );
};
