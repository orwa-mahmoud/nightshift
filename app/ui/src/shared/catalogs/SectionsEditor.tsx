import { NAMESPACES } from "@core/constants";
import { ActionIcon, Button, Group, Stack, Switch, Text, Textarea, TextInput } from "@mantine/core";
import { IconPlus, IconX } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import classes from "./sections-editor.module.css";
import type { SectionsEdit } from "./use-sections";

const ICON = 14;

interface Props {
  readonly edited: SectionsEdit;
  /** Whether the lines before the first section are asked for. */
  readonly intro?: boolean;
}

/** A Markdown text's sections as fields, one for each heading and what it says, or the whole text as it is written. */
export const SectionsEditor = ({ edited, intro = true }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const { parts, raw } = edited;
  return (
    <Stack gap="sm" data-testid="entry-sections">
      <Group justify="space-between" wrap="nowrap">
        <Text fw={600} size="sm">
          {t("editor.sections")}
        </Text>
        <Switch size="sm" label={t("editor.raw")} checked={raw !== null} onChange={(event) => { if (event.currentTarget.checked) edited.showRaw(); else edited.showFields(); }} />
      </Group>
      {raw === null ? (
        <>
          {intro && parts.intro.trim() !== "" && (
            <Textarea label={t("editor.intro")} value={parts.intro} onChange={(event) => { edited.setIntro(event.currentTarget.value); }} autosize minRows={2} />
          )}
          {parts.sections.map((section) => (
            <div key={section.id} className={classes.section} data-testid="entry-section">
              <Group gap="xs" wrap="nowrap">
                <TextInput aria-label={t("editor.heading")} placeholder={t("editor.heading")} value={section.heading} onChange={(event) => { edited.setSection(section.id, { heading: event.currentTarget.value }); }} style={{ flex: 1 }} fw={600} />
                <ActionIcon variant="subtle" color="red" aria-label={t("editor.removeSection", { heading: section.heading })} onClick={() => { edited.removeSection(section.id); }}>
                  <IconX size={ICON} />
                </ActionIcon>
              </Group>
              <Textarea aria-label={t("editor.body", { heading: section.heading })} value={section.body} onChange={(event) => { edited.setSection(section.id, { body: event.currentTarget.value }); }} autosize minRows={3} />
            </div>
          ))}
          <Group>
            <Button size="compact-sm" variant="light" leftSection={<IconPlus size={ICON} />} onClick={edited.addSection}>
              {t("editor.addSection")}
            </Button>
          </Group>
        </>
      ) : (
        <Textarea aria-label={t("form.text")} value={raw} onChange={(event) => { edited.setRaw(event.currentTarget.value); }} autosize minRows={14} dir="ltr" styles={{ input: { fontFamily: "var(--mantine-font-family-monospace)", fontSize: "var(--mantine-font-size-sm)" } }} />
      )}
    </Stack>
  );
};
