import { NAMESPACES } from "@core/constants";
import { Alert, List, Text } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { useTranslation } from "react-i18next";
import { refusalOf } from "./api";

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
  const code = error instanceof ApiError ? error.code : "internal";
  return (
    <Alert color="red" variant="light" role="alert" data-testid="catalog-refusal">
      <Text size="sm">{refusal?.reason === undefined ? tCommon(`errors.${code}`) : t(`refused.${refusal.reason}`, { detail: refusal.detail ?? "" })}</Text>
      {problems.length > 0 && (
        <List size="sm" mt="xs">
          {problems.map((problem, index) => (
            <List.Item key={index} data-testid="catalog-problem">
              {problem.line === null ? t("problems.whole") : t("problems.line", { line: problem.line })}: {problem.text}
            </List.Item>
          ))}
        </List>
      )}
    </Alert>
  );
};
