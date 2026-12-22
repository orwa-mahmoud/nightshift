import type { ProjectSummary, SetupChoice, SetupRequest, SetupResponse } from "@contracts/projects";
import { SETUP_CHOICES } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Alert, Button, Code, Collapse, Group, NumberInput, Select, Stack, Switch, Text, TextInput } from "@mantine/core";
import { recordsOf } from "@shared/projects/use-projects";
import { Dialog } from "@shared/ui/Dialog";
import { IconChevronDown } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** The mode the folder decides for itself: a Git repository works as one, a folder of notes as artifacts. */
const BY_FOLDER = "by-folder";

type Chosen = Readonly<Record<SetupChoice, string>>;

const SHIPPED: Chosen = {
  mode: BY_FOLDER,
  verificationProfile: SETUP_CHOICES.verificationProfile[0],
  execution: SETUP_CHOICES.execution[0],
  toolingPolicy: SETUP_CHOICES.toolingPolicy[0],
};

/** The choices a person makes on the first day; the others wait behind one press, on the values Nightshift ships with. */
const FIRST: readonly SetupChoice[] = ["mode", "verificationProfile"];
const LATER: readonly SetupChoice[] = ["execution", "toolingPolicy"];

/** The words of every option, in the order shown; the shipped one leads. */
const OPTION_WORDS = {
  mode: { [BY_FOLDER]: "setup.mode.options.by-folder", repository: "setup.mode.options.repository", artifact: "setup.mode.options.artifact" },
  verificationProfile: {
    fast: "setup.verificationProfile.options.fast",
    balanced: "setup.verificationProfile.options.balanced",
    strict: "setup.verificationProfile.options.strict",
  },
  execution: { "run-direct": "setup.execution.options.run-direct", "review-first": "setup.execution.options.review-first" },
  toolingPolicy: {
    "auto-add": "setup.toolingPolicy.options.auto-add",
    "review-missing": "setup.toolingPolicy.options.review-missing",
    "existing-tools": "setup.toolingPolicy.options.existing-tools",
  },
} as const satisfies { [C in SetupChoice]: Record<(typeof SETUP_CHOICES)[C][number], string> & Record<string, string> };

/** Only what differs from the shipped values is sent, so the command decides everything else; `folder` is null while the one shown stands. */
const requestOf = (projectId: string, chosen: Chosen, hours: number | null, worktree: boolean, removeMerged: boolean, folder: string | null): SetupRequest => {
  const differing = Object.fromEntries([...FIRST, ...LATER].filter((choice) => chosen[choice] !== SHIPPED[choice]).map((choice) => [choice, chosen[choice]]));
  return { projectId, ...differing, ...(hours === null ? {} : { hours }), ...(worktree ? { worktree: true } : {}), ...(removeMerged ? {} : { autoRemoveMergedWorktrees: false }), ...(folder === null ? {} : { recordsFolder: folder }) };
};

interface SetupDialogProps {
  readonly project: ProjectSummary | null;
  readonly onClose: () => void;
  /** Sets the project up with these choices; answers what the command said. */
  readonly onSetUp: (request: SetupRequest) => Promise<SetupResponse | undefined>;
  /** Hands the setup to an agent in a chat instead. */
  readonly onChat: (project: ProjectSummary) => void;
}

/**
 * A project's setup on one screen: the choices of the first day in view and the rest one press away,
 * each with its shipped value and a line saying what it decides. Setting up runs the same
 * `ns setup-project` a terminal would; a chat with an agent stays one click away for a setup that needs a
 * conversation.
 */
export const SetupDialog = ({ project, onClose, onSetUp, onChat }: SetupDialogProps) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const [chosen, setChosen] = useState<Chosen>(SHIPPED);
  const [hours, setHours] = useState<number | null>(null);
  const [worktree, setWorktree] = useState(false);
  const [removeMerged, setRemoveMerged] = useState(true);
  const [more, setMore] = useState(false);
  const [working, setWorking] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  // The folder a project without records would use: the default one, or the one chosen for it that is not there.
  const records = recordsOf(project ?? undefined);
  const shownFolder = records?.name;
  const [folder, setFolder] = useState(shownFolder ?? "");
  const goneFolder = records === null || records.trouble === null ? null : records.folder;

  const optionsOf = (choice: SetupChoice) => Object.entries(OPTION_WORDS[choice]).map(([value, words]) => ({ value, label: t(words) }));

  const setUp = async () => {
    if (project === null) return;
    setWorking(true);
    setRefusal(null);
    try {
      const typed = folder.trim();
      const answer = await onSetUp(requestOf(project.id, chosen, hours, worktree, removeMerged, typed === "" || typed === shownFolder ? null : typed));
      if (answer === undefined) return;
      if (answer.done) onClose();
      else setRefusal(answer.said);
    } finally {
      setWorking(false);
    }
  };

  const choiceOf = (choice: SetupChoice) => (
    <Select
      key={choice}
      label={t(`setup.${choice}.label`)}
      description={t(`setup.${choice}.hint`)}
      data={optionsOf(choice)}
      value={chosen[choice]}
      allowDeselect={false}
      onChange={(value) => { if (value !== null) setChosen((before) => ({ ...before, [choice]: value })); }}
    />
  );

  return (
    <Dialog opened={project !== null} onClose={onClose} title={project === null ? "" : t("setup.title", { name: project.name })} size="lg">
      {project !== null && (
        <Stack gap="md" data-testid="project-setup">
          <Text size="sm" c="dimmed">
            {t("setup.intro")}
          </Text>
          {FIRST.map(choiceOf)}
          {goneFolder !== null && (
            <Alert color="orange" variant="light" data-testid="setup-folder-gone">
              <Text size="sm">{t("setup.recordsFolder.gone", { folder: leftToRight(goneFolder) })}</Text>
            </Alert>
          )}
          {shownFolder !== undefined && (
            <TextInput label={t("setup.recordsFolder.label")} description={t("setup.recordsFolder.hint")} dir="ltr" value={folder} onChange={(event) => { setFolder(event.currentTarget.value); }} />
          )}
          <Text size="xs" c="dimmed">
            {t("setup.later")}
          </Text>
          <Button variant="subtle" size="compact-sm" style={{ alignSelf: "flex-start" }} aria-expanded={more} rightSection={<IconChevronDown size={14} style={{ transform: more ? "rotate(180deg)" : undefined }} />} onClick={() => { setMore(!more); }}>
            {t("setup.more")}
          </Button>
          <Collapse expanded={more}>
            <Stack gap="md">
              {LATER.map(choiceOf)}
              <NumberInput
                label={t("setup.hours.label")}
                description={t("setup.hours.hint")}
                placeholder={t("setup.hours.none")}
                min={1}
                allowDecimal={false}
                allowNegative={false}
                value={hours ?? ""}
                onChange={(value) => { setHours(typeof value === "number" && value > 0 ? value : null); }}
              />
              <Switch
                label={t("setup.worktree.label")}
                description={t("setup.worktree.hint")}
                checked={worktree}
                onChange={(event) => { setWorktree(event.currentTarget.checked); }}
              />
              <Switch
                label={t("setup.autoRemoveMergedWorktrees.label")}
                description={t("setup.autoRemoveMergedWorktrees.hint")}
                checked={removeMerged}
                onChange={(event) => { setRemoveMerged(event.currentTarget.checked); }}
              />
            </Stack>
          </Collapse>
          {refusal !== null && (
            <Alert color="red" variant="light" title={t("setup.refused")}>
              <Code block dir="ltr" data-testid="project-setup-refused">
                {refusal}
              </Code>
            </Alert>
          )}
          <Group justify="space-between" wrap="wrap">
            <Button variant="subtle" onClick={() => { onChat(project); onClose(); }}>
              {t("setup.chat")}
            </Button>
            <Button loading={working} onClick={() => void setUp()}>
              {t("setup.go")}
            </Button>
          </Group>
        </Stack>
      )}
    </Dialog>
  );
};
