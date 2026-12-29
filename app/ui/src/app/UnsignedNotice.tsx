import { classNames } from "@core/class-names";
import { CloseButton, Text } from "@mantine/core";
import { forgetUnsigned, useUnsigned } from "@shared/api/unsigned";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconSignatureOff } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import classes from "./connection-notice.module.css";

/** Said over every screen after something the person did was saved but could not be signed, until they close it. */
export const UnsignedNotice = () => {
  const { t } = useTranslation();
  const reason = useUnsigned();
  if (reason === null) return null;
  return (
    <div className={classNames(surfaces.solid, classes.notice)} role="status" data-testid="unsigned-notice">
      <IconSignatureOff size={22} className={classes.icon} aria-hidden />
      <div>
        <Text fw={600} size="sm">
          {t("unsigned.title")}
        </Text>
        <Text size="sm">{t("unsigned.body")}</Text>
        <Text size="xs" c="dimmed" dir="auto" style={{ overflowWrap: "anywhere" }}>
          {reason}
        </Text>
      </div>
      <CloseButton size="sm" aria-label={t("actions.close")} onClick={forgetUnsigned} />
    </div>
  );
};
