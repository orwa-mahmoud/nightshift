import type { FindingDisposition } from "@contracts/findings";
import { FINDING_DISPOSITIONS } from "@contracts/findings";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Radio, Stack, TextInput } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { LongTitle } from "@shared/ui/LongTitle";
import { useActionClicks } from "@shared/catalog/use-action-click";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { byProject, findingKey, type ProjectFinding } from "./api";
import { FINDING_ACTIONS } from "./FindingActions";
import { useWhileShown } from "@shared/hooks/use-while-shown";

/** Closes one finding or several together: what became of them, each choice saying what it means, and the commit or the reason the log keeps. After a try that stopped halfway, only those of `findings` still in `open` are closed again. */
export const CloseDialog = ({ findings, open, onClose, onDone }: Readonly<{ findings: readonly ProjectFinding[]; open: readonly ProjectFinding[]; onClose: () => void; onDone: (as: FindingDisposition) => void }>) => {
  const { t } = useTranslation(NAMESPACES.findings);
  const { t: tCommon } = useTranslation();
  const [as, setAs] = useState<FindingDisposition>("fixed");
  const [note, setNote] = useState("");
  const closeThis = useWhileShown(onClose);
  const finish = () => {
    onDone(as);
    closeThis();
  };
  const closing = useActionClicks(FINDING_ACTIONS.closeMany, finish);
  const [tried, setTried] = useState(false);
  const missing = as !== "ignored" && note.trim() === "";
  const left = findings.filter((finding) => open.some((each) => findingKey(each) === findingKey(finding)));
  const hint = (): string | undefined => {
    if (as === "fixed") return t("close.commitHint");
    return as === "ignored" ? t("close.optional") : undefined;
  };
  return (
    <Dialog opened onClose={onClose} title={findings.length === 1 ? t("close.title") : t("close.titleMany", { number: findings.length })} radius="lg">
      <form
        noValidate
        onSubmit={(event) => {
          event.preventDefault();
          setTried(true);
          if (missing || closing.pending) return;
          const [first, ...rest] = byProject(left).map((asked) => ({ ...asked, as, note: note.trim() }));
          if (first === undefined) finish();
          else closing.send([first, ...rest]);
        }}
      >
        <Stack gap="md" data-testid="close-finding">
          <Stack gap={4} mah={160} style={{ overflow: "auto" }}>
            {findings.map((finding) => (
              <LongTitle key={findingKey(finding)} text={finding.title} fw={600} />
            ))}
          </Stack>
          <Radio.Group label={t("close.as")} value={as} onChange={(value) => { setAs(FINDING_DISPOSITIONS.find((each) => each === value) ?? "fixed"); }}>
            <Stack gap="xs" mt={6}>
              {FINDING_DISPOSITIONS.map((value) => (
                <Radio key={value} value={value} label={t(`disposition.${value}`)} description={t(`means.${value}`)} />
              ))}
            </Stack>
          </Radio.Group>
          <TextInput label={as === "fixed" ? t("close.commit") : t("close.why")} description={hint()} required={as !== "ignored"} error={tried && missing && (as === "fixed" ? t("close.commitNeeded") : t("close.whyNeeded"))} value={note} onChange={(event) => { setNote(event.currentTarget.value); }} readOnly={closing.pending} data-autofocus />
          <DialogFooter
            note={
              <>
                {closing.problem !== null && (
                  <Alert color="red" variant="light" role="alert">
                    {closing.problem}
                  </Alert>
                )}
              </>
            }
          >
            <Button variant="default" onClick={onClose} disabled={closing.pending}>
              {tCommon("actions.cancel")}
            </Button>
            <Button type="submit" loading={closing.pending}>
              {findings.length === 1 ? t("close.do") : t("close.doMany", { number: findings.length })}
            </Button>
          </DialogFooter>
        </Stack>
      </form>
    </Dialog>
  );
};
