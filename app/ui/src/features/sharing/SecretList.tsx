import type { SecretFind, SecretRecord } from "@contracts/sharing";
import { NAMESPACES } from "@core/constants";
import { Button } from "@mantine/core";
import type { Where } from "@shared/ui/parts";
import { useTranslation } from "react-i18next";
import { RecordChoice } from "./RecordChoice";
import { TakeOutOfGit } from "./TakeOutOfGit";

/** The records others get whose text seems to hold a password, key or token, each find by its kind and line and never its value, with what the person can do about the chosen ones. */
export const SecretList = ({ projectId, secrets, where, busy, onClean }: Readonly<{ projectId: string; secrets: readonly SecretRecord[]; where: Where; busy: boolean; onClean: (paths: readonly string[]) => void }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const found = ({ kind, line }: SecretFind) => t("sharing.secrets.find", { kind: t(`sharing.secrets.kinds.${kind}`), line });
  return (
    <RecordChoice
      title={t("sharing.secrets.title")}
      intro={t("sharing.secrets.intro")}
      color="red"
      records={secrets.map((one) => ({ path: one.path, holds: one.finds.map(found), fixed: one.fixed }))}
      canChoose={() => true}
      choose={(path) => t("sharing.secrets.choose", { path })}
      where={where}
      testId="sharing-secret"
      actions={(picked) => {
        const written = picked.filter(({ fixed }) => fixed === null);
        return (
          <>
            <Button size="xs" loading={busy} disabled={written.length === 0} onClick={() => { onClean(written.map(({ path }) => path)); }}>
              {t("sharing.secrets.clean")}
            </Button>
            <TakeOutOfGit projectId={projectId} files={picked.map(({ path }) => path)} />
          </>
        );
      }}
    />
  );
};
