import { TOLD_LOCKS, type ToldFile, type ToldLock } from "@contracts/told";
import { NAMESPACES } from "@core/constants";
import { Button, Code, Stack, Text, Textarea } from "@mantine/core";
import { useFailureText } from "@shared/api/failure";
import { usePathInWords } from "@shared/projects/use-shown-path";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { IconPencil, IconTrash } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { deleteToldFile, refreshTold, saveToldFile, useToldFile } from "./api";
import classes from "./told.module.css";

/** A text the person opened: the file it is in, or `words` for one that is in none. */
export interface OpenedText {
  readonly name: string;
  readonly path: string | null;
  readonly words: string;
  readonly lock: ToldLock | null;
}

const ROWS = 18;

const Words = ({ children }: Readonly<{ children: string }>) => (
  // Focusable, so a long text scrolls from the keyboard too.
  <Code block className={classes.text ?? ""} dir="auto" tabIndex={0} data-testid="told-text">
    {children}
  </Code>
);

/** Why a text is not changed from the app. */
const LockNote = ({ lock, isInFile }: Readonly<{ lock: ToldLock; isInFile: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  return (
    <Text size="xs" c="dimmed" role="note" data-testid="told-lock">
      {t(lock === TOLD_LOCKS.agent && !isInFile ? "locks.builtIn" : `locks.${lock}`)}
    </Text>
  );
};

/** Says what goes with the file, and names it, before it is deleted for good. */
const DeleteNote = ({ file }: Readonly<{ file: ToldFile }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const inWords = usePathInWords();
  return (
    <Stack gap={6}>
      <span>{t("delete.names", { path: inWords(file.removes) })}</span>
      {file.removes !== file.path && <span>{t("delete.folder", { files: file.files })}</span>}
      {file.linkTo !== null && file.removes === file.path && <span>{t("delete.link", { path: inWords(file.linkTo) })}</span>}
      {file.index !== null && <span>{t("delete.index", { path: inWords(file.index) })}</span>}
      <span>{t("delete.forGood")}</span>
    </Stack>
  );
};

/** One file: read, changed and deleted. */
const FileText = ({ name, file, onTyped, onGone, onRead }: Readonly<{ name: string; file: ToldFile; onTyped: (isTyped: boolean) => void; onGone: () => void; onRead: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const { t: tCommon } = useTranslation();
  const failure = useFailureText();
  const queryClient = useQueryClient();
  const inWords = usePathInWords();
  /** The new text and the one it was made from; null while the file is only read. */
  const [draft, setDraft] = useState<{ readonly text: string; readonly was: string } | null>(null);
  const [asking, setAsking] = useState(false);
  const leave = () => {
    setDraft(null);
    onTyped(false);
  };
  const save = useMutation({
    mutationFn: (change: { readonly text: string; readonly was: string }) => saveToldFile({ path: file.path, ...change }),
    onSuccess: async () => {
      await refreshTold(queryClient);
      leave();
    },
  });
  const remove = useMutation({
    mutationFn: () => deleteToldFile(file.path),
    onSuccess: async () => {
      onGone();
      await refreshTold(queryClient, file.path);
    },
  });
  const failed = save.error ?? remove.error;
  const problem = failed !== null && (
    <Text size="sm" c="red" role="alert">
      {failure(failed)}
    </Text>
  );
  return (
    <Stack gap="sm">
      <PathText path={file.path} size="xs" c="dimmed" />
      {file.linkTo !== null && <Text size="xs">{t("linkTo", { path: inWords(file.linkTo) })}</Text>}
      {draft === null ? (
        <Words>{file.text}</Words>
      ) : (
        <Textarea
          label={t("text")}
          data-autofocus
          autosize
          minRows={ROWS}
          maxRows={ROWS}
          dir="auto"
          classNames={{ input: classes.field ?? "" }}
          value={draft.text}
          onChange={(event) => {
            const text = event.currentTarget.value;
            setDraft({ ...draft, text });
            onTyped(text !== draft.was);
          }}
        />
      )}
      {save.isSuccess && draft === null && (
        <Text size="xs" c="teal" role="status">
          {t("saved")}
        </Text>
      )}
      {file.lock !== null && <LockNote lock={file.lock} isInFile />}
      {file.lock === null && draft === null && (
        <DialogFooter note={problem}>
          <Button variant="subtle" color="red" leftSection={<IconTrash size={16} />} loading={remove.isPending} onClick={() => { setAsking(true); }}>
            {t("actions.delete")}
          </Button>
          <Button leftSection={<IconPencil size={16} />} onClick={() => { save.reset(); setDraft({ text: file.text, was: file.text }); }}>
            {t("actions.edit")}
          </Button>
        </DialogFooter>
      )}
      {draft !== null && (
        <DialogFooter note={problem}>
          {save.isError && (
            <Button variant="subtle" onClick={() => { leave(); save.reset(); onRead(); }}>
              {t("actions.readAgain")}
            </Button>
          )}
          <Button variant="default" onClick={() => { leave(); save.reset(); }}>
            {tCommon("actions.cancel")}
          </Button>
          <Button loading={save.isPending} disabled={draft.text === draft.was} onClick={() => { save.mutate(draft); }}>
            {t("actions.save")}
          </Button>
        </DialogFooter>
      )}
      <ConfirmDialog opened={asking} title={t("delete.title", { name })} body={<DeleteNote file={file} />} action={t("actions.delete")} onClose={() => { setAsking(false); }} onConfirm={() => { remove.mutate(); }} />
    </Stack>
  );
};

/** The full text of one thing an agent is told, with the ways to change it where it is the person's to change. */
export const TextDialog = ({ text, onClose }: Readonly<{ text: OpenedText | null; onClose: () => void }>) => {
  const file = useToldFile(text?.path ?? null);
  const { setTyped, done, close, question } = useUnsaved(onClose);
  return (
    <>
      <Dialog opened={text !== null} onClose={close} title={text?.name} size="xl">
        {text?.path === null && (
          <Stack gap="sm">
            <Words>{text.words}</Words>
            {text.lock !== null && <LockNote lock={text.lock} isInFile={false} />}
          </Stack>
        )}
        {typeof text?.path === "string" && (
          <QueryState isPending={file.isPending} error={file.error} hasData={file.data !== undefined} onRetry={() => void file.refetch()}>
            {file.data !== undefined && <FileText key={file.data.path} name={text.name} file={file.data} onTyped={setTyped} onGone={done} onRead={() => void file.refetch()} />}
          </QueryState>
        )}
      </Dialog>
      {question}
    </>
  );
};
