import { type SkillSource, SKILL_SOURCE_KINDS, SKILL_SOURCE_STATES } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { Badge, Box, Button, Group, Stack, Text, TextInput } from "@mantine/core";
import { FolderDialog } from "@shared/folders/FolderDialog";
import { ConfirmButton } from "@shared/ui/ConfirmButton";
import { addSkillLibrary, refreshSkills, removeSkillLibrary } from "@shared/skills/api";
import { PathText } from "@shared/ui/PathText";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSourceName } from "@shared/skills/choices";
import { useCall } from "./use-call";

/** A path from the root of the disk, as macOS, Linux or Windows writes one, or from the person's home. */
const FULL_PATH = /^(\/|~(?:\/|$)|[A-Za-z]:[\\/]|\\\\)/;

const STATE_COLORS = { [SKILL_SOURCE_STATES.ready]: "teal", [SKILL_SOURCE_STATES.missing]: "orange", [SKILL_SOURCE_STATES.unreadable]: "red" } as const;

/** One source: its name, its folder, whether it could be read, and for a library, forgetting it. */
const SourceRow = ({ source, onForget, busy }: Readonly<{ source: SkillSource; onForget: () => void; busy: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const sourceName = useSourceName();
  const name = sourceName(source);
  return (
    <Group justify="space-between" wrap="nowrap" align="flex-start" data-testid="skill-source" data-source={source.id} data-state={source.state}>
      <Stack gap={0} style={{ minInlineSize: 0 }}>
        <Group gap={6} wrap="nowrap">
          <Text size="sm" fw={600} truncate>
            {name}
          </Text>
          <Badge color={STATE_COLORS[source.state]} variant="light">
            {t(`skills.states.${source.state}`)}
          </Badge>
        </Group>
        {source.kind === SKILL_SOURCE_KINDS.library && <PathText path={source.path} size="xs" c="dimmed" />}
        {source.state !== SKILL_SOURCE_STATES.ready && (
          <Text size="xs" c="orange">
            {t(`skills.stateHints.${source.state}`)}
          </Text>
        )}
        {source.state === SKILL_SOURCE_STATES.unreadable && source.problem !== null && (
          <Text size="xs" c="dimmed" dir="ltr">
            {source.problem}
          </Text>
        )}
      </Stack>
      {source.kind === SKILL_SOURCE_KINDS.library && (
        <ConfirmButton size="compact-xs" variant="subtle" loading={busy} label={t("skills.forget")} aria-label={t("skills.forgetOf", { name })} body={t("skills.forgetBody")} onConfirm={onForget} />
      )}
    </Group>
  );
};

/** Draws a field's input with something beside it, in one row under the field's label. */
const withBeside = (beside: ReactNode) => (input: ReactNode): ReactNode => (
  <Group gap="xs" wrap="nowrap">
    <Box flex={1}>{input}</Box>
    {beside}
  </Group>
);

/** A local folder of skill packages, added as a library by the name the person gives it. */
const AddLibrary = ({ sources }: Readonly<{ sources: readonly SkillSource[] }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const queryClient = useQueryClient();
  const call = useCall("skill.library.add");
  const [name, setName] = useState("");
  const [path, setPath] = useState("");
  const [tried, setTried] = useState(false);
  const [picking, setPicking] = useState(false);
  const wanted = name.trim().toLowerCase();
  const nameProblem = (): string | undefined => {
    if (wanted === "") return tried ? t("skills.libraryNameNeeded") : undefined;
    return sources.some((source) => source.kind === SKILL_SOURCE_KINDS.library && source.name.toLowerCase() === wanted) ? t("skills.libraryNameTaken") : undefined;
  };
  const wrongName = nameProblem();
  const wrongPath = !FULL_PATH.test(path.trim());
  const add = () => {
    setTried(true);
    if (wanted === "" || wrongName !== undefined || wrongPath || call.pending) return;
    void call.run(async () => {
      await refreshSkills(queryClient, await addSkillLibrary({ name: name.trim(), path: path.trim() }));
      setName("");
      setPath("");
      setTried(false);
    });
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); add(); }} noValidate data-testid="add-skill-library">
      <Stack gap={4}>
        <Group gap="xs" align="flex-start" wrap="wrap">
          <TextInput label={t("skills.libraryName")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} readOnly={call.pending} error={wrongName} required dir="auto" style={{ flex: "1 1 10rem" }} />
          <TextInput
            label={t("skills.libraryPath")}
            value={path}
            onChange={(event) => { setPath(event.currentTarget.value); }}
            readOnly={call.pending}
            error={tried && wrongPath ? t("skills.libraryPathNeeded") : undefined}
            required
            dir="ltr"
            style={{ flex: "2 1 16rem" }}
            inputContainer={withBeside(
              <Button variant="light" style={{ flex: "none" }} aria-label={tPlans("rules.list.pickPath", { name: t("skills.libraryPath") })} onClick={() => { setPicking(true); }}>
                {tPlans("rules.list.choosePath.folder")}
              </Button>,
            )}
          />
        </Group>
        <Text size="xs" c="dimmed">
          {t("skills.libraryHint")}
        </Text>
        <Button type="submit" size="xs" loading={call.pending} style={{ alignSelf: "flex-start" }}>
          {t("skills.addLibrary")}
        </Button>
        {call.error !== null && <StateView state={{ kind: "failed", message: call.error }} />}
      </Stack>
      <FolderDialog opened={picking} title={t("skills.addLibrary")} error={null} onClose={() => { setPicking(false); }} onPick={(picked) => { setPath(picked); setPicking(false); }} />
    </form>
  );
};

/** Where the person's skills come from: their own folder and each library they added, which can be forgotten, and another to add. */
export const SkillSources = ({ sources }: Readonly<{ sources: readonly SkillSource[] }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const queryClient = useQueryClient();
  const forget = useCall("skill.library.remove");
  const [forgetting, setForgetting] = useState<string | null>(null);
  return (
    <Stack gap={6}>
      <Text size="sm" fw={500}>
        {t("skills.sources")}
      </Text>
      {sources.map((source) => (
        <SourceRow
          key={source.id}
          source={source}
          busy={forget.pending && forgetting === source.id}
          onForget={() => {
            setForgetting(source.id);
            void forget.run(async () => { await refreshSkills(queryClient, await removeSkillLibrary(source.id)); });
          }}
        />
      ))}
      {forget.error !== null && <StateView state={{ kind: "failed", message: forget.error }} />}
      <AddLibrary sources={sources} />
    </Stack>
  );
};
