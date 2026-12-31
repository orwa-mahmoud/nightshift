import { Button, Group, Paper, SimpleGrid, Skeleton, Stack, Text } from "@mantine/core";
import { classNames } from "@core/class-names";
import { SECOND_MS } from "@core/time";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import surfaces from "./surfaces.module.css";

/** One card's shape: its title, a line or two under it, and what stands at its foot. */
const CardShape = ({ wide }: Readonly<{ wide: boolean }>) => (
  <Paper p="md" radius="lg" className={classNames(surfaces.solid, surfaces.onPage)}>
    <Stack gap="sm">
      <Group gap={8} wrap="nowrap">
        <Skeleton height={18} circle />
        <Skeleton height={14} width={wide ? "70%" : "50%"} />
      </Group>
      <Skeleton height={10} width="90%" />
      <Skeleton height={10} width={wide ? "45%" : "65%"} />
    </Stack>
  </Paper>
);

/** A list's cards before they are read, in the places they will take. */
export const CardsSkeleton = ({ cards = 3 }: Readonly<{ cards?: number }>) => {
  const { t } = useTranslation();
  return (
    <SimpleGrid type="container" cols={{ base: 1, "560px": 2, "860px": 3, "1160px": 4 }} spacing="sm" aria-busy="true" aria-label={t("states.loading")}>
      {Array.from({ length: cards }, (_, index) => (
        <CardShape key={index} wide={index % 2 === 0} />
      ))}
    </SimpleGrid>
  );
};

const CARDS_OF_A_PAGE = 8;
/** How long a page's code may take before the person is told, and offered a fresh start. */
const SLOW_AFTER_MS = 8 * SECOND_MS;

/** A page while its code is fetched: the frame stands around it, and a wait that drags on says so. */
export const PageSkeleton = () => {
  const { t } = useTranslation();
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => { setSlow(true); }, SLOW_AFTER_MS);
    return () => { clearTimeout(timer); };
  }, []);
  return (
    <Stack gap="md">
      {slow && (
        <Group gap="sm" role="status">
          <Text size="sm">{t("states.slow")}</Text>
          <Button size="xs" variant="light" onClick={() => { window.location.reload(); }}>
            {t("actions.retry")}
          </Button>
        </Group>
      )}
      <CardsSkeleton cards={CARDS_OF_A_PAGE} />
    </Stack>
  );
};
