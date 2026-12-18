import { Button, Popover } from "@mantine/core";
import { useSettings } from "@shared/settings/use-settings";
import { UpdateList } from "@shared/updates/UpdateList";
import { useUpdates, waiting } from "@shared/updates/use-updates";
import { IconCircleArrowUp } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import classes from "./frame.module.css";

const WIDTH = 360;

/** A button at the end of the top strip while something newer is out; nothing otherwise. */
export const UpdatePill = () => {
  const { t } = useTranslation();
  const report = useUpdates().data;
  const looks = useSettings().data?.settings.updateChecks;
  const [opened, setOpened] = useState(false);
  // While it is open it stays, so the last update's result is there to read.
  if (report === undefined || looks === false || (waiting(report) === 0 && !opened)) return null;
  return (
    <Popover position="bottom-end" shadow="md" width={WIDTH} trapFocus opened={opened} onChange={setOpened}>
      <Popover.Target>
        <Button className={classes.update} size="xs" radius="xl" leftSection={<IconCircleArrowUp size={16} />} onClick={() => { setOpened((was) => !was); }}>
          {t("updates.ready")}
        </Button>
      </Popover.Target>
      <Popover.Dropdown data-testid="updates">
        <UpdateList report={report} />
      </Popover.Dropdown>
    </Popover>
  );
};
