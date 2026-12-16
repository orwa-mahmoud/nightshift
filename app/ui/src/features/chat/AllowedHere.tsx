import type { Delegation } from "@contracts/delegation";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Text } from "@mantine/core";
import { IconShieldCheck } from "@tabler/icons-react";
import { useFailureText } from "@shared/api/failure";
import { reportError } from "@shared/api/report-error";
import { refreshDelegations, revokeDelegation, useDelegations } from "@shared/delegation/api";
import { kindOf, useChangeWords } from "@shared/delegation/change-words";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import classes from "./chat.module.css";

/** One kind of change the person allowed here, and the way to take it back. */
const Allowed = ({ delegation }: Readonly<{ delegation: Delegation }>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const client = useQueryClient();
  const projects = useProjects();
  const says = useChangeWords();
  const failureText = useFailureText();
  const taking = useMutation({ mutationFn: () => revokeDelegation(delegation.id), onSuccess: () => { refreshDelegations(client); }, onError: (error) => { reportError(error, "delegation.revoke"); } });
  const [action = ""] = delegation.actions;
  const kind = kindOf(action);
  return (
    <Group gap={6} wrap="nowrap" className={classes.allowed} data-testid="allowed-here">
      <IconShieldCheck size={14} aria-hidden style={{ flex: "none" }} />
      <Text size="xs" style={{ flex: 1, minWidth: 0 }} truncate title={t("allowedHere")}>
        {t("allowed", { what: [kind === null ? says(action, action) : t(`kinds.${kind}`), projectById(projects.data, delegation.projects[0] ?? "")?.name].filter((part) => part !== undefined).join(" · ") })}
      </Text>
      {taking.error !== null && <Text size="xs" c="red" role="alert">{failureText(taking.error)}</Text>}
      <Button size="compact-xs" variant="subtle" loading={taking.isPending} onClick={() => { taking.mutate(); }}>
        {t("takeBack")}
      </Button>
    </Group>
  );
};

/** What the person lets this conversation's agent change without asking, until it ends or they take it back. */
export const AllowedHere = ({ sessionId }: Readonly<{ sessionId: string }>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const here = (useDelegations().data?.delegations ?? []).filter((delegation) => delegation.conversation === sessionId && delegation.revokedAt === null);
  if (here.length === 0) return null;
  return (
    <section aria-label={t("allowedHere")}>
      {here.map((delegation) => <Allowed key={delegation.id} delegation={delegation} />)}
    </section>
  );
};
