import type { FixedRecord } from "@contracts/sharing";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Alert, Badge, Checkbox, Group, Text } from "@mantine/core";
import { ChooseAll } from "@shared/ui/ChooseAll";
import { Folded } from "@shared/ui/Folded";
import { ListRow, WrappedPath } from "@shared/ui/listed";
import { Part, type Where } from "@shared/ui/parts";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

/** One record to look at before a push: what was found in it, and why it is not written again, when it is not. */
export interface FoundRecord {
  readonly path: string;
  /** Each thing found, in a few words. */
  readonly holds: readonly string[];
  readonly fixed: FixedRecord | null;
}

/** Records that hold something others should not get, and the person's choice among them. `actions` draws what can be done with the chosen ones. Nothing shows when there are none. */
export const RecordChoice = ({ title, intro, color, records, canChoose, choose, where, testId, actions }: Readonly<{
  title: string;
  intro: string;
  color: string;
  records: readonly FoundRecord[];
  canChoose: (record: FoundRecord) => boolean;
  /** What the box of a record is called to a screen reader, given its path. */
  choose: (path: string) => string;
  where: Where;
  testId: string;
  actions: (picked: readonly FoundRecord[]) => ReactNode;
}>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  if (records.length === 0) return null;
  const all = records.filter(canChoose);
  const picked = all.filter(({ path }) => chosen.includes(path));
  const paths = picked.map(({ path }) => path);
  return (
    <Part title={title}>
      <Alert color={color} variant="light">{intro}</Alert>
      <ChooseAll all={all.map(({ path }) => path)} chosen={paths} onChange={setChosen} />
      <Folded items={records}>
        {(record) => (
          <ListRow key={record.path} testId={testId}>
            {canChoose(record) ? (
              <Checkbox
                label={<WrappedPath path={where(record.path)} />}
                aria-label={choose(leftToRight(where(record.path)))}
                checked={paths.includes(record.path)}
                onChange={(event) => { setChosen(event.currentTarget.checked ? [...paths, record.path] : paths.filter((path) => path !== record.path)); }}
              />
            ) : (
              <WrappedPath path={where(record.path)} />
            )}
            <Group gap={6}>
              {record.holds.map((held) => (
                <Badge key={held} size="sm" variant="light" color="gray" tt="none" fw={500}>
                  {held}
                </Badge>
              ))}
            </Group>
            {record.fixed !== null && <Text size="xs">{t(`sharing.naming.fixed.${record.fixed}`)}</Text>}
          </ListRow>
        )}
      </Folded>
      {all.length > 0 && <Group gap="sm" align="flex-start">{actions(picked)}</Group>}
    </Part>
  );
};
