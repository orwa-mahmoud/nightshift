import type { ScheduleSummary } from "@contracts/schedules";
import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Button, Stack } from "@mantine/core";
import { AGENT_FLAGS, useSeatOffer } from "@shared/agents/use-seat-offer";
import { useClick } from "@shared/catalog/use-click";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { useHeldWords } from "@shared/ui/held-words";
import { StateView } from "@shared/ui/StateView";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { scheduleKeyOf } from "./api";
import { argumentsOf, type ChangeValues, doesOf, isOnProject, type PlanPreset, valuesOf, wrongWith } from "./form-values";
import { changedArguments } from "./schedule-arguments";
import { WhenFields } from "./schedule-fields";
import { MoreFields, NameFields, WhatFields } from "./schedule-form-parts";

/** The first field with something wrong in it: a control marked so, or the first control of a group marked so. */
const FIRST_WRONG = '[aria-invalid="true"], [data-problem] input';

/**
 * The form a schedule is made with. With `schedule` it opens filled in with that one, and changes it.
 * One that starts a plan takes the plan's name and runs once, as a plan is worked.
 */
export const ScheduleDialogForm = ({ opened, onClose, preset = null, schedule = null }: Readonly<{ opened: boolean; onClose: () => void; preset?: PlanPreset | null; schedule?: ScheduleSummary | null }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const { call, error, busy } = useClick();
  /** What the form opened with, which says what the person changed. */
  const [opening] = useState(() => valuesOf(schedule, preset));
  const [values, setValues] = useState(opening);
  const change = useCallback<ChangeValues>((changed) => { setValues((current) => ({ ...current, ...changed })); }, []);
  const [more, setMore] = useState(false);
  /** How many times the person asked to save: what is wrong shows from the first. */
  const [asked, setAsked] = useState(0);
  const [leaving, setLeaving] = useState(false);
  const form = useRef<HTMLFormElement>(null);
  useEffect(() => {
    if (asked > 0) form.current?.querySelector<HTMLElement>(FIRST_WRONG)?.focus();
  }, [asked]);

  const does = doesOf(values);
  const startsPlan = does === "plan";
  const offer = useSeatOffer(values.seat, { use: startsPlan ? "shift" : "chat", role: startsPlan ? MODEL_ROLES.coordinator : MODEL_ROLES.chat, projectId: isOnProject(values) ? values.where : null });
  const problems = asked === 0 ? {} : wrongWith(values, schedule);

  const save = () => {
    if (busy !== null) return;
    setAsked((count) => count + 1);
    const wrong = wrongWith(values, schedule);
    const cannot = does !== "clean" && offer.agentFlag === AGENT_FLAGS.cannot;
    // What is wrong among the further options shows them.
    if (cannot || wrong.context !== undefined || wrong.limit !== undefined) setMore(true);
    if (cannot || Object.keys(wrong).length > 0) return;
    const args = argumentsOf(values, schedule === null);
    if (schedule === null) {
      call("schedule.add", Object.fromEntries(Object.entries(args).filter(([, value]) => value !== undefined)), onClose);
      return;
    }
    const changed = changedArguments(argumentsOf(opening, false), args);
    if (Object.keys(changed).length === 0) onClose();
    else call("schedule.change", { ...changed, schedule: scheduleKeyOf(schedule) }, onClose);
  };

  /** Whether something was written for the agent, which is dropped only on the person's word. */
  const isWritten = values.prompt !== opening.prompt || values.context !== opening.context;
  useHeldWords(opened && isWritten);
  const close = () => {
    if (isWritten) setLeaving(true);
    else onClose();
  };
  const part = { values, problems, saving: busy !== null, onChange: change };

  return (
    <>
      <Dialog opened={opened} onClose={close} size="lg" title={schedule === null ? t("form.title") : t("form.changeTitle", { name: schedule.name })}>
        <form ref={form} noValidate onSubmit={(event) => { event.preventDefault(); save(); }}>
          <Stack gap="md">
            <NameFields {...part} schedule={schedule} />
            <WhenFields values={values} problems={problems} onChange={change} />
            <WhatFields {...part} />
            <MoreFields {...part} offer={offer} opened={more} onToggle={() => { setMore((value) => !value); }} />
            <DialogFooter note={error !== null && <StateView state={{ kind: "failed", message: error }} />}>
              <Button type="submit" loading={busy !== null}>
                {t(schedule === null ? "form.save" : "form.saveChanges")}
              </Button>
            </DialogFooter>
          </Stack>
        </form>
      </Dialog>
      <ConfirmDialog opened={leaving} title={t("form.leave.title")} body={t("form.leave.body")} action={t("form.leave.action")} onClose={() => { setLeaving(false); }} onConfirm={onClose} />
    </>
  );
};
