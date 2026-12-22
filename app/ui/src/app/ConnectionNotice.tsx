import { classNames } from "@core/class-names";
import { Text } from "@mantine/core";
import { CONNECTION, useConnection } from "@shared/api/connection";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconPlugConnectedX } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import classes from "./connection-notice.module.css";

/** Said over every screen while the app behind the page is stopped, or started again without knowing this browser. The page stays, and catches up by itself. */
export const ConnectionNotice = () => {
  const { t } = useTranslation();
  const connection = useConnection();
  if (connection === CONNECTION.up) return null;
  return (
    <div className={classNames(surfaces.solid, classes.notice)} role="alert" data-testid="connection-notice">
      <IconPlugConnectedX size={22} className={classes.icon} aria-hidden />
      <div>
        <Text fw={600} size="sm">
          {t(`connection.${connection}.title`)}
        </Text>
        <Text size="sm" c="dimmed">
          {t(`connection.${connection}.body`)}
        </Text>
      </div>
    </div>
  );
};
