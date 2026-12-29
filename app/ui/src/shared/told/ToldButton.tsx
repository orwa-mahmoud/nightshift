import { NAMESPACES } from "@core/constants";
import { ActionIcon, Button, Tooltip } from "@mantine/core";
import { IconListDetails } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { ToldOf } from "./api";
import { ToldDialog } from "./ToldDialog";

const ICON = 16;

/** Opens the list of what an agent was told: an icon beside a conversation's other ones, else a button with its words. */
export const ToldButton = ({ of, compact = false }: Readonly<{ of: ToldOf; compact?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const [opened, setOpened] = useState(false);
  const open = () => { setOpened(true); };
  return (
    <>
      {compact ? (
        <Tooltip label={t("open")}>
          <ActionIcon variant="subtle" color="gray" aria-label={t("open")} onClick={open}>
            <IconListDetails size={ICON} />
          </ActionIcon>
        </Tooltip>
      ) : (
        <Button size="xs" variant="light" leftSection={<IconListDetails size={ICON} />} style={{ alignSelf: "flex-start" }} onClick={open}>
          {t("open")}
        </Button>
      )}
      <ToldDialog of={of} opened={opened} onClose={() => { setOpened(false); }} />
    </>
  );
};
