import type { Draft } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Menu, Tooltip } from "@mantine/core";
import { IconDots } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { plainWords } from "@shared/markdown/parse";

/** The rest of what can be done with a draft, behind its three dots. */
export const MoreMenu = ({ draft, children }: Readonly<{ draft: Draft; children: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  return (
    <Menu position="bottom-start" withinPortal>
      <Tooltip label={t("actions.more")} openDelay={300}>
        <Menu.Target>
          <ActionIcon variant="default" size={30} radius="md" aria-label={`${t("actions.more")}: ${plainWords(draft.title)}`}>
            <IconDots size={16} />
          </ActionIcon>
        </Menu.Target>
      </Tooltip>
      <Menu.Dropdown>{children}</Menu.Dropdown>
    </Menu>
  );
};
