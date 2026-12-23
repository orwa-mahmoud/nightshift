import type { CatalogProblem } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, List, Stack, Text } from "@mantine/core";
import { withKeys } from "@shared/ui/keys";
import { useTranslation } from "react-i18next";
import { useProblemWords } from "./problem-words";

/** What an entry's text gets wrong, each with its line. */
export const ProblemList = ({ problems }: Readonly<{ problems: readonly CatalogProblem[] }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const wordsOf = useProblemWords();
  return (
    <List size="sm" mt="xs">
      {withKeys(problems, (problem) => `${String(problem.line)} ${problem.text}`).map(({ key, item: problem }) => (
        <List.Item key={key} data-testid="catalog-problem">
          {problem.line === null ? t("problems.whole") : t("problems.line", { line: problem.line })}: {wordsOf(problem.text)}
        </List.Item>
      ))}
    </List>
  );
};

/** An open entry that is broken: why it is not in the catalog. */
export const EntryProblems = ({ problems }: Readonly<{ problems: readonly CatalogProblem[] }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  if (problems.length === 0) return null;
  return (
    <Alert color="orange" variant="light" role="alert" data-testid="entry-problems">
      <Text size="sm">{t("problems.inEntry")}</Text>
      <ProblemList problems={problems} />
    </Alert>
  );
};

/** The entries the plugin could not read, each with what is wrong and where. */
export const Problems = ({ problems, onOpen }: Readonly<{ problems: readonly CatalogProblem[]; /** Opens an entry to be fixed; without it, the problems are only named. */ onOpen?: (key: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const wordsOf = useProblemWords();
  const brokenKeys = [...new Set(problems.flatMap((problem) => (problem.key === null ? [] : [problem.key])))];
  if (problems.length === 0) return null;
  return (
    <Alert color="orange" variant="light" title={brokenKeys.length > 0 ? t("problems.title", { count: brokenKeys.length }) : undefined} data-testid="catalog-problems">
      <Stack gap={6}>
        {withKeys(problems, (problem) => `${problem.location ?? problem.key ?? ""} ${String(problem.line)} ${problem.text}`).map(({ key, item: problem }) => (
          <Group key={key} gap="xs" wrap="wrap" data-testid="catalog-problem-row">
            <Text size="sm" style={{ overflowWrap: "anywhere" }}>
              <span dir="ltr">{problem.location ?? problem.key ?? ""}</span>
              {problem.line === null ? "" : ` · ${t("problems.line", { line: problem.line })}`}: {wordsOf(problem.text)}
            </Text>
            {problem.key !== null && onOpen !== undefined && (
              <Button size="compact-xs" variant="subtle" onClick={() => { if (problem.key !== null) onOpen(problem.key); }}>
                {t("problems.open")}
              </Button>
            )}
          </Group>
        ))}
      </Stack>
    </Alert>
  );
};
