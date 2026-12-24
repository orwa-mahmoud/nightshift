import { NAMESPACES } from "@core/constants";
import { ActionIcon, Button, Group, Stack, Switch, Text, Textarea, TextInput } from "@mantine/core";
import { IconPlus, IconX } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "../ui/ConfirmButton";
import classes from "./sections-editor.module.css";
import type { SectionsEdit } from "./use-sections";

const ICON = 14;

interface Props {
  readonly edited: SectionsEdit;
  /** Whether the lines before the first section are asked for. */
  readonly intro?: boolean;
  /** Whether a section without a heading says that it needs one. */
  readonly checked?: boolean;
  /** Whether the text is on its way to be saved, so nothing more can be written in it. */
  readonly locked?: boolean;
}

/** A Markdown text's sections as fields, one for each heading and what it says, or the whole text as it is written. */
export const SectionsEditor = ({ edited, intro = true, checked = false, locked = false }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const { parts, raw } = edited;
  /** The section whose removal is being asked about: one that holds words. */
  const [removing, setRemoving] = useState<number | null>(null);
  return (
    <Stack gap="sm" data-testid="entry-sections">
      <Group justify="space-between" wrap="nowrap">
        <Text fw={600} size="sm">
          {t("editor.sections")}
        </Text>
        <Switch size="sm" label={t("editor.raw")} checked={raw !== null} disabled={locked} onChange={(event) => { if (event.currentTarget.checked) edited.showRaw(); else edited.showFields(); }} />
      </Group>
      {raw === null ? (
        <>
          {intro && parts.intro.trim() !== "" && (
            <Textarea label={t("editor.intro")} value={parts.intro} readOnly={locked} onChange={(event) => { edited.setIntro(event.currentTarget.value); }} autosize minRows={2} dir="auto" />
          )}
          {parts.sections.map((section) => (
            <div key={section.id} className={classes.section} data-testid="entry-section">
              <Group gap="xs" wrap="nowrap">
                <TextInput aria-label={t("editor.heading")} placeholder={t("editor.heading")} value={section.heading} readOnly={locked} onChange={(event) => { edited.setSection(section.id, { heading: event.currentTarget.value }); }} style={{ flex: 1 }} fw={600} dir="auto" error={checked && section.heading.trim() === "" ? t("editor.headingNeeded") : undefined} />
                <ActionIcon variant="subtle" color="red" aria-label={t("editor.removeSection", { heading: section.heading })} disabled={locked} onClick={() => { if (section.body.trim() === "") edited.removeSection(section.id); else setRemoving(section.id); }}>
                  <IconX size={ICON} />
                </ActionIcon>
              </Group>
              <Textarea aria-label={t("editor.body", { heading: section.heading })} value={section.body} readOnly={locked} onChange={(event) => { edited.setSection(section.id, { body: event.currentTarget.value }); }} autosize minRows={3} dir="auto" />
            </div>
          ))}
          <Group>
            <Button size="compact-sm" variant="light" leftSection={<IconPlus size={ICON} />} disabled={locked} onClick={edited.addSection}>
              {t("editor.addSection")}
            </Button>
          </Group>
          {removing !== null && (
            <ConfirmDialog
              opened
              title={t("editor.removeSection", { heading: parts.sections.find((section) => section.id === removing)?.heading ?? "" })}
              body={t("editor.removeBody")}
              action={t("editor.remove")}
              onClose={() => { setRemoving(null); }}
              onConfirm={() => { edited.removeSection(removing); }}
            />
          )}
        </>
      ) : (
        <Textarea aria-label={t("form.text")} value={raw} readOnly={locked} onChange={(event) => { edited.setRaw(event.currentTarget.value); }} autosize minRows={14} dir="ltr" styles={{ input: { fontFamily: "var(--mantine-font-family-monospace)", fontSize: "var(--mantine-font-size-sm)" } }} />
      )}
    </Stack>
  );
};
