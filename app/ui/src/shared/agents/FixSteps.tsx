import { NAMESPACES } from "@core/constants";
import { Code, List, Stack, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";

/** What a person sets right in the agent itself, where the app has no command that does it. */
export const FIXES = {
  /** Its hooks do not run. */
  hooks: "hooks",
  /** It has no Nightshift. */
  install: "install",
  /** Its copy of Nightshift is old. */
  update: "update",
  /** Its copy was just updated. */
  updated: "updated",
} as const;
export type Fix = (typeof FIXES)[keyof typeof FIXES];

const REPOSITORY = "https://github.com/orwa-mahmoud/nightshift";

type StepKey =
  | "claudeEnable" | "claudeRestart"
  | "codexOpen" | "codexTrust" | "codexTerminal"
  | "cursorOn" | "cursorReload" | "cursorChat" | "cursorImport" | "cursorPaste" | "cursorSelect" | "cursorRefresh" | "cursorRestart" | "cursorAgain"
  | "antigravityEnable" | "antigravityChat";

interface Step {
  /** Its words, under `fix.steps` of the agents' texts. */
  readonly key: StepKey;
  /** What to type or paste, the same in every language. */
  readonly type?: string;
  /** It is a command of the agent for a terminal, which an account runs with its own folder named before it. */
  readonly terminal?: true;
}

const TRUST_HOOKS: readonly Step[] = [{ key: "codexOpen" }, { key: "codexTrust" }, { key: "codexTerminal", type: "/hooks" }];

/** The steps of each agent, in order. An agent that is missing here says its own one-line hint instead. */
const STEPS: Readonly<Record<Fix, Readonly<Record<string, readonly Step[] | undefined>>>> = {
  [FIXES.hooks]: {
    claude: [{ key: "claudeEnable", type: "claude plugin enable nightshift@nightshift", terminal: true }, { key: "claudeRestart" }],
    codex: TRUST_HOOKS,
    cursor: [{ key: "cursorOn" }, { key: "cursorReload" }, { key: "cursorChat" }],
    antigravity: [{ key: "antigravityEnable", type: "agy plugin enable nightshift" }, { key: "antigravityChat" }],
  },
  [FIXES.install]: {
    cursor: [{ key: "cursorImport" }, { key: "cursorPaste", type: REPOSITORY }, { key: "cursorSelect" }],
  },
  [FIXES.update]: {
    cursor: [{ key: "cursorRefresh", type: `agent plugin marketplace update ${REPOSITORY}` }, { key: "cursorRestart" }, { key: "cursorAgain" }],
  },
  [FIXES.updated]: {
    codex: TRUST_HOOKS,
  },
};

/** Whether the app knows the steps that set `fix` right in `host`. */
export const hasSteps = (fix: Fix, host: string): boolean => STEPS[fix][host] !== undefined;

/** The numbered steps that set one thing right in an agent, with what to type; `hint` stands in for an agent the app knows no steps of. */
export const FixSteps = ({ fix, host, hint = null, titled = true, prefix = "" }: Readonly<{ fix: Fix; host: string; hint?: string | null; /** False where what holds the steps already names them. */ titled?: boolean; /** What an account's terminal commands begin with. */ prefix?: string | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const steps = STEPS[fix][host];
  if (steps === undefined) return hint === null ? null : <Text size="sm" c="dimmed">{hint}</Text>;
  return (
    <Stack gap={4} data-testid="fix-steps">
      {titled && <Text size="sm" fw={600}>{t(`fix.title.${fix}`)}</Text>}
      <List type="ordered" size="sm" spacing={4}>
        {steps.map(({ key, type, terminal }) => (
          <List.Item key={key}>
            {t(`fix.steps.${key}`)}
            {type !== undefined && <Code block dir="ltr" mt={4} style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>{terminal === true ? `${prefix}${type}` : type}</Code>}
          </List.Item>
        ))}
      </List>
    </Stack>
  );
};
