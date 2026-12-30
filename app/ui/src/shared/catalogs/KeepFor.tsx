import { CATALOG_SCOPES } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Radio, Stack } from "@mantine/core";
import { useTranslation } from "react-i18next";
import type { Keeping } from "./use-keeping";

/** Asks whether a change made in a project is for every project of the person or for this one only. It asks nothing where every project shares the page. */
export const KeepFor = ({ keeping: { scope, setScope, asks } }: Readonly<{ keeping: Keeping }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  if (!asks) return null;
  return (
    <Radio.Group label={t("keep.for")} value={scope} onChange={(value) => { setScope(value === CATALOG_SCOPES.team ? CATALOG_SCOPES.team : CATALOG_SCOPES.person); }} data-testid="keep-for">
      <Stack gap="xs" mt={6}>
        <Radio size="sm" value={CATALOG_SCOPES.person} label={t("keep.all")} description={t("keep.allSays")} />
        <Radio size="sm" value={CATALOG_SCOPES.team} label={t("keep.this")} description={t("keep.oneSays")} />
      </Stack>
    </Radio.Group>
  );
};
