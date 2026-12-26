import { ERROR_CODES } from "@contracts/api";
import type { FoundSkill, Skill, SkillImport } from "@contracts/skills";
import { SKILL_KEY_MAX, SKILL_KEY_PATTERN } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, FileButton, Group, Stack, Text, TextInput } from "@mantine/core";
import { IconFileText, IconFolder } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useAgentTitle } from "../agents/use-agents";
import { errorCodeOf } from "../api/client";
import { useFailureText } from "../api/failure";
import { FolderDialog } from "../folders/FolderDialog";
import { usePendingCall } from "../hooks/use-pending-call";
import { Dialog } from "../ui/Dialog";
import { FindField, isFound } from "../ui/FindField";
import { PathText } from "../ui/PathText";
import { QueryState } from "../ui/QueryState";
import { StateView } from "../ui/StateView";
import { importSkill, refreshSkills, useFoundSkills } from "./api";

/** The name a skill's file goes by, for the file picker. */
const SKILL_FILES = ".md,text/markdown";

const isKey = (key: string): boolean => SKILL_KEY_PATTERN.test(key) && key.length <= SKILL_KEY_MAX;

/** A skill being imported: what is asked for, and whether it needs another short name first. */
interface Importing {
  /** The folder it is in, or the name of its file: which of the listed ones it is. */
  readonly from: string;
  readonly request: SkillImport;
  readonly needsName: boolean;
}

/** The short name of a copy whose own is taken or cannot be used. */
const NameField = ({ pending, onImport }: Readonly<{ pending: boolean; onImport: (key: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const [key, setKey] = useState("");
  const [tried, setTried] = useState(false);
  const submit = () => {
    setTried(true);
    if (isKey(key) && !pending) onImport(key);
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); submit(); }} noValidate data-testid="import-name">
      <Group gap="xs" align="flex-end" wrap="nowrap">
        <TextInput size="xs" style={{ flex: 1 }} label={t("skills.copyKey")} value={key} onChange={(event) => { setKey(event.currentTarget.value); }} error={tried && !isKey(key) ? t("skills.keyNeeded", { max: SKILL_KEY_MAX }) : undefined} required dir="ltr" data-autofocus />
        <Button type="submit" size="xs" loading={pending}>{t("skills.import.go")}</Button>
      </Group>
    </form>
  );
};

/** One skill that can be imported: what it is, where it was found, and the button that copies it. */
const FoundRow = ({ skill, naming, pending, onImport, onName }: Readonly<{ skill: FoundSkill; naming: boolean; pending: boolean; onImport: (as?: string) => void; onName: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const agentTitle = useAgentTitle();
  const needsName = skill.taken || !isKey(skill.key);
  return (
    <Stack component="li" gap={4} style={{ minWidth: 0, flex: "none" }} data-testid="found-skill" data-key={skill.key}>
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <Stack gap={0} style={{ minWidth: 0 }}>
          <Group gap={6} wrap="nowrap">
            <Text size="sm" fw={600} dir="ltr" truncate>{skill.key}</Text>
            {skill.host !== null && <Text size="xs" c="dimmed" style={{ flex: "none" }}>{agentTitle(skill.host)}</Text>}
          </Group>
          <Text size="xs" lineClamp={2} dir="auto">{skill.description}</Text>
          <PathText path={skill.folder} size="xs" c="dimmed" />
          {needsName && <Text size="xs" c="dimmed">{t(skill.taken ? "skills.import.taken" : "skills.import.unusable")}</Text>}
        </Stack>
        {!naming && (
          <Button size="compact-xs" variant="light" style={{ flex: "none" }} loading={pending} aria-label={t("skills.import.goOf", { key: skill.key })} onClick={() => { if (needsName) onName(); else onImport(); }}>
            {t(needsName ? "skills.import.rename" : "skills.import.go")}
          </Button>
        )}
      </Group>
      {naming && <NameField pending={pending} onImport={onImport} />}
    </Stack>
  );
};

/**
 * Imports a skill: one of those the agents on this computer already have, one in a folder the person
 * picks, or a `SKILL.md` file on its own. The copy is one of the person's own skills; nothing in it is
 * run, and where it came from is left as it is.
 */
export const ImportSkillDialog = ({ opened, onClose, onImported }: Readonly<{
  opened: boolean;
  onClose: () => void;
  /** Hears of the skill once it is one of the person's own. */
  onImported?: (skill: Skill) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const { t: tCommon } = useTranslation();
  const failureText = useFailureText();
  const queryClient = useQueryClient();
  const call = usePendingCall("skill.import");
  const [folder, setFolder] = useState<string | null>(null);
  const [picking, setPicking] = useState(false);
  const [sought, setSought] = useState("");
  const [importing, setImporting] = useState<Importing | null>(null);
  /** What a copy just made was made without, for the person to read before the window closes. */
  const [leftOut, setLeftOut] = useState<{ readonly key: string; readonly files: readonly string[] } | null>(null);
  const looked = useFoundSkills(folder, opened);
  const found = looked.data?.found ?? [];
  const problems = looked.data?.problems ?? [];
  const nothingFound = t(folder === null ? "skills.import.none" : "skills.import.noneInFolder");
  const shown = found.filter((skill) => isFound(sought, [skill.key, skill.description, skill.folder]));
  const close = () => {
    setFolder(null);
    setSought("");
    setImporting(null);
    setLeftOut(null);
    onClose();
  };
  const take = (from: string, request: SkillImport) => {
    if (call.pending) return;
    setImporting({ from, request, needsName: false });
    void call.run(async () => {
      try {
        const made = await importSkill(request);
        await refreshSkills(queryClient);
        onImported?.(made.skill);
        if (made.leftOut.length === 0) close();
        else setLeftOut({ key: made.skill.key, files: made.leftOut });
      } catch (cause) {
        if (errorCodeOf(cause) === ERROR_CODES.skillNameNeeded) setImporting({ from, request, needsName: true });
        throw cause;
      }
    });
  };
  /** A file of one skill, read here and sent as its text. */
  const takeFile = (file: File | null) => {
    if (file !== null) void file.text().then((text) => { take(file.name, { text }); });
  };
  const named = importing?.needsName === true ? importing : null;
  /** A file whose name is taken has no row of its own to ask for another in. */
  const namedFile = named !== null && "text" in named.request ? named : null;
  return (
    <Dialog opened={opened} onClose={close} title={t("skills.import.title")} size="lg">
      <Stack gap="sm" data-testid="import-skill">
        <Text size="xs" c="dimmed">{t("skills.import.intro")}</Text>
        {leftOut !== null && (
          <Alert color="blue" variant="light" role="status" data-testid="import-left-out">
            <Stack gap="xs" align="flex-start">
              <Text size="sm">{t("skills.import.leftOut", { key: leftOut.key, files: leftOut.files.join(", ") })}</Text>
              <Button size="compact-sm" variant="light" onClick={close}>{tCommon("actions.close")}</Button>
            </Stack>
          </Alert>
        )}
        <Group gap="xs">
          <Button size="xs" variant="default" leftSection={<IconFolder size={14} aria-hidden />} onClick={() => { setPicking(true); }}>{t("skills.import.folder")}</Button>
          <FileButton accept={SKILL_FILES} onChange={takeFile}>
            {(props) => <Button {...props} size="xs" variant="default" leftSection={<IconFileText size={14} aria-hidden />}>{t("skills.import.file")}</Button>}
          </FileButton>
          {folder !== null && <Button size="xs" variant="subtle" onClick={() => { setFolder(null); setSought(""); }}>{t("skills.import.agents")}</Button>}
        </Group>
        {call.error !== null && <StateView state={{ kind: "failed", message: failureText(call.error) }} />}
        {namedFile !== null && <NameField pending={call.pending} onImport={(as) => { take(namedFile.from, { ...namedFile.request, as }); }} />}
        <Text size="sm" fw={500}>{folder === null ? t("skills.import.found") : t("skills.import.inFolder")}</Text>
        {folder !== null && <PathText path={folder} size="xs" c="dimmed" />}
        <QueryState isPending={looked.isPending} error={looked.error} hasData={looked.data !== undefined} onRetry={() => void looked.refetch()} skeleton={<Text size="sm" c="dimmed">{t("skills.import.looking")}</Text>}>
          <Stack gap="xs">
            <FindField label={t("skills.search")} count={found.length} value={sought} onChange={setSought} />
            {shown.length === 0 && <Text size="xs" c="dimmed">{found.length === 0 ? nothingFound : tCommon("states.noMatch")}</Text>}
            {shown.length > 0 && (
              // It scrolls down only: a long path or description is cut, and the button beside it stays in sight.
              <Stack component="ul" gap="sm" m={0} p={0} pe="xs" mah="45dvh" style={{ listStyle: "none", overflowY: "auto", overflowX: "hidden" }}>
                {shown.map((skill) => (
                  <FoundRow
                    key={skill.folder}
                    skill={skill}
                    naming={named?.from === skill.folder}
                    pending={call.pending && importing?.from === skill.folder}
                    onName={() => { setImporting({ from: skill.folder, request: { folder: skill.folder }, needsName: true }); }}
                    onImport={(as) => { take(skill.folder, { folder: skill.folder, ...(as === undefined ? {} : { as }) }); }}
                  />
                ))}
              </Stack>
            )}
            {problems.map(({ folder: place, problem }) => (
              <Stack key={place} gap={0} data-testid="import-problem">
                <PathText path={place} size="xs" c="dimmed" />
                <Text size="xs" c="orange" dir="ltr">{problem}</Text>
              </Stack>
            ))}
          </Stack>
        </QueryState>
      </Stack>
      <FolderDialog opened={picking} title={t("skills.import.folderTitle")} error={null} onClose={() => { setPicking(false); }} onPick={(picked) => { setFolder(picked); setSought(""); setImporting(null); setPicking(false); }} />
    </Dialog>
  );
};
