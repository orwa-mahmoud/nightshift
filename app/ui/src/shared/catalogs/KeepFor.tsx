import { CATALOG_SCOPES } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Box, Radio, Stack } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { ProjectSelect } from "./ProjectSelect";
import type { Keeping } from "./use-keeping";

const UNDER_RADIO = 28;

/** Asks whether a change is for every project of the person or for one only, and which one when the page is not a project's. */
export const KeepFor = ({ keeping: { scope, setScope, chosen, page } }: Readonly<{ keeping: Keeping }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  return (
    <Radio.Group label={t("keep.for")} value={scope} onChange={(value) => { setScope(value === CATALOG_SCOPES.team ? CATALOG_SCOPES.team : CATALOG_SCOPES.person); }} data-testid="keep-for">
      <Stack gap="xs" mt={6}>
        <Radio size="sm" value={CATALOG_SCOPES.person} label={t("keep.all")} description={t("keep.allSays")} />
        <Radio size="sm" value={CATALOG_SCOPES.team} label={t(page === null ? "keep.one" : "keep.this")} description={t("keep.oneSays")} />
        {scope === CATALOG_SCOPES.team && page === null && (
          <Box ps={UNDER_RADIO}>
            <ProjectSelect label={t("dialog.project")} chosen={chosen} />
          </Box>
        )}
      </Stack>
    </Radio.Group>
  );
};
