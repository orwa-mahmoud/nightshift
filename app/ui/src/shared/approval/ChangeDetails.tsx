import type { HeldCall } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { ScrollArea, Stack, Text } from "@mantine/core";
import { useChangeWords } from "@shared/delegation/change-words";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { useTranslation } from "react-i18next";
import { recordArguments, shiftOf } from "./about";
import classes from "./approval.module.css";
import { useArgumentWords } from "./argument-words";
import { useShiftTarget } from "./shift-target";

/** The arguments the list leaves out: the project is said by its name above it, and a revision, like what an agent says it read, only guards the change. */
const LEFT_OUT: readonly string[] = ["projectId", "revision", "was"];

/** What a call would change, in the person's words: what it does, the record by its title, its project, and each thing said. */
export const ChangeDetails = ({ ask }: Readonly<{ ask: Pick<HeldCall, "call" | "descriptor" | "about"> }>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const says = useChangeWords();
  const projects = useProjects();
  const ShiftTarget = useShiftTarget();
  const { call, descriptor, about } = ask;
  const { projectId } = about;
  const shiftId = shiftOf(call, descriptor);
  const shift = projectId === null || shiftId === null ? null : { projectId, shiftId };
  const does = says(call.key, descriptor.description, about.records.length > 0);
  const project = projectId === null ? undefined : projectById(projects.data, projectId)?.name;
  const argumentWords = useArgumentWords(projectId, about.names ?? {});
  // The shift, and the records whose names could be read, are said by name above the list too.
  const above = new Set([...LEFT_OUT, ...(shift === null ? [] : ["shiftId"]), ...(about.records.length > 0 ? recordArguments(call, descriptor, projectId) : [])]);
  const facts = Object.keys(call.args).flatMap((name) => {
    const { label, text } = argumentWords(call.key, name, call.args);
    return above.has(name) || text === "" ? [] : [{ name, label, text }];
  });
  return (
    <Stack gap="xs">
      {shift === null ? <Text fw={600}>{does}</Text> : <ShiftTarget {...shift} action={call.key} does={does} />}
      {about.records.length > 0 && (
        <ScrollArea.Autosize mah={180} type="auto">
          {about.records.map((name, index) => (
            <Text key={`${String(index)}:${name}`} className={classes.record} data-testid="approval-record">
              <bdi>{name}</bdi>
            </Text>
          ))}
        </ScrollArea.Autosize>
      )}
      <ScrollArea.Autosize mah={220} type="auto">
        <dl className={classes.facts}>
          {project !== undefined && (
            <>
              <dt>{t("facts.project")}</dt>
              <dd><bdi>{project}</bdi></dd>
            </>
          )}
          {facts.map((fact) => (
            <div key={fact.name} className={classes.fact}>
              <dt>{fact.label}</dt>
              <dd><bdi>{fact.text}</bdi></dd>
            </div>
          ))}
        </dl>
      </ScrollArea.Autosize>
    </Stack>
  );
};
