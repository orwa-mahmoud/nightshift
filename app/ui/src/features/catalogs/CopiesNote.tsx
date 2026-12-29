import { COPY_FATES } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Stack, Text } from "@mantine/core";
import { useCatalogCopies } from "@shared/catalogs/api";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { CopiesDialog } from "./CopiesDialog";

/** Names the copies projects hold that the one set for every project makes unneeded, and offers to take them out. */
export const CopiesNote = () => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const held = useCatalogCopies().data?.copies ?? [];
  const [cleaning, setCleaning] = useState(false);
  const count = held.filter(({ fate }) => fate !== COPY_FATES.own).length;
  if (count === 0) return null;
  return (
    <>
      <Alert color="blue" variant="light" title={t("copies.found", { count })} data-testid="copies-found">
        <Stack gap="sm" align="flex-start">
          <Text size="sm">{t("copies.foundSays")}</Text>
          <Button size="xs" variant="light" onClick={() => { setCleaning(true); }}>{t("copies.look")}</Button>
        </Stack>
      </Alert>
      {cleaning && <CopiesDialog copies={held} onClose={() => { setCleaning(false); }} />}
    </>
  );
};
