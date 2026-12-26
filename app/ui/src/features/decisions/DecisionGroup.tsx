import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text, Title, UnstyledButton } from "@mantine/core";
import { useFormat } from "@shared/format";
import { OpenArrow } from "@shared/ui/reading-arrows";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import styles from "./decisions.module.css";

/** One group of the list, open until its heading is pressed. The heading and how many it holds stay in sight while it is closed; a list that is not grouped has no title and no heading. */
export const DecisionGroup = ({ title, count, children }: Readonly<{ title: string | null; count: number; children: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const format = useFormat();
  const [open, setOpen] = useState(true);
  return (
    <Stack gap="xs" className={styles.cards} data-testid="decision-group" data-group={title ?? ""}>
      {title !== null && (
        <Title order={3} size="h5">
          <UnstyledButton fz="inherit" fw="inherit" lh="inherit" aria-expanded={open} onClick={() => { setOpen(!open); }}>
            <Group component="span" gap={6} wrap="nowrap">
              <OpenArrow open={open} size={16} />
              {title === "" ? t("group.unnamed") : <bdi>{title}</bdi>}
              <Text span c="dimmed" size="sm">{format.number(count)}</Text>
            </Group>
          </UnstyledButton>
        </Title>
      )}
      {open && children}
    </Stack>
  );
};
