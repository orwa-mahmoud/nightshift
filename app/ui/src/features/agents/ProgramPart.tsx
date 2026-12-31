import type { AgentInfo } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Collapse, Group, Stack, Text, TextInput } from "@mantine/core";
import { FolderDialog } from "@shared/folders/FolderDialog";
import { PathText } from "@shared/ui/PathText";
import { type SyntheticEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { setProgram } from "./api";
import { Failure, installedText, useAgentChange } from "./parts";

/** What is not as expected about the program found for an agent; null when it is the usual one. */
const oddOf = ({ installed, instead, program }: AgentInfo): { readonly why: "gone" | "passedOver" | "notIts"; readonly path: string } | null => {
  if (!installed && program != null) return { why: "gone", path: program };
  if (instead == null) return null;
  return { why: installed ? "passedOver" : "notIts", path: instead };
};

/** The program Nightshift runs for an agent, by its full path: which one it is, what was found instead of it, and where the person says it is. */
export const ProgramPart = ({ agent }: Readonly<{ agent: AgentInfo }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const { run, busy, failed } = useAgentChange();
  const [isOpen, setIsOpen] = useState(false);
  const [isPicking, setIsPicking] = useState(false);
  const [typed, setTyped] = useState(agent.program ?? "");
  const odd = oddOf(agent);
  const close = () => { setIsOpen(false); };
  const save = (event: SyntheticEvent) => {
    event.preventDefault();
    run(() => setProgram(agent.host, typed.trim()), close);
  };
  const lookAgain = () => {
    run(() => setProgram(agent.host, null), () => {
      setTyped("");
      close();
    });
  };
  return (
    <Stack gap={6} data-testid="agent-program">
      <Group justify="space-between" wrap="nowrap" gap="md" align="flex-start">
        <Text size="sm" c="dimmed">
          {t("status.cli")}
        </Text>
        <Stack gap={2} align="flex-end" style={{ minWidth: 0 }}>
          <Group gap={6} justify="flex-end">
            {agent.program != null && <Badge size="xs" variant="light">{t("program.setByYou")}</Badge>}
            <Text size="sm">{installedText(t, agent)}</Text>
          </Group>
          {agent.path !== null && <PathText path={agent.path} size="xs" c="dimmed" />}
        </Stack>
      </Group>
      {odd !== null && (
        <Text size="sm" c="orange" data-testid="agent-program-odd" style={{ overflowWrap: "anywhere" }}>
          {t(`program.${odd.why}`, { agent: agent.title, path: odd.path })}
        </Text>
      )}
      <Button size="compact-xs" variant="subtle" style={{ alignSelf: "flex-end" }} aria-expanded={isOpen} onClick={() => { setIsOpen(!isOpen); }}>
        {t("program.change")}
      </Button>
      <Collapse expanded={isOpen}>
        <form onSubmit={save}>
          <Stack gap="xs">
            <Group gap="xs" align="flex-end" wrap="nowrap">
              <TextInput style={{ flex: 1, minWidth: 0 }} label={t("program.path")} description={t("program.hint", { agent: agent.title })} dir="auto" value={typed} onChange={(event) => { setTyped(event.currentTarget.value); }} />
              <Button variant="default" style={{ flex: "none" }} onClick={() => { setIsPicking(true); }}>
                {t("program.choose")}
              </Button>
            </Group>
            {failed !== null && <Failure cause={failed} />}
            <Group gap="xs" justify="flex-end">
              {agent.program != null && (
                <Button size="xs" variant="subtle" disabled={busy} onClick={lookAgain}>
                  {t("program.lookAgain")}
                </Button>
              )}
              <Button size="xs" type="submit" loading={busy} disabled={typed.trim() === "" || typed.trim() === agent.program}>
                {t("actions.save", { ns: NAMESPACES.common })}
              </Button>
            </Group>
          </Stack>
        </form>
      </Collapse>
      <FolderDialog opened={isPicking} title={t("program.choose")} files error={null} onClose={() => { setIsPicking(false); }} onPick={(picked) => { setTyped(picked); setIsPicking(false); }} />
    </Stack>
  );
};
