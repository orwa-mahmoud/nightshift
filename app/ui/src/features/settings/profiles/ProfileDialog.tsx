import type { Catalog, CatalogEntryDetail, ProfileUse } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Group, Stack } from "@mantine/core";
import { useCatalogEntry } from "@shared/catalogs/api";
import { EntryForm } from "@shared/catalogs/EntryForm";
import { pickOptions } from "@shared/catalogs/pick-options";
import { EntryProblems } from "@shared/catalogs/Problems";
import { scopeOf } from "@shared/catalogs/scopes";
import { ConfirmButton } from "@shared/ui/ConfirmButton";
import { Dialog } from "@shared/ui/Dialog";
import { QueryState } from "@shared/ui/QueryState";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { useTranslation } from "react-i18next";
import { deleteProfile, usesProfile } from "./api";
import { DeletionNote } from "./ProfileCard";

interface Props {
  readonly catalog: Catalog;
  readonly catalogs: readonly Catalog[];
  readonly projects: readonly ProfileUse[];
  readonly profileKey: string;
  readonly onChange: (run: () => Promise<unknown>) => void;
  readonly onClose: () => void;
}

/** A profile's name, description and text. A broken one has no card to choose its parts on, so they are asked for here and it can be deleted here. */
const Editing = ({ catalog, catalogs, projects, detail, onChange, onClose, onTyped }: Readonly<Omit<Props, "profileKey"> & { detail: CatalogEntryDetail; onTyped: (isTyped: boolean) => void }>) => {
  const { t: tCatalogs } = useTranslation(NAMESPACES.catalogs);
  const { entry, problems } = detail;
  const broken = problems.length > 0;
  const users = projects.filter((project) => usesProfile(project, entry.key));
  return (
    <Stack gap="md">
      <EntryProblems problems={problems} />
      {broken && scopeOf(entry.source) !== null && (
        <Group>
          <ConfirmButton
            variant="light"
            size="xs"
            label={tCatalogs("entry.delete")}
            title={tCatalogs("dialog.deleteEntry", { title: entry.title })}
            body={<DeletionNote entry={entry} users={users} />}
            onConfirm={() => {
              onChange(() => deleteProfile(entry, users));
              onClose();
            }}
          />
        </Group>
      )}
      <EntryForm place={null} catalog={catalog} entry={entry} text={detail.text} onDone={() => { onClose(); }} onTyped={(draft) => { onTyped(draft !== null); }} intro={false} facts={broken ? catalog.factNames : []} options={(fact) => pickOptions(catalogs, fact)} />
    </Stack>
  );
};

/** One profile open to be written, over the list. It asks before it closes over words that are not saved. */
export const ProfileDialog = ({ profileKey, catalog, onClose, ...rest }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { setTyped, done, close, question } = useUnsaved(onClose);
  const detail = useCatalogEntry(null, catalog.name, profileKey);
  // The form starts from the file as it is now, never from an earlier read that a choice on the card has changed since.
  const read = detail.isFetching && !detail.isFetchedAfterMount ? undefined : detail.data;
  return (
    <>
      <Dialog opened onClose={close} title={t("profiles.edit")} size="xl" data-testid="profile-dialog">
        <QueryState isPending={read === undefined} error={detail.error} hasData={read !== undefined} onRetry={() => void detail.refetch()}>
          {read !== undefined && <Editing catalog={catalog} onClose={done} onTyped={setTyped} detail={read} {...rest} />}
        </QueryState>
      </Dialog>
      {question}
    </>
  );
};
