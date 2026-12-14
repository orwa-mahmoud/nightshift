import { NAMESPACES } from "@core/constants";
import { Button, Code, Paper, Stack, Title } from "@mantine/core";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

/** A path, read left to right in every language, wrapped anywhere. */
export const PathText = ({ path }: Readonly<{ path: string }>) => (
  <Code dir="ltr" style={{ overflowWrap: "anywhere" }}>
    {path}
  </Code>
);

/** One listed thing, on its own bordered row. */
export const Row = ({ testId, children }: Readonly<{ testId: string; children: ReactNode }>) => (
  <Paper withBorder radius="md" p="sm" data-testid={testId}>
    <Stack gap={4}>{children}</Stack>
  </Paper>
);

/** A titled part of a section. */
export const Part = ({ title, children }: Readonly<{ title: string; children: ReactNode }>) => (
  <Stack gap="xs">
    <Title order={3} size="h6">
      {title}
    </Title>
    {children}
  </Stack>
);

/** How many rows a long list shows before the rest wait behind a click. */
const FOLDED_ROWS = 5;

/** A list's first rows, and the rest one click away; each rendered row carries its own key. */
export const Folded = <T,>({ items, children }: Readonly<{ items: readonly T[]; children: (item: T) => ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.common);
  const [all, setAll] = useState(false);
  const shown = all ? items : items.slice(0, FOLDED_ROWS);
  return (
    <>
      {shown.map(children)}
      {items.length > FOLDED_ROWS && (
        <Button variant="subtle" size="xs" style={{ alignSelf: "flex-start" }} onClick={() => { setAll((open) => !open); }}>
          {all ? t("longText.less") : t("longText.all", { count: items.length })}
        </Button>
      )}
    </>
  );
};
