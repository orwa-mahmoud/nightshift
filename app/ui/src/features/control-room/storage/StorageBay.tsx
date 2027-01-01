import { type AgentSession, type AgentSessionsResponse, SESSION_AGENT_STATES, type SessionAgent } from "@contracts/agent-sessions";
import { NAMESPACES } from "@core/constants";
import { scaledText, TYPE_SCALE } from "@core/theme";
import { isoOf } from "@core/time";
import { Button, Group, Stack, Text, UnstyledButton } from "@mantine/core";
import { HostMark } from "@shared/agents/HostMark";
import { accentOf } from "@shared/agents/host-look";
import { useHostName } from "@shared/agents/use-host-name";
import { useFormat } from "@shared/format";
import { BlockPicture, PictureBlock } from "@shared/ui/BlockPicture";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import type { GroupBlock } from "@shared/ui/treemap";
import { IconList, IconRefresh } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";
import { useAgentSessions } from "./api";
import { sessionsListPath } from "./list-search";
import { NightshiftRoom } from "./NightshiftRoom";
import { SessionDialog } from "./SessionDialog";
import { type Kept, sessionBlocks, sessionKey } from "./sessions";
import classes from "./storage.module.css";
import { useSessionWords } from "./words";

const ICON = 16;

/** What an agent's line says of how its sessions could be read; nothing when they all were. */
const Standing = ({ of: { agent, state, unknown } }: Readonly<{ of: SessionAgent }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const nameOf = useHostName();
  const isTrouble = state !== SESSION_AGENT_STATES.read && state !== SESSION_AGENT_STATES.none && state !== SESSION_AGENT_STATES.notInstalled;
  return (
    <>
      {state !== SESSION_AGENT_STATES.read && <Text size="xs" c={isTrouble ? "orange" : "dimmed"}>{t(`storage.states.${state}`, { agent: nameOf(agent) })}</Text>}
      {unknown > 0 && state !== SESSION_AGENT_STATES.changed && <Text size="xs" c="orange">{t("storage.unknown", { count: unknown })}</Text>}
    </>
  );
};

/** One agent: what its sessions take together, and how many there are. It leads to them in the list. */
const AgentSum = ({ of, listPath }: Readonly<{ of: SessionAgent; listPath: string }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const format = useFormat();
  const nameOf = useHostName();
  const shared = of.stores.reduce((sum, { bytes }) => sum + bytes, 0);
  const body = (
    <>
      <Group gap={6} wrap="nowrap">
        <HostMark host={of.agent} />
        <Text size="sm" fw={500}>{nameOf(of.agent)}</Text>
      </Group>
      {of.sessions > 0 && (
        <>
          <Text fz={scaledText(TYPE_SCALE.heading)} fw={600} className={classes.figure}>{format.bytes(of.bytes)}</Text>
          <Text size="xs" c="dimmed">{t("storage.sessions", { count: of.sessions, shown: format.number(of.sessions) })}</Text>
        </>
      )}
      {shared > 0 && <Text size="xs" c="dimmed">{t("storage.sharedPart", { size: format.bytes(shared) })}</Text>}
      <Standing of={of} />
    </>
  );
  const data = { "data-testid": "agent-sum", "data-agent": of.agent, "data-state": of.state };
  if (of.sessions === 0) return <div className={classes.agent} {...data}>{body}</div>;
  return <UnstyledButton component={Link} to={sessionsListPath(listPath, of.agent)} className={classes.agent} {...data}>{body}</UnstyledButton>;
};

/** One block: a session opens in full, and what stands for several leads to the agent's sessions in the list. */
const KeptBlock = ({ block: { group: agent, parts, weight, box }, total, listPath, onOpen }: Readonly<{ block: GroupBlock<string, Kept>; total: number; listPath: string; onOpen: (session: AgentSession) => void }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const format = useFormat();
  const nameOf = useHostName();
  const words = useSessionWords();
  const navigate = useNavigate();
  const [first, ...others] = parts;
  if (first === undefined) return null;
  const size = format.bytes(weight);
  const look = { box, size, tint: accentOf(agent), "data-testid": "session-block", "data-agent": agent };
  const share = t("storage.picture.share", { size, percent: format.percent(weight / total) });
  const toList = () => void navigate(sessionsListPath(listPath, agent));
  if (others.length > 0) {
    const name = t("storage.picture.together", { count: parts.length, shown: format.number(parts.length), agent: nameOf(agent) });
    return <PictureBlock {...look} name={name} said={[name, share]} onPress={toList} />;
  }
  if ("store" in first) {
    const name = t("storage.picture.shared", { agent: nameOf(agent) });
    return <PictureBlock {...look} striped name={name} said={[name, share]} onPress={toList} />;
  }
  const { session } = first;
  const name = words.title(session);
  const where = [words.project(session), ...(session.project?.gone === true ? [t("storage.folder.gone")] : [])].join(" · ");
  return <PictureBlock {...look} name={name} said={[name, nameOf(agent), share, where, t("storage.picture.used", { when: words.used(session) })]} onPress={() => { onOpen(session); }} />;
};

const Bay = ({ look: { agents, sessions, at }, listPath, onOpen }: Readonly<{ look: AgentSessionsResponse; listPath: string; onOpen: (session: AgentSession) => void }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const format = useFormat();
  const total = agents.reduce((sum, { bytes }) => sum + bytes, 0);
  const gone = sessions.filter(({ project }) => project?.gone === true);
  return (
    <>
      <Group gap="sm" align="baseline">
        <Text fz={scaledText(TYPE_SCALE.figure)} fw={600} className={classes.figure} data-testid="sessions-total">{format.bytes(total)}</Text>
        <Text size="sm">{t("storage.sessions", { count: sessions.length, shown: format.number(sessions.length) })}</Text>
        {gone.length > 0 && <Text size="sm" c="dimmed">{t("storage.ofGone", { count: gone.length, shown: format.number(gone.length), size: format.bytes(gone.reduce((sum, { bytes }) => sum + (bytes ?? 0), 0)) })}</Text>}
      </Group>
      <div className={classes.agents}>{agents.map((of) => <AgentSum key={of.agent} of={of} listPath={listPath} />)}</div>
      {total > 0 && (
        <BlockPicture label={t("storage.picture.label")}>
          {(aspect) => sessionBlocks(agents, sessions, aspect).map((block) => <KeptBlock key={`${block.group}/${block.parts.map((kept) => ("session" in kept ? sessionKey(kept.session) : kept.store.path)).join("|")}`} block={block} total={total} listPath={listPath} onOpen={onOpen} />)}
        </BlockPicture>
      )}
      <Text size="xs" c="dimmed">{t("storage.at", { when: format.dateTime(isoOf(at)) })}</Text>
    </>
  );
};

/** What the agents' sessions take on the disk, drawn to scale, with what Nightshift's own work takes beside it. `listPath` is the page that lists them. */
export const StorageBay = ({ listPath }: Readonly<{ listPath: string }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const read = useAgentSessions();
  const [open, setOpen] = useState<AgentSession | null>(null);
  return (
    <div className={classes.bay} data-testid="storage-bay">
      <Section title={t("storage.title")}>
        <Stack gap="md">
          {read.isPending && <Text size="sm" role="status">{t("storage.looking")}</Text>}
          <QueryState isPending={read.isPending} error={read.error} hasData={read.data !== undefined} onRetry={() => void read.refetch()}>
            {read.data !== undefined && <Bay look={read.data} listPath={listPath} onOpen={setOpen} />}
          </QueryState>
          <Group gap="xs">
            <Button component={Link} to={sessionsListPath(listPath)} variant="light" leftSection={<IconList size={ICON} />}>{t("storage.list")}</Button>
            <Button variant="subtle" leftSection={<IconRefresh size={ICON} />} loading={read.isFetching} onClick={() => void read.refetch()}>{t("storage.again")}</Button>
          </Group>
        </Stack>
      </Section>
      <NightshiftRoom />
      <SessionDialog session={open} onClose={() => { setOpen(null); }} />
    </div>
  );
};
