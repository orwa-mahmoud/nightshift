import { ConfirmButton } from "@shared/ui/ConfirmButton";
import {
  BACKGROUND_CHOICES,
  BACKGROUND_IMAGE_TYPES,
  CONTRASTS,
  CORNERS,
  DEFAULT_APPEARANCE,
  DENSITIES,
  DOCK_SIDES,
  DOCK_VISIBILITY,
  FOLLOW_BROWSER_LANGUAGE,
  MOTIONS,
  THEME_MODES,
  type AppAppearance,
} from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { LANGUAGES } from "@core/languages";
import { Button, FileButton, Group, Radio, SegmentedControl, Select, Stack, Title } from "@mantine/core";
import { errorCodeOf } from "@shared/api/client";
import { useClick } from "@shared/catalog/use-click";
import { useRemoveBackground, useAskBefore, useSetBackground, useSettings } from "@shared/settings/use-settings";
import { memo, type ReactNode, Suspense, useCallback, useDeferredValue, useRef, useState } from "react";
import { QueryState } from "@shared/ui/QueryState";
import { OnPage } from "@shared/ui/OnPage";
import { HeldInView } from "@shared/ui/HeldInView";
import { StateView } from "@shared/ui/StateView";
import { InPageBar, PageHeading } from "@shared/ui/PageActions";
import { SearchField } from "@shared/table/TableTools";
import { useViewParam } from "@shared/hooks/use-view-param";
import { SETTINGS_GROUP_PARAM } from "@shared/more-pages";
import { Section } from "@shared/ui/Section";
import { IconPhotoUp, IconRestore } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { GROUPS, GroupMenu, type SettingsGroup } from "./groups";
import { SettingSearch } from "./search";
import { AccentPicker } from "./AccentPicker";
import { SettingRow } from "./SettingRow";
import { TextScaleSlider } from "./TextScaleSlider";
import { VoiceSection } from "./VoiceSection";
import { ProjectSettings } from "./ProjectSettings";
import { PlanWarningsSection } from "./PlanWarningsSection";
import { ReviewSection } from "./ReviewSection";
import { ScheduleAgentSection } from "./ScheduleAgentSection";
import { ContextSection } from "./ContextSection";
import { AlertsSection } from "./AlertsSection";
import { AttachmentsSection } from "./AttachmentsSection";
import { AskBeforeSection } from "./AskBeforeSection";
import { ChatSection } from "./ChatSection";
import { CharactersSection } from "./CharactersSection";
import { ModelsSection } from "./ModelsSection";
import { PersonSection } from "./PersonSection";
import { ProfilesSection } from "./profiles/ProfilesSection";
import { MoreSection } from "./MoreSection";
import { TourSection } from "./TourSection";
import { UpdatesSection } from "./UpdatesSection";
import classes from "./settings.module.css";

type ChoiceField = "corners" | "density" | "contrast" | "motion";

/** True when every part of the look is the one the app starts with. */
const isOriginalLook = (look: AppAppearance): boolean =>
  look.colors.primary === DEFAULT_APPEARANCE.colors.primary &&
  look.colors.secondary === DEFAULT_APPEARANCE.colors.secondary &&
  look.textScale === DEFAULT_APPEARANCE.textScale &&
  look.corners === DEFAULT_APPEARANCE.corners &&
  look.density === DEFAULT_APPEARANCE.density &&
  look.contrast === DEFAULT_APPEARANCE.contrast &&
  look.motion === DEFAULT_APPEARANCE.motion;

/** The font size an element is drawn at, in pixels, kept current as the text size changes. */
const useFontPixels = () => {
  const [pixels, setPixels] = useState<number | null>(null);
  const ref = useCallback((element: HTMLElement | null) => {
    if (element === null) return undefined;
    const read = () => { setPixels(Number.parseFloat(getComputedStyle(element).fontSize)); };
    read();
    const observer = new ResizeObserver(read);
    observer.observe(element);
    return () => { observer.disconnect(); };
  }, []);
  return { pixels, ref };
};

const MutationError = ({ error }: Readonly<{ error: Error | null }>) => {
  const { t } = useTranslation();
  if (error === null) return null;
  return <StateView state={{ kind: "failed", message: t(`errors.${errorCodeOf(error)}`) }} />;
};

const isSearch = (search: string): boolean => search.trim() !== "";

interface GroupsProps {
  /** What each group holds. */
  readonly parts: Readonly<Record<SettingsGroup, ReactNode>>;
  /** Why the last change was not saved; null when it was. */
  readonly problem: string | null;
}

/** The group on show, or whatever a search finds in all of them. */
const FoundGroups = memo(function FoundGroups({ parts, problem, group, search }: GroupsProps & Readonly<{ group: SettingsGroup; search: string }>) {
  const { t } = useTranslation(NAMESPACES.settings);
  const searching = isSearch(search);
  return (
    <SettingSearch.Provider value={search}>
      <div className={classes.groups} data-searching={searching}>
        {Object.values(GROUPS).filter((each) => searching || each === group).map((each) => (
          <section key={each} className={classes.group} aria-label={t(`groups.${each}.name`)} data-testid="settings-group" data-group={each}>
            <OnPage>
              <Title order={2} size="h4">
                {t(`groups.${each}.name`)}
              </Title>
            </OnPage>
            <Stack gap="lg">
              {/* A group still waiting for its words leaves the field and the others on show. */}
              <Suspense fallback={null}>{parts[each]}</Suspense>
            </Stack>
          </section>
        ))}
        {searching && (
          <div className={classes.nothing}>
            <StateView state={{ kind: "empty", message: t("search.none") }} />
          </div>
        )}
        {problem !== null && (
          <HeldInView>
            <StateView state={{ kind: "failed", message: problem }} />
          </HeldInView>
        )}
      </div>
    </SettingSearch.Provider>
  );
});

/** The search, the groups' menu and the groups. A letter shows as it is typed, and the groups follow once the computer has time for them. */
const SearchedGroups = (groups: GroupsProps) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const [group, show] = useViewParam<SettingsGroup>(SETTINGS_GROUP_PARAM, Object.values(GROUPS));
  const [search, setSearch] = useState("");
  const found = useDeferredValue(search);
  return (
    <>
      <PageHeading name={t("title")} info={t(`groups.${group}.about`)} />
      <InPageBar slot="search">
        <SearchField label={t("search.label")} value={search} onChange={setSearch} />
      </InPageBar>
      <GroupMenu current={isSearch(search) ? null : group} onChoose={(next) => { setSearch(""); show(next); }} />
      <FoundGroups {...groups} group={group} search={found} />
    </>
  );
};

/** Each part saves itself the moment it changes; there is no page-wide save. */
export const SettingsPage = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCommon } = useTranslation();
  const settings = useSettings();
  const askBefore = useAskBefore();
  /** Each control calls the same catalog action an agent would; true once the action is done. */
  const { click: run, error: callProblem } = useClick();
  const call = (key: string, args: Record<string, unknown>): void => { void run(key, args); };
  const setBackground = useSetBackground();
  const removeBackground = useRemoveBackground();
  /** Clears the picked file, so the same one can be picked again after it could not be kept. */
  const chooseAgain = useRef<() => void>(null);
  const sendBackground = (file: File | null) => {
    if (file === null) return;
    removeBackground.reset();
    setBackground.mutate(file, { onSettled: () => { chooseAgain.current?.(); } });
  };
  const current = settings.data?.settings;
  const bodyPixels = useFontPixels();

  /** One part of the look picked from its named choices. */
  const choiceRow = (action: string, field: ChoiceField, value: string, data: readonly { value: string; label: string }[]) => (
    <SettingRow label={t(`${field}.label`)} hint={t(`${field}.hint`)}>
      {(labelId) => <SegmentedControl fullWidth aria-labelledby={labelId} value={value} onChange={(next) => { call(action, { [field]: next }); }} data={[...data]} />}
    </SettingRow>
  );

  /** What each group holds, once the settings are there to show. */
  const parts: GroupsProps["parts"] | null = current === undefined || settings.data === undefined ? null : {
    [GROUPS.look]: (
      <>
        <Section title={t("theme.label")}>
          <SettingRow label={t("theme.scheme")} hint={t("theme.hint")}>
            {(labelId) => (
              <SegmentedControl
                fullWidth
                aria-labelledby={labelId}
                value={current.theme}
                onChange={(value) => { call("theme.set", { theme: value }); }}
                data={Object.values(THEME_MODES).map((value) => ({ value, label: t(`theme.${value}`) }))}
              />
            )}
          </SettingRow>
          <SettingRow label={t("colors.primary")} hint={t("colors.primaryHint")} alignTop>
            {(labelId) => <AccentPicker labelId={labelId} value={current.colors.primary} onChange={(primary) => { call("colors.set", { primary }); }} />}
          </SettingRow>
          <SettingRow label={t("colors.secondary")} hint={t("colors.secondaryHint")} alignTop>
            {(labelId) => <AccentPicker labelId={labelId} value={current.colors.secondary} onChange={(secondary) => { call("colors.set", { secondary }); }} />}
          </SettingRow>
        </Section>
        <Section title={t("sections.text")}>
          <SettingRow label={t("textSize.label")} hint={t("textSize.hint")} labelRef={bodyPixels.ref} alignTop>
            {(labelId) => <TextScaleSlider labelId={labelId} value={current.textScale} bodyPixels={bodyPixels.pixels} onSave={(textScale) => run("textScale.set", { textScale })} />}
          </SettingRow>
          <SettingRow label={t("language.label")} hint={t("language.hint")}>
            {(labelId) => (
              <Select
                aria-labelledby={labelId}
                value={current.language ?? FOLLOW_BROWSER_LANGUAGE}
                onChange={(value) => { call("language.set", { language: value ?? FOLLOW_BROWSER_LANGUAGE }); }}
                allowDeselect={false}
                data={[
                  { value: FOLLOW_BROWSER_LANGUAGE, label: t("language.browser") },
                  ...LANGUAGES.map((language) => ({ value: language.code, label: language.name })),
                ]}
              />
            )}
          </SettingRow>
        </Section>
        <Section title={t("sections.layout")}>
          {choiceRow("corners.set", "corners", current.corners, Object.values(CORNERS).map((value) => ({ value, label: t(`corners.${value}`) })))}
          {choiceRow("density.set", "density", current.density, Object.values(DENSITIES).map((value) => ({ value, label: t(`density.${value}`) })))}
        </Section>
        <Section title={t("background.label")}>
          <SettingRow label={t("background.image")} hint={t("background.hint")} alignTop>
            {(labelId) => (
              <Stack gap="md">
                <Radio.Group aria-labelledby={labelId} value={current.background} onChange={(value) => { call("background.set", { background: value }); }}>
                  <Stack gap="sm">
                    <Radio value={BACKGROUND_CHOICES.shipped} label={t("background.shipped")} />
                    <Radio value={BACKGROUND_CHOICES.own} label={t("background.own")} description={settings.data.hasOwnBackground ? undefined : t("background.ownFirst")} disabled={!settings.data.hasOwnBackground} />
                    <Radio value={BACKGROUND_CHOICES.none} label={t("background.none")} />
                  </Stack>
                </Radio.Group>
                <Group gap="sm">
                  <FileButton resetRef={chooseAgain} onChange={sendBackground} accept={BACKGROUND_IMAGE_TYPES.join(",")}>
                    {(props) => (
                      <Button {...props} variant="default" size="sm" leftSection={<IconPhotoUp size={16} />} loading={setBackground.isPending}>
                        {t("background.upload")}
                      </Button>
                    )}
                  </FileButton>
                  {settings.data.hasOwnBackground && (
                    <ConfirmButton variant="subtle" size="sm" loading={removeBackground.isPending} label={t("background.remove")} body={t("background.removeBody")} onConfirm={() => { setBackground.reset(); removeBackground.mutate(); }} />
                  )}
                </Group>
                <MutationError error={setBackground.error ?? removeBackground.error} />
              </Stack>
            )}
          </SettingRow>
        </Section>
        <Section title={t("dock.label")}>
          <SettingRow label={t("dock.side")} hint={t("dock.sideHint")}>
            {(labelId) => (
              <SegmentedControl
                fullWidth
                aria-labelledby={labelId}
                value={current.dock.side}
                onChange={(value) => { call("dock.move", { side: value }); }}
                data={Object.values(DOCK_SIDES).map((value) => ({ value, label: tCommon(`dock.sides.${value}`) }))}
              />
            )}
          </SettingRow>
          <SettingRow label={t("dock.visibility")} hint={t("dock.visibilityHint")} alignTop>
            {(labelId) => (
              <SegmentedControl
                fullWidth
                orientation="vertical"
                aria-labelledby={labelId}
                value={current.dock.visibility}
                onChange={(value) => { call("dock.visibility", { visibility: value }); }}
                data={Object.values(DOCK_VISIBILITY).map((value) => ({ value, label: t(`dock.${value}`) }))}
              />
            )}
          </SettingRow>
        </Section>
        <Section title={t("sections.access")}>
          {choiceRow("contrast.set", "contrast", current.contrast, Object.values(CONTRASTS).map((value) => ({ value, label: t(`contrast.${value}`) })))}
          {choiceRow("motion.set", "motion", current.motion, Object.values(MOTIONS).map((value) => ({ value, label: t(`motion.${value}`) })))}
        </Section>
        {!isOriginalLook(current) && (
          <Section title={t("reset.title")}>
            <SettingRow label={t("reset.label")} hint={t("reset.hint")}>
              {(labelId) => (
                <Group justify="flex-end">
                  <Button variant="default" aria-describedby={labelId} leftSection={<IconRestore size={16} />} onClick={() => { call("appearance.reset", {}); }}>
                    {t("reset.action")}
                  </Button>
                </Group>
              )}
            </SettingRow>
          </Section>
        )}
      </>
    ),
    [GROUPS.profiles]: <ProfilesSection />,
    [GROUPS.models]: <ModelsSection />,
    [GROUPS.shifts]: (
      <>
        <PlanWarningsSection />
        <ReviewSection commentKind={current.commentKind} />
        <ScheduleAgentSection />
        {/* The longest part comes last, so nothing waits below it. */}
        <ProjectSettings />
      </>
    ),
    [GROUPS.chat]: (
      <>
        <AskBeforeSection askBefore={askBefore} />
        <ChatSection />
        <ContextSection />
        <AttachmentsSection />
      </>
    ),
    [GROUPS.characters]: (
      <>
        <MoreSection title={t("characters.make")} pages={["characters"]} />
        <CharactersSection />
      </>
    ),
    [GROUPS.voice]: <VoiceSection voice={current.voice} call={call} />,
    [GROUPS.alerts]: <AlertsSection />,
    [GROUPS.app]: (
      <>
        <PersonSection />
        <UpdatesSection />
        <TourSection />
        <MoreSection title={t("more.title")} pages={["memories", "delegations", "attestation"]} />
      </>
    ),
  };

  return (
    <QueryState isPending={settings.isPending} error={settings.error} hasData={settings.data !== undefined} onRetry={() => void settings.refetch()}>
      {parts !== null && (
        <div className={classes.layout}>
          <SearchedGroups parts={parts} problem={callProblem} />
        </div>
      )}
    </QueryState>
  );
};
