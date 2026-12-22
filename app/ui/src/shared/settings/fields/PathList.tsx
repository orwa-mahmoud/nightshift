import type { RuleSettingPath } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack } from "@mantine/core";
import { PathText } from "@shared/ui/PathText";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Save } from "./field";
import { ListLines } from "./ListLines";
import { PathDialog } from "./PathDialog";
import { useWordCheck } from "./WordList";

interface Props {
  /** The name of the setting the list is for. */
  readonly setting: string;
  /** The folder its paths start from. */
  readonly from: string | null;
  readonly label: string;
  readonly paths: readonly string[];
  /** Whether the list holds folders or files. */
  readonly path: RuleSettingPath;
  readonly ordered: boolean;
  readonly empty: string;
  readonly disabled: boolean;
  /** Why the last list sent was refused. */
  readonly refusal: string | null;
  readonly onSave: Save;
  /** What more a line says of its path. */
  readonly renderDetail?: (path: string) => ReactNode;
}

/** A list of folders or files, each picked on the disk. */
export const PathList = ({ setting, from, label, paths, path, ordered, empty, disabled, refusal, onSave, renderDetail }: Props) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const check = useWordCheck();
  /** The line whose path is being picked: one of the list's, or the next one for a new path. */
  const [asked, setAsked] = useState<number | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [isSent, setIsSent] = useState(false);
  const ask = (index: number | null) => {
    setProblem(null);
    setIsSent(false);
    setAsked(index);
  };
  const pick = (picked: string) => {
    const at = asked ?? paths.length;
    const found = check(picked, paths.filter((_, index) => index !== at));
    setProblem(found);
    if (found !== null) return;
    setIsSent(true);
    onSave(at === paths.length ? [...paths, picked] : paths.map((each, index) => (index === at ? picked : each)), () => { ask(null); });
  };
  return (
    <>
      <ListLines
        label={label}
        items={paths}
        nameOf={(each) => each}
        ordered={ordered}
        empty={empty}
        disabled={disabled}
        onChange={onSave}
        renderLine={(each, index) => (
          <Stack gap={2}>
            <Group gap="xs" wrap="nowrap" justify="space-between">
              <PathText path={each} size="xs" />
              <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} aria-label={t("rules.list.changeOne", { name: each })} disabled={disabled} onClick={() => { ask(index); }}>
                {t("rules.list.change")}
              </Button>
            </Group>
            {renderDetail?.(each)}
          </Stack>
        )}
      >
        <Button size="xs" variant="light" style={{ alignSelf: "flex-start" }} disabled={disabled} onClick={() => { ask(paths.length); }}>
          {t(`rules.list.addPath.${path}`)}
        </Button>
      </ListLines>
      <PathDialog setting={setting} from={from} path={path} opened={asked !== null} title={label} error={problem ?? (isSent ? refusal : null)} onClose={() => { ask(null); }} onPick={pick} />
    </>
  );
};
