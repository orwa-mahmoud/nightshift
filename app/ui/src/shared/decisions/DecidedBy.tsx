import { DECIDED_BY, DECISION_HOW, type Decision } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Text } from "@mantine/core";
import { IconRobot, IconUser } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { useWho } from "../who";

const ICON = 14;

/** Whether an agent chose it with nobody asked, and no person has confirmed it since. */
const isUnconfirmed = (decision: Decision): boolean => decision.decidedBy === DECIDED_BY.agent && decision.how === DECISION_HOW.nobodyAsked && (decision.confirmedBy ?? "") === "";

/** Who made a decision, in words: the person, or the agent by its program and model; empty for a record that does not say. */
export const useDecidedBy = (): ((decision: Decision) => string) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const who = useWho();
  return (decision) => {
    const agent = decision.recordedBy ?? "";
    const named = agent === "" ? t("maker.anAgent") : agent;
    const person = who(decision) || (decision.forPerson ?? "") || t("maker.aPerson");
    if (decision.decidedBy === DECIDED_BY.person) return [t("maker.by", { name: person }), ...(agent === "" ? [] : [t("maker.recorded", { name: agent })])].join(" · ");
    if (decision.decidedBy !== DECIDED_BY.agent) return "";
    const confirmed = decision.confirmedBy ?? "";
    return [
      decision.how === DECISION_HOW.askedToChoose ? t("maker.asked", { name: named, person: (decision.forPerson ?? "") || person }) : t("maker.by", { name: named }),
      ...(confirmed === "" ? [] : [t("maker.confirmed", { name: confirmed })]),
    ].join(" · ");
  };
};

/** Who made a decision, with a mark while no person has confirmed what an agent chose. Nothing shows for a record that does not say. */
export const DecidedBy = ({ decision }: Readonly<{ decision: Decision }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const words = useDecidedBy()(decision);
  if (words === "") return null;
  const Icon = decision.decidedBy === DECIDED_BY.agent ? IconRobot : IconUser;
  return (
    <Group gap={6} wrap="wrap" data-testid="decided-by" data-by={decision.decidedBy}>
      <Group gap={6} wrap="nowrap" align="flex-start" style={{ minWidth: 0 }}>
        <Icon size={ICON} color="var(--mantine-color-dimmed)" style={{ flex: "none", marginTop: 2 }} aria-hidden />
        <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>{words}</Text>
      </Group>
      {isUnconfirmed(decision) && <Badge size="sm" variant="light" color="yellow" tt="none">{t("maker.unconfirmed")}</Badge>}
    </Group>
  );
};
