import type { Catalog } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Button, Group, Stack, Text } from "@mantine/core";
import { Refusal } from "@shared/catalogs/Refusal";
import { AGENT_SECTION, fencedBlock, splitSections } from "@shared/catalogs/sections";
import { type BlockContext, Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import type { CatalogPlace } from "@shared/catalogs/scopes";
import { projectTabPath } from "@shared/project-tabs";
import { PROJECT_SETTINGS, useRuleSettings, useSetRuleSetting } from "@shared/settings/rules";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import classes from "./catalogs.module.css";
import { ProjectSelect, useChosenProject } from "@shared/catalogs/ProjectSelect";

/** Catalog entries are wrapped in their source; read here, their lines flow as paragraphs. */
const PROSE: BlockContext = { softBreaks: true };

/** The project setting that names the template every receipt follows. */
const RECEIPT_TEMPLATE = "receipts.templatePath";

/** Whether a project's receipts follow this template, and the button that makes them. */
const ReceiptUseIn = ({ projectId, location }: Readonly<{ projectId: string; location: string }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const settings = useRuleSettings(projectId, PROJECT_SETTINGS);
  const set = useSetRuleSetting(projectId, PROJECT_SETTINGS);
  const inUse = settings.data?.settings.some((setting) => setting.name === RECEIPT_TEMPLATE && setting.value === location) === true;
  return (
    <>
      <Group gap="sm">
        {inUse ? (
          <Text size="sm">{t("entry.receiptInUse")}</Text>
        ) : (
          <Button size="xs" loading={set.isPending} disabled={settings.data === undefined} onClick={() => { set.mutate({ name: RECEIPT_TEMPLATE, value: location }); }}>
            {t("entry.receiptUseIt")}
          </Button>
        )}
        <Anchor component={Link} to={projectTabPath(projectId, "settings")} size="sm">
          {t("entry.receiptSettings")}
        </Anchor>
      </Group>
      <Refusal error={settings.error ?? set.error} />
    </>
  );
};

/** Puts a receipt template in force for a project: the open one, or one the person picks. */
const ReceiptUse = ({ place, location }: Readonly<{ place: CatalogPlace; location: string }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const chosen = useChosenProject(place);
  const { projectId } = chosen;
  return (
    <Alert variant="light" color="indigo" data-testid="entry-receipt-use">
      <Stack gap="xs">
        <Text size="sm">{t("entry.receiptUse")}</Text>
        {place === null && <ProjectSelect label={t("entry.receiptProject")} chosen={chosen} />}
        {projectId !== null && <ReceiptUseIn key={projectId} projectId={projectId} location={location} />}
      </Stack>
    </Alert>
  );
};

/**
 * The entry's text read as one page, each section under its own heading. A shift's ready item shows
 * as it lands in a plan, and a receipt template can be put in force for a project. What only the
 * agent needs is not shown.
 */
export const EntrySections = ({ place, catalog, text, location }: Readonly<{ place: CatalogPlace; catalog: Catalog; text: string; location: string }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const parts = splitSections(text);
  return (
    <div className={classes.reading} data-testid="entry-text">
      {parts.intro.trim() !== "" && <Blocks blocks={parseBlocks(parts.intro)} context={PROSE} />}
      {parts.sections.filter((section) => section.heading !== AGENT_SECTION).map((section) => {
        const item = catalog.ready ? fencedBlock(section.body) : null;
        return (
          <section key={section.heading} className={classes.readingPart} data-part="section" aria-label={section.heading}>
            <Text component="h3" fw={600} m={0}>
              {item === null ? section.heading : t("entry.preview")}
            </Text>
            {item === null ? (
              <Blocks blocks={parseBlocks(section.body)} context={PROSE} />
            ) : (
              <div className={classes.preview} data-testid="entry-preview">
                <Blocks blocks={parseBlocks(item)} context={PROSE} />
              </div>
            )}
          </section>
        );
      })}
      {catalog.name === "receipts" && <ReceiptUse place={place} location={location} />}
    </div>
  );
};
