import type { RuleSetting } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Accordion, Badge, Button, Checkbox, Group, NumberInput, Select, Stack, Switch, Text, Textarea, TextInput } from "@mantine/core";
import { useFailureText } from "@shared/api/failure";
import { QueryState } from "@shared/ui/QueryState";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { type SettingsPlace, useRuleSettings, useSetRuleSetting } from "./rules";

/** The group of the settings that stand at the top of the rules file, outside any block. */
const TOP = "general";
const JSON_INDENT = 2;

const groupOf = (name: string): string => (name.includes(".") ? name.slice(0, name.indexOf(".")) : TOP);

/** A value as the screen writes it. */
const useShown = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (value: unknown): string => {
    if (value === null || value === undefined) return t("rules.none");
    if (value === "") return t("rules.empty");
    if (typeof value === "boolean") return t(value ? "rules.on" : "rules.off");
    return typeof value === "string" ? value : JSON.stringify(value);
  };
};

type Save = (value: unknown) => void;

/** Words or a number, saved when the person leaves the field or presses Enter. */
const Typed = ({ setting, label, disabled, onSave }: Readonly<{ setting: RuleSetting; label: string; disabled: boolean; onSave: Save }>) => {
  const start = typeof setting.value === "number" ? String(setting.value) : typeof setting.value === "string" ? setting.value : "";
  const [typed, setTyped] = useState<string>(start);
  useEffect(() => { setTyped(start); }, [start]);
  const save = () => {
    if (typed === start) return;
    if (setting.kind !== "number") { onSave(typed); return; }
    if (typed.trim() === "") {
      if (setting.nullable) onSave(null);
      else setTyped(start);
      return;
    }
    const n = Number(typed);
    if (Number.isInteger(n) && (setting.minimum === null || n >= setting.minimum)) onSave(n);
    else setTyped(start);
  };
  const keys = (event: React.KeyboardEvent) => { if (event.key === "Enter") { event.preventDefault(); save(); } };
  return setting.kind === "number" ? (
    <NumberInput aria-label={label} size="xs" w={140} {...(setting.minimum === null ? {} : { min: setting.minimum })} allowDecimal={false} value={typed} onChange={(v) => { setTyped(String(v)); }} onBlur={save} onKeyDown={keys} disabled={disabled} />
  ) : (
    <TextInput aria-label={label} size="xs" w={260} value={typed} onChange={(event) => { setTyped(event.currentTarget.value); }} onBlur={save} onKeyDown={keys} disabled={disabled} />
  );
};

/** A list or a block, written as JSON and saved with its button. */
const JsonField = ({ setting, label, disabled, onSave }: Readonly<{ setting: RuleSetting; label: string; disabled: boolean; onSave: Save }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const start = setting.value === null || setting.value === undefined ? "" : JSON.stringify(setting.value, null, JSON_INDENT);
  const [typed, setTyped] = useState(start);
  const [wrong, setWrong] = useState(false);
  useEffect(() => { setTyped(start); setWrong(false); }, [start]);
  const save = () => {
    try {
      onSave(JSON.parse(typed) as unknown);
      setWrong(false);
    } catch {
      setWrong(true);
    }
  };
  return (
    <Stack gap={4} w={320}>
      <Textarea aria-label={label} size="xs" autosize minRows={2} maxRows={10} ff="monospace" value={typed} onChange={(event) => { setTyped(event.currentTarget.value); }} error={wrong ? t("rules.notJson") : undefined} disabled={disabled} />
      <Button size="compact-xs" variant="light" style={{ alignSelf: "flex-end" }} disabled={disabled || typed === start} onClick={save}>
        {t("rules.save")}
      </Button>
    </Stack>
  );
};

/** The control a setting's kind takes. */
const Control = ({ setting, disabled, onSave }: Readonly<{ setting: RuleSetting; disabled: boolean; onSave: Save }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const label = setting.name;
  switch (setting.kind) {
    case "switch":
      return <Switch aria-label={label} checked={setting.value === true} disabled={disabled} onChange={(event) => { onSave(event.currentTarget.checked); }} />;
    case "choice":
      return (
        <Select
          aria-label={label}
          size="xs"
          w={220}
          data={setting.choices.map((choice) => ({ value: choice, label: choice === "" ? t("rules.empty") : choice }))}
          value={typeof setting.value === "string" ? setting.value : null}
          onChange={(value) => { if (value !== null) onSave(value); }}
          allowDeselect={false}
          disabled={disabled}
          comboboxProps={{ withinPortal: false }}
        />
      );
    case "json":
      return <JsonField setting={setting} label={label} disabled={disabled} onSave={onSave} />;
    default:
      return <Typed setting={setting} label={label} disabled={disabled} onSave={onSave} />;
  }
};

/** One setting: its name, what it does, whose value it is, its control, and the way back to the value it would otherwise have. */
const Row = ({ projectId, place, setting }: Readonly<{ projectId: string; place: SettingsPlace; setting: RuleSetting }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const shown = useShown();
  const failure = useFailureText();
  const change = useSetRuleSetting(projectId, place);
  const own = place.kind !== "project";
  const canReset = own ? setting.source === "own" : setting.source === "project";
  const otherwise = own ? (setting.project ?? setting.builtIn) : setting.builtIn;
  const disabled = change.isPending || !setting.changeable;
  return (
    <Stack gap={4} py={6} data-testid="rule-setting" data-name={setting.name} data-source={setting.source} data-differs={setting.differs}>
      <Group justify="space-between" align="flex-start" wrap="wrap" gap="sm">
        <Stack gap={2} style={{ flex: "1 1 280px", minWidth: 0 }}>
          <Text size="sm" ff="monospace" fw={500}>
            {setting.name}
          </Text>
          {setting.description !== "" && (
            <Text size="xs" c="dimmed">
              {setting.description}
            </Text>
          )}
          <Group gap={6}>
            <Badge size="xs" variant="light" color={setting.source === "own" ? "blue" : "gray"}>
              {t(`rules.source.${own ? place.kind : "project"}.${setting.source}`)}
            </Badge>
            {setting.differs && (
              <Badge size="xs" variant="light" color="orange">
                {t("rules.differs")}
              </Badge>
            )}
            {canReset && (
              <Text size="xs" c="dimmed">
                {t(own ? "rules.projectSays" : "rules.defaultSays", { value: shown(otherwise) })}
              </Text>
            )}
          </Group>
          {!setting.changeable && (
            <Text size="xs" c="dimmed">
              {t("rules.deadlineElsewhere")}
            </Text>
          )}
        </Stack>
        <Group gap="xs" align="flex-start" wrap="nowrap">
          <Control setting={setting} disabled={disabled} onSave={(value) => { change.mutate({ name: setting.name, value }); }} />
          {canReset && setting.changeable && (
            <Button size="compact-xs" variant="subtle" disabled={change.isPending} onClick={() => { change.mutate({ name: setting.name, reset: true }); }}>
              {t(own ? "rules.useProject" : "rules.useDefault")}
            </Button>
          )}
        </Group>
      </Group>
      {change.error !== null && (
        <Text size="xs" c="red" role="alert">
          {failure(change.error)}
        </Text>
      )}
    </Stack>
  );
};

/**
 * Every setting of the rules file at one place: the project's own, or a waiting plan's or a shift's,
 * which start from the project's and hold a change for themselves alone. Each shows its value, whose
 * it is and a way back; a plan or a shift also shows which differ from the project.
 */
export const RuleSettings = ({ projectId, place }: Readonly<{ projectId: string; place: SettingsPlace }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const settings = useRuleSettings(projectId, place);
  const [search, setSearch] = useState("");
  const [onlyDiffering, setOnlyDiffering] = useState(false);
  const [open, setOpen] = useState<string[]>([]);
  const all = useMemo(() => settings.data?.settings ?? [], [settings.data]);
  const differing = all.filter((setting) => setting.differs).length;
  const words = search.trim().toLowerCase();
  const shownSettings = all.filter((setting) => (!onlyDiffering || setting.differs) && (words === "" || setting.name.toLowerCase().includes(words) || setting.description.toLowerCase().includes(words)));
  const groups = [...new Set(shownSettings.map((setting) => groupOf(setting.name)))];
  const filtering = words !== "" || onlyDiffering;
  return (
    <QueryState isPending={settings.isPending} error={settings.error} hasData={settings.data !== undefined} onRetry={() => void settings.refetch()}>
      <Stack gap="sm" data-testid="rule-settings" data-place={place.kind}>
        <Text size="sm" c="dimmed">
          {t(`rules.intro.${place.kind}`)}
        </Text>
        <Group gap="md" align="center" wrap="wrap">
          <TextInput size="xs" w={260} placeholder={t("rules.search")} aria-label={t("rules.search")} value={search} onChange={(event) => { setSearch(event.currentTarget.value); }} />
          {place.kind !== "project" && (
            <Checkbox size="xs" label={t("rules.onlyDiffering", { number: differing })} checked={onlyDiffering} onChange={(event) => { setOnlyDiffering(event.currentTarget.checked); }} />
          )}
        </Group>
        {shownSettings.length === 0 ? (
          <Text size="sm" c="dimmed">
            {t(onlyDiffering && words === "" ? "rules.noneDiffer" : "rules.noMatch")}
          </Text>
        ) : (
          <Accordion multiple variant="separated" value={filtering ? groups : open} onChange={setOpen}>
            {groups.map((group) => {
              const inGroup = shownSettings.filter((setting) => groupOf(setting.name) === group);
              const changed = inGroup.filter((setting) => setting.differs).length;
              return (
                <Accordion.Item key={group} value={group}>
                  <Accordion.Control>
                    <Group gap="xs">
                      <Text size="sm" ff="monospace" fw={600}>
                        {group === TOP ? t("rules.general") : group}
                      </Text>
                      <Text size="xs" c="dimmed">
                        {t("rules.count", { number: inGroup.length })}
                      </Text>
                      {changed > 0 && (
                        <Badge size="xs" variant="light" color="orange">
                          {t("rules.differingCount", { number: changed })}
                        </Badge>
                      )}
                    </Group>
                  </Accordion.Control>
                  <Accordion.Panel>
                    <Stack gap={0}>
                      {inGroup.map((setting) => (
                        <Row key={setting.name} projectId={projectId} place={place} setting={setting} />
                      ))}
                    </Stack>
                  </Accordion.Panel>
                </Accordion.Item>
              );
            })}
          </Accordion>
        )}
      </Stack>
    </QueryState>
  );
};
