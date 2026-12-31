import type { RuleSetting } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { AskingRow, isAsking } from "./AskingRow";
import type { SettingsPlace } from "./rules";
import { RuleSettingRow } from "./RuleSettingRow";
import type { Branch, SettingsTree } from "./settings-tree";
import classes from "./settings.module.css";

export interface PlaceProps {
  readonly projectId: string;
  /** What the project calls its records folder. */
  readonly records: string | undefined;
  readonly place: SettingsPlace;
  readonly tree: SettingsTree;
  /** Whether the shift has ended, so nothing can change any more. */
  readonly ended: boolean;
  /** The agents whose workers keep every tool, by the names a person reads. */
  readonly hostsWithoutToolSelection: readonly string[];
  /** What stands under the choice of a profile on a plan or a shift. */
  readonly underProfile?: ReactNode;
}

/** Whether a setting chooses a worker's tools. */
const isToolSelection = ({ setting }: Branch): boolean => setting.name.startsWith("agents.toolSelection.");

/** The line that names the agents whose workers keep every tool, because their tools cannot be chosen; nothing when there are none. */
const KeepsEveryTool = ({ hosts }: Readonly<{ hosts: readonly string[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  if (hosts.length === 0) return null;
  const named = format.either(hosts);
  return (
    <Text size="xs" c="dimmed" py={6} data-testid="keeps-every-tool">
      {t("rules.keepsEveryTool", { hosts: named })}
    </Text>
  );
};

/** Settings one under the other, each followed by the ones its choice makes count. The answers to each agent's questions are one setting to a person. */
const Lines = ({ branches, ...at }: PlaceProps & Readonly<{ branches: readonly Branch[] }>) => {
  const asking = branches.filter(({ setting }) => isAsking(setting));
  const [first] = asking;
  /** Every agent's answer, also when a search names one of them alone. */
  const answers: readonly RuleSetting[] = at.tree.all.filter((setting) => setting.counts && isAsking(setting));
  return (
    <div className={classes.settings}>
      {branches.filter((branch) => branch === first || !asking.includes(branch)).map((branch) => (
        <div key={branch.setting.name} className={classes.setting}>
          {branch === first ? <AskingRow projectId={at.projectId} place={at.place} answers={answers} ended={at.ended} /> : <RuleSettingRow setting={branch.setting} {...at} />}
          {branch.under.length > 0 && (
            <div className={classes.under}>
              <Lines branches={branch.under} {...at} />
            </div>
          )}
        </div>
      ))}
    </div>
  );
};

export const Branches = (props: PlaceProps & Readonly<{ branches: readonly Branch[] }>) => (
  <>
    <Lines {...props} />
    {props.branches.some(isToolSelection) && <KeepsEveryTool hosts={props.hostsWithoutToolSelection} />}
  </>
);
