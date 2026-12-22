import { DEFAULT_SHOW_TOOL_CALLS } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Popover, Stack, Switch, Tooltip } from "@mantine/core";
import { useFailureText } from "@shared/api/failure";
import { useSettings, useUpdateSettings } from "@shared/settings/use-settings";
import { IconDots } from "@tabler/icons-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { RELEASES_FOCUS } from "@shared/ui/releases-focus";

const WIDTH = 320;

/** What a person sets now and then for a conversation, out of the way until asked for. */
export const ChatOptions = ({ children }: Readonly<{ children?: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const failure = useFailureText();
  const settings = useSettings();
  const update = useUpdateSettings();
  const [opened, setOpened] = useState(false);
  return (
    // Its parts stay mounted while it is closed: they offer actions of their own to the assistant.
    <Popover position="bottom-end" shadow="md" width={WIDTH} trapFocus {...RELEASES_FOCUS} keepMounted opened={opened} onChange={setOpened}>
      <Popover.Target>
        <Tooltip label={t("options")} disabled={opened}>
          <ActionIcon variant="subtle" color="gray" aria-label={t("options")} onClick={() => { setOpened((was) => !was); }}>
            <IconDots size={16} />
          </ActionIcon>
        </Tooltip>
      </Popover.Target>
      <Popover.Dropdown data-testid="chat-options">
        <Stack gap="sm">
          <Switch
            size="sm"
            label={t("tools.show")}
            checked={settings.data?.settings.showToolCalls ?? DEFAULT_SHOW_TOOL_CALLS}
            onChange={(event) => { update.mutate({ showToolCalls: event.currentTarget.checked }); }}
            error={update.isError ? failure(update.error) : undefined}
          />
          {children}
        </Stack>
      </Popover.Dropdown>
    </Popover>
  );
};
