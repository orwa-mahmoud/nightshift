import { NAMESPACES } from "@core/constants";
import { Text } from "@mantine/core";
import { SectionForm } from "@shared/contract/SectionForm";
import { useFormat } from "@shared/format";
import { PlanGates } from "@shared/records/PlanView";
import { EVERY_PARTS, type EveryPart } from "@shared/team/every-parts";
import { TeamLines } from "@shared/team/TeamLines";
import { Section } from "@shared/ui/Section";
import { IconChecklist, IconSchool } from "@tabler/icons-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { planEdited, usePlanInHand } from "./assignments/context";
import { PlanSkills, usePlanSkills } from "./PlanSkills";

/**
 * What holds for every item of the plan, said once above them in the same lines an item has: who runs
 * the plan and who builds, reviews and takes over, with which skills, and the gates. An item shows what
 * it takes from here. What the plan does not say is a button that adds it.
 */
export const EveryItem = ({ picked }: Readonly<{ /** The line a click elsewhere asked to open, with a number that grows with each ask. */ picked: { readonly part: EveryPart; readonly ask: number } | null }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const { projectId, plan } = usePlanInHand();
  const skills = usePlanSkills();
  const [opened, setOpened] = useState<EveryPart | null>(null);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (picked === null) return;
    setOpened(picked.part);
    root.current?.scrollIntoView({ block: "nearest" });
  }, [picked?.ask]);
  const about = t("team.every.label");
  const using = skills.shown.filter((skill) => skill.on).map(({ key }) => key);
  return (
    <Section title={about}>
      <Text size="sm" c="dimmed">{t("team.every.hint")}</Text>
      <TeamLines
        ref={root}
        about={about}
        coordinatorSays={t(plan.team.coordinator === null ? "team.main.says.none" : "team.main.says.some")}
        opened={opened}
        onOpen={setOpened}
        more={[
          { part: EVERY_PARTS.skills, icon: IconSchool, label: t("skills.label"), said: using.length > 0, says: <Text size="sm">{format.names(using)}</Text>, fields: <PlanSkills skills={skills} /> },
          {
            part: EVERY_PARTS.gates,
            icon: IconChecklist,
            label: t("gates.label"),
            said: plan.gatesText.text !== "",
            says: <PlanGates plan={plan} />,
            fields: <SectionForm list={planEdited(projectId, plan.key)} part="gates" section={plan.gatesText} taken={[]} onClose={() => { setOpened(null); }} />,
          },
        ]}
      />
    </Section>
  );
};
