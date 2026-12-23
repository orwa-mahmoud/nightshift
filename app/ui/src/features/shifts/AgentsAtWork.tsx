import { NAMESPACES } from "@core/constants";
import { Group, Text } from "@mantine/core";
import { IconUsers } from "@tabler/icons-react";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { type AtWork, byRole, headcount } from "./at-work";

/** How many agents work in each role, and how many subagents besides, in one line. */
export const useRoleCounts = (): ((work: Pick<AtWork, "agents" | "subagents">) => string) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return useCallback(
    ({ agents, subagents }) => [...byRole(agents).map(({ role, count }) => t(`atWork.roles.${role}`, { count })), ...(subagents === 0 ? [] : [t("atWork.subagents", { count: subagents })])].join(" · "),
    [t],
  );
};

/** How many agents work on a shift, or on one item of it, at this moment, and in which roles. */
export const AgentsAtWork = ({ work }: Readonly<{ work: AtWork }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const counts = useRoleCounts();
  const count = headcount(work);
  const nobody = work.waits ? t("floor.paused") : t("atWork.nobody");
  return (
    <Group gap={6} wrap="nowrap" align="flex-start" data-testid="agents-at-work" data-count={count}>
      <IconUsers size={16} color="var(--mantine-color-dimmed)" style={{ flex: "none", marginTop: 1 }} aria-hidden />
      <Text size="xs" c="dimmed">
        {count === 0 ? (
          nobody
        ) : (
          <>
            <Text span inherit fw={500} c="var(--mantine-color-text)">
              {t("atWork.total", { count })}
            </Text>
            {`: ${counts(work)}`}
          </>
        )}
      </Text>
    </Group>
  );
};
