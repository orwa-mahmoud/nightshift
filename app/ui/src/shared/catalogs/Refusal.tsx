import { NAMESPACES } from "@core/constants";
import { Alert, Text } from "@mantine/core";
import { errorCodeOf } from "@shared/api/client";
import { useTranslation } from "react-i18next";
import { refusalOf } from "./api";
import { ProblemList } from "./Problems";

/**
 * Why a change to a catalog was not made, in the person's words: the reason the command gave, or
 * each thing the entry's text gets wrong with its line.
 */
export const Refusal = ({ error }: Readonly<{ error: unknown }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const { t: tCommon } = useTranslation();
  if (error === null || error === undefined) return null;
  const refusal = refusalOf(error);
  const problems = refusal?.problems ?? [];
  const code = errorCodeOf(error);
  return (
    <Alert color="red" variant="light" role="alert" data-testid="catalog-refusal">
      <Text size="sm">{refusal?.reason === undefined ? tCommon(`errors.${code}`) : t(`refused.${refusal.reason}`, { detail: refusal.detail ?? "" })}</Text>
      {problems.length > 0 && <ProblemList problems={problems} />}
    </Alert>
  );
};
