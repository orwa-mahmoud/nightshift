import type { CatalogEntry } from "@contracts/catalogs";
import { SESSION_PURPOSES } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { Button, Stack, Text } from "@mantine/core";
import type { CatalogPlace } from "@shared/catalogs/scopes";
import { useProjectSession } from "@shared/chat/use-project-session";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { ProjectSelect, useChosenProject } from "@shared/catalogs/ProjectSelect";

/** Asks which project a hunt from a ready shift is for, then has an agent compose it in a conversation of its own. */
export const HuntDialog = ({ place, entry, onClose, onStarted }: Readonly<{ place: CatalogPlace; entry: CatalogEntry; onClose: () => void; onStarted: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const chosen = useChosenProject(place);
  const { start, failure } = useProjectSession(chosen.projectId ?? "", SESSION_PURPOSES.plan, t("hunt.needsAgent"));
  return (
    <Dialog opened onClose={onClose} title={t("hunt.title", { title: entry.title })} centered data-testid="hunt-dialog">
      <Stack gap="sm">
        {place === null ? <ProjectSelect label={t("dialog.project")} chosen={chosen} /> : <Text size="sm">{t("hunt.here")}</Text>}
        <DialogFooter note={failure !== null && <StateView state={{ kind: "failed", message: failure }} />}>
          <Button variant="default" onClick={onClose} disabled={start.isPending}>
            {t("dialog.cancel")}
          </Button>
          <Button disabled={chosen.projectId === null} loading={start.isPending} onClick={() => { start.mutate(t("hunt.message", { key: entry.key }), { onSuccess: onStarted }); }}>
            {t("hunt.go")}
          </Button>
        </DialogFooter>
      </Stack>
    </Dialog>
  );
};
