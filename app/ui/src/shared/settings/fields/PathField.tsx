import type { RuleSettingPath } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { Save } from "./field";
import { PathDialog } from "./PathDialog";
import { TypedField } from "./TypedField";

interface Props {
  /** The name of the setting the path is for. */
  readonly setting: string;
  /** The folder its paths start from. */
  readonly from: string | null;
  readonly label: string;
  /** The path that is saved; empty for none. */
  readonly value: string;
  /** Whether it names a folder or a file. */
  readonly path: RuleSettingPath;
  readonly disabled: boolean;
  /** Why the last path sent was refused. */
  readonly refusal: string | null;
  readonly onSave: Save;
}

const anyPath = (): null => null;

/** One folder or file: its path, written or picked on the disk. */
export const PathField = ({ setting, from, label, value, path, disabled, refusal, onSave }: Props) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [picking, setPicking] = useState(false);
  const [isSent, setIsSent] = useState(false);
  const close = () => {
    setPicking(false);
    setIsSent(false);
  };
  return (
    <>
      <Group gap="xs" wrap="nowrap" align="flex-start">
        <TypedField label={label} start={value} width={220} disabled={disabled} check={anyPath} onSave={(typed) => { onSave(typed.trim()); }} />
        <Button size="xs" variant="light" style={{ flex: "none" }} aria-label={t("rules.list.pickPath", { name: label })} disabled={disabled} onClick={() => { setPicking(true); }}>
          {t(`rules.list.choosePath.${path}`)}
        </Button>
      </Group>
      <PathDialog
        setting={setting}
        from={from}
        path={path}
        opened={picking}
        title={label}
        error={isSent ? refusal : null}
        onClose={close}
        onPick={(picked) => {
          setIsSent(true);
          onSave(picked, close);
        }}
      />
    </>
  );
};
