import { Alert } from "@mantine/core";
import { useTranslation } from "react-i18next";
import type { useNamedRecord } from "./use-named-record";

/** Says over a list that the record a link names is not in it any more; `letGo` is what `useNamedRecord` answers with. */
export const NamedRecordGone = ({ letGo }: Readonly<{ letGo: ReturnType<typeof useNamedRecord> }>) => {
  const { t } = useTranslation();
  if (letGo === null) return null;
  return (
    <Alert color="gray" variant="light" role="status" withCloseButton closeButtonLabel={t("actions.close")} onClose={letGo} data-testid="named-record-gone">
      {t("record.namedGone")}
    </Alert>
  );
};
