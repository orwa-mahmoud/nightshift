import { NAMESPACES } from "@core/constants";
import { Anchor, Stack, Text } from "@mantine/core";
import { AGENTS_PAGE_PATHS } from "@shared/agents/paths";
import { SignInAgent } from "@shared/agents/SignInAgent";
import { connectionOf, useAgents, useAgentTitle } from "@shared/agents/use-agents";
import { type BlockContext, Inlines } from "@shared/markdown/Blocks";
import { useTranslation } from "react-i18next";

/** The agent refused the turn until it is signed in: what a person does about it on this connection, then sends again. */
export const SignInNote = ({ host, connection, links }: Readonly<{ host: string; connection: string | null; links: BlockContext }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const agent = useAgentTitle()(host);
  const info = useAgents().agents.find((candidate) => candidate.host === host);
  const on = info === undefined ? undefined : connectionOf(info, connection);
  const usesKey = (on?.keyVariable ?? null) !== null;
  const command = info?.signInCommand ?? null;
  return (
    <Stack gap={4} data-testid="chat-note" data-note="signIn">
      <Text size="sm" c="red">
        {t(usesKey ? "thread.signIn.keyRefused" : "thread.signIn.needed", { agent })}
      </Text>
      {usesKey && (
        <Text size="sm">
          <Inlines inline={[{ kind: "link", href: AGENTS_PAGE_PATHS.one(host), children: [{ kind: "text", text: t("thread.signIn.openAgent", { agent }) }] }]} context={links} />
        </Text>
      )}
      {!usesKey && info !== undefined && command !== null && (
        <>
          <SignInAgent agent={info} connection={on} />
          <Text size="sm">{t("thread.signIn.then")}</Text>
        </>
      )}
      {!usesKey && command === null && info !== undefined && (
        <Anchor href={info.guideUrl} target="_blank" rel="noreferrer" size="sm">
          {t("thread.signIn.guide", { agent })}
        </Anchor>
      )}
    </Stack>
  );
};
