import { NAMESPACES } from "@core/constants";
import { IconLine, LINE_ICON } from "@shared/ui/IconLine";
import { IconBug, IconGavel } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";

/** How many there are, and the page that lists them when the line leads there. */
type Counted = Readonly<{ count: number; to?: string }>;

/** How many decisions of a project or a shift wait for the person; nothing while none does. */
export const WaitingDecisions = ({ count, to }: Counted) => {
  const { t } = useTranslation(NAMESPACES.projects);
  if (count === 0) return null;
  return (
    <IconLine strong icon={<IconGavel size={LINE_ICON} color="var(--mantine-color-blue-6)" style={{ flex: "none" }} />} {...(to === undefined ? {} : { to })}>
      {t("now.decisions", { count })}
    </IconLine>
  );
};

/** How many findings of a project or a shift are open; nothing while none is. */
export const OpenFindings = ({ count, to }: Counted) => {
  const { t } = useTranslation(NAMESPACES.projects);
  if (count === 0) return null;
  return (
    <IconLine icon={<IconBug size={LINE_ICON} style={{ flex: "none" }} />} {...(to === undefined ? {} : { to })}>
      {t("now.findings", { count })}
    </IconLine>
  );
};
