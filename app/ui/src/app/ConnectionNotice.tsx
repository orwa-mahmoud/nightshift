import type { StartCommandResponse } from "@contracts/start";
import { START_PATHS } from "@contracts/start";
import { classNames } from "@core/class-names";
import { QUERY_KEYS } from "@core/constants";
import { Button, Code, CopyButton, Group, Text } from "@mantine/core";
import { getJson } from "@shared/api/client";
import { CONNECTION, type Connection, useConnection } from "@shared/api/connection";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconCheck, IconCopy, IconPlugConnectedX } from "@tabler/icons-react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import classes from "./connection-notice.module.css";

/** The command that opens the app, with the button that copies it: it starts a stopped app and signs a browser in to a running one. */
const OpenApp = ({ connection, command }: Readonly<{ connection: Exclude<Connection, typeof CONNECTION.up>; command: string }>) => {
  const { t } = useTranslation();
  return (
    <>
      <Text size="sm">{t(`connection.${connection}.run`)}</Text>
      <Group gap="xs" my={6} align="center">
        <Code dir="ltr" className={classes.command}>{command}</Code>
        <CopyButton value={command}>
          {({ copied, copy }) => (
            <Button size="compact-sm" variant="light" leftSection={copied ? <IconCheck size={14} aria-hidden /> : <IconCopy size={14} aria-hidden />} onClick={copy}>
              {t(copied ? "connection.copied" : "connection.copy")}
            </Button>
          )}
        </CopyButton>
      </Group>
      <Text size="sm" c="dimmed">{t(`connection.${connection}.orAsk`)}</Text>
    </>
  );
};

/** Said over every screen while the app behind the page is stopped, or started again without knowing this browser. The page stays, and catches up by itself. */
export const ConnectionNotice = () => {
  const { t } = useTranslation();
  const connection = useConnection();
  // Read while the app runs: once it has stopped there is nobody to ask.
  const command = useQuery({ queryKey: QUERY_KEYS.startCommand, queryFn: ({ signal }) => getJson<StartCommandResponse>(START_PATHS.command, signal), staleTime: Infinity, gcTime: Infinity }).data?.command;
  if (connection === CONNECTION.up) return null;
  return (
    <div className={classNames(surfaces.solid, classes.notice)} role="alert" data-testid="connection-notice">
      <IconPlugConnectedX size={22} className={classes.icon} aria-hidden />
      <div>
        <Text fw={600} size="sm">
          {t(`connection.${connection}.title`)}
        </Text>
        {command !== undefined ? (
          <OpenApp connection={connection} command={command} />
        ) : (
          <Text size="sm" c="dimmed">
            {t(`connection.${connection}.body`)}
          </Text>
        )}
      </div>
    </div>
  );
};
