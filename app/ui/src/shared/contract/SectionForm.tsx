import type { PlanSection } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text, Textarea, TextInput } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { Blocks, PROSE } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { ChangedSince } from "@shared/ui/ChangedSince";
import { StateView } from "@shared/ui/StateView";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { useDeferredValue, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { EditedList, ListActions } from "@shared/plans/edited-list";
import classes from "./contract.module.css";
import { isSameHeading } from "./section";

/** A line that opens a section of its own, which the text of another cannot hold. */
const OWN_HEADING = /^##? /m;

/** What is written: the words above the contract's sections, a section it has, one it gets, or the gates. */
export type SectionPart = "opening" | "section" | "new" | "gates";

const ACTION_OF = { opening: "opening", section: "section", new: "section", gates: "gates" } as const satisfies Readonly<Record<SectionPart, keyof ListActions>>;

/**
 * Writes one part of a list's contract, or its gates, with how it will read beside it. A part someone else changed
 * meanwhile shows both, and what the contract could not hold is said beside its field, before it is sent.
 */
export const SectionForm = ({ list, part, section, taken, onClose }: Readonly<{ list: EditedList; part: SectionPart; section: PlanSection; /** The headings the contract has, none of which another section can take. */ taken: readonly string[]; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  /** What the form started from. */
  const [from, setFrom] = useState(section);
  const [text, setText] = useState(section.text);
  const [heading, setHeading] = useState(section.heading);
  /** The heading is still being typed, and may go on past the name of another. */
  const [isNaming, setNaming] = useState(false);
  const { setTyped, done, close, question } = useUnsaved(onClose);
  const saving = useActionClick(list.actions[ACTION_OF[part]], done);
  const read = useDeferredValue(text);
  const blocks = useMemo(() => parseBlocks(read), [read]);
  const isNew = part === "new";
  /** The opening and the gates have no heading of their own, and may be empty. */
  const isHeaded = part === "section" || isNew;
  const isTyped = text !== from.text || heading !== from.heading;
  useEffect(() => { setTyped(isTyped); }, [setTyped, isTyped]);
  const changedSince = !isNew && !saving.underway && section.revision !== from.revision;
  const called = taken.find((each) => !saving.underway && isSameHeading(each, heading) && !isSameHeading(each, from.heading));
  const holdsHeading = OWN_HEADING.test(text);
  const isWhole = !isHeaded || (heading.trim() !== "" && text.trim() !== "");
  const startFromNow = () => { setFrom(section); };
  const said = (): Readonly<Record<string, unknown>> => {
    if (!isHeaded) return { text, revision: from.revision };
    if (isNew) return { heading: heading.trim(), text };
    return { heading: from.heading, text, revision: from.revision, ...(heading.trim() === from.heading ? {} : { to: heading.trim() }) };
  };
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        saving.send({ ...list.on, ...said() });
      }}
    >
      <Stack gap="sm" data-testid="plan-text-editor">
        {changedSince && <ChangedSince now={section.text} onTheirs={() => { startFromNow(); setText(section.text); }} onMine={startFromNow} />}
        {isHeaded && (
          <TextInput
            label={t("edit.heading")}
            value={heading}
            onChange={(event) => { setHeading(event.currentTarget.value); }}
            readOnly={saving.pending}
            onFocus={() => { setNaming(true); }}
            onBlur={() => { setNaming(false); }}
            error={called === undefined || isNaming ? undefined : t("edit.headingTaken", { heading: called })}
            required
            autoFocus={isNew}
            dir="auto"
          />
        )}
        <div className={classes.sides}>
          <Textarea
            label={t(part === "gates" ? "gates.label" : "edit.text")}
            {...(part === "gates" ? { description: t("edit.hints.gates", { mark: "`" }), placeholder: t("edit.hints.gatesExample") } : {})}
            error={holdsHeading ? t("edit.ownHeading") : undefined}
            required={isHeaded}
            value={text}
            onChange={(event) => { setText(event.currentTarget.value); }}
            readOnly={saving.pending}
            autosize
            minRows={5}
            maxRows={22}
            autoFocus={!isNew}
            dir="auto"
          />
          <Stack gap={4} className={classes.reads} data-testid="section-preview">
            <Text size="sm" fw={500}>{t("section.preview")}</Text>
            <Text component="div" size="sm" className={classes.preview} dir="auto">
              {blocks.length === 0 ? <Text span size="sm" c="dimmed">{t("section.previewEmpty")}</Text> : <Blocks blocks={blocks} context={PROSE} />}
            </Text>
          </Stack>
        </div>
        {saving.problem !== null && !changedSince && <StateView state={{ kind: "failed", message: saving.problem }} />}
        <Group justify="flex-end" gap="xs">
          <Button size="xs" variant="default" disabled={saving.pending} onClick={close}>
            {tCommon("actions.cancel")}
          </Button>
          <Button size="xs" type="submit" loading={saving.pending} disabled={changedSince || called !== undefined || holdsHeading || !isWhole}>
            {tCommon("actions.save")}
          </Button>
        </Group>
      </Stack>
      {question}
    </form>
  );
};
