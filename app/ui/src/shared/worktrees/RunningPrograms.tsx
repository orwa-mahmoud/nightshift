import { type Running, RUNNING_KINDS, type RunningAddress } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { inOwnOrder, leftToRight } from "@core/direction";
import { ActionIcon, Anchor, Button, Divider, Group, Stack, Text, ThemeIcon, Tooltip } from "@mantine/core";
import { IconApps, IconExternalLink, IconPower, IconRobot, IconServer, IconTerminal2, IconWorld } from "@tabler/icons-react";
import { Fragment, useState } from "react";
import { useTranslation } from "react-i18next";
import { useFormat } from "@shared/format";
import { isRecord } from "../catalog/arguments";
import { useClick } from "../catalog/use-click";
import { ConfirmDialog } from "../ui/ConfirmButton";
import { StateView } from "../ui/StateView";
import { SHUT_DOWN_KEY } from "./running";

const ICONS = { [RUNNING_KINDS.program]: IconServer, [RUNNING_KINDS.agent]: IconRobot, [RUNNING_KINDS.terminal]: IconTerminal2, [RUNNING_KINDS.other]: IconApps } as const;

/** Where a program answers; `linked` when the row has no Open for this address and a browser shows it. */
const Where = ({ name, address: { at, url }, linked }: Readonly<{ name: string; address: RunningAddress; linked: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (url !== null && linked) return <Anchor href={url} target="_blank" rel="noreferrer" size="xs" aria-label={t("running.openOf", { name, at: leftToRight(at) })}><bdi dir="ltr">{at}</bdi></Anchor>;
  return <Text size="xs" c="dimmed"><bdi dir="ltr">{at}</bdi>{url === null && <> · {t("running.noPage")}</>}</Text>;
};

/** One thing that runs: its name, where it answers, and its Shut down when it is a program of its own. */
const RunningRow = ({ projectId, one, times, asksFirst }: Readonly<{ projectId: string; one: Running; times: number; asksFirst: boolean }>) => {
  const format = useFormat();
  const { t } = useTranslation(NAMESPACES.health);
  const { click, busy, error, result } = useClick();
  const [asking, setAsking] = useState(false);
  /** The question whether to end it at once was answered with a no. */
  const [left, setLeft] = useState(false);
  const name = inOwnOrder(one.name);
  /** The page its Open shows. */
  const first = one.addresses.find(({ url }) => url !== null);
  const Icon = first === undefined ? ICONS[one.kind] : IconWorld;
  const refused = isRecord(result) && result.refused === one.id;
  const shutDown = (force: boolean) => {
    setLeft(false);
    void click(SHUT_DOWN_KEY, { projectId, id: one.id, force });
  };
  return (
    <Stack gap={4} data-testid="running">
      <Group wrap="nowrap" gap="sm">
        <ThemeIcon size={34} radius="md" variant="light" {...(first === undefined ? { color: "gray" } : {})} aria-hidden><Icon size={18} /></ThemeIcon>
        <Stack gap={0} style={{ flex: 1, minWidth: 0, overflowWrap: "anywhere" }}>
          <Text size="sm" fw={600}><bdi>{one.name}</bdi>{times > 1 && <Text span size="sm" c="dimmed"> × {format.number(times)}</Text>}</Text>
          {one.kind !== RUNNING_KINDS.program && <Text size="xs" c="dimmed">{t(`running.${one.kind}`)}</Text>}
          {one.addresses.map((address) => <Where key={address.at} name={name} address={address} linked={address !== first} />)}
        </Stack>
        <Group wrap="nowrap" gap={6} style={{ flexShrink: 0 }}>
          {first?.url != null && (
            <Button component="a" href={first.url} target="_blank" rel="noreferrer" size="compact-sm" variant="light" leftSection={<IconExternalLink size={14} />} aria-label={t("running.openOf", { name, at: leftToRight(first.at) })}>
              {t("running.open")}
            </Button>
          )}
          {one.kind === RUNNING_KINDS.program && (
            <Tooltip label={t("running.shutDown")}>
              <ActionIcon size={26} variant="light" color="red" loading={busy !== null} aria-label={t("running.shutDownOf", { name })} onClick={() => { if (asksFirst) setAsking(true); else shutDown(false); }}>
                <IconPower size={16} />
              </ActionIcon>
            </Tooltip>
          )}
        </Group>
      </Group>
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      <ConfirmDialog opened={asking} title={t("running.confirm", { name })} body={t("running.confirmAbout")} action={t("running.shutDown")} onClose={() => { setAsking(false); }} onConfirm={() => { shutDown(false); }} />
      <ConfirmDialog opened={refused && !left} title={t("running.refused", { name })} body={t("running.refusedAbout")} action={t("running.endNow")} onClose={() => { setLeft(true); }} onConfirm={() => { shutDown(true); }} />
    </Stack>
  );
};

/** What runs, once each: processes of one application that offer nothing to open or shut down are one line with their number. */
const onceEach = (running: readonly Running[]): readonly { one: Running; times: number }[] => {
  const rows = new Map<string, { one: Running; times: number }>();
  for (const one of running) {
    const key = one.kind === RUNNING_KINDS.other && one.addresses.length === 0 ? `${one.kind} ${one.name}` : one.id;
    const row = rows.get(key);
    if (row === undefined) rows.set(key, { one, times: 1 });
    else row.times += 1;
  }
  return [...rows.values()];
};

/** What runs from a worktree, each with its address, Open when a browser shows it, and Shut down. */
export const RunningPrograms = ({ projectId, running, asksFirst }: Readonly<{ projectId: string; running: readonly Running[]; /** An agent may still use them, so shutting one down is asked about. */ asksFirst: boolean }>) => (
  <Stack gap="xs">
    {onceEach(running).map(({ one, times }, at) => (
      <Fragment key={one.id}>
        {at > 0 && <Divider />}
        <RunningRow projectId={projectId} one={one} times={times} asksFirst={asksFirst} />
      </Fragment>
    ))}
  </Stack>
);
