import { QUERY_KEYS } from "@core/constants";
import { Box, Code, ScrollArea, Skeleton, Stack, Text, UnstyledButton, useComputedColorScheme, useMantineTheme } from "@mantine/core";
import { useDisclosure } from "@mantine/hooks";
import { useQuery } from "@tanstack/react-query";
import { Dialog } from "@shared/ui/Dialog";
import { useTranslation } from "react-i18next";
import classes from "./diagram.module.css";
import { drawDiagram } from "./draw-diagram";

/** A record's text as it was written. */
export const Source = ({ text }: Readonly<{ text: string }>) => (
  <Code block dir="ltr" style={{ whiteSpace: "pre-wrap" }}>
    {text}
  </Code>
);

/** A Mermaid diagram, drawn; pressing it opens it at its full size. One that cannot be drawn shows its source and says so. */
export const Diagram = ({ text }: Readonly<{ text: string }>) => {
  const { t } = useTranslation();
  const theme = useMantineTheme();
  const dark = useComputedColorScheme() === "dark";
  const [opened, { open, close }] = useDisclosure(false);
  const drawing = useQuery({
    queryKey: QUERY_KEYS.diagram(text, dark, theme.colors[theme.primaryColor]?.join() ?? theme.primaryColor),
    queryFn: () => drawDiagram(text, theme, dark),
    staleTime: Infinity,
    retry: false,
  });
  if (drawing.isPending) return <Skeleton height={180} radius="md" aria-label={t("states.loading")} />;
  if (drawing.data === undefined) {
    return (
      <Stack gap={6}>
        <Text size="sm" c="dimmed" role="note">{t("diagram.failed")}</Text>
        <Source text={text} />
      </Stack>
    );
  }
  const { src, width } = drawing.data;
  return (
    <>
      <UnstyledButton className={classes.frame} data-diagram onClick={open} aria-label={t("diagram.open")}>
        <img className={classes.picture} src={src} alt={t("diagram.alt")} />
      </UnstyledButton>
      <Dialog opened={opened} onClose={close} title={t("diagram.alt")} fullScreen>
        <ScrollArea>
          <Box component="img" className={classes.whole} __vars={{ "--drawn-width": `${String(width)}px` }} src={src} alt={t("diagram.alt")} />
        </ScrollArea>
      </Dialog>
    </>
  );
};
