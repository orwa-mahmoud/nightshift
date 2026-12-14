import type { Destination, FindResponse, GuidanceMode } from "@contracts/delegation";
import { GUIDANCE_MODES } from "@contracts/delegation";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Anchor, Button, Group, Paper, SegmentedControl, Stack, Text, TextInput } from "@mantine/core";
import { reportError } from "@shared/api/report-error";
import { clickCall, useCatalog } from "@shared/catalog/context";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";
import { REPRESENTATIVE_KEYS } from "@shared/delegation/guidance";
import { useFormat } from "@shared/format";
import { useProjects } from "@shared/projects/use-projects";
import { StateView } from "@shared/ui/StateView";
import { IconArrowBack, IconPlayerPause, IconPlayerPlay, IconSearch, IconX } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";
import { GUIDE_ENDINGS, useGuide } from "./use-guide";

const MODES = Object.values(GUIDANCE_MODES);
/** How many matches show at first, and how many more each "Show more" adds: the closest come first. */
const MATCHES_AT_ONCE = 10;

type Found = { readonly kind: "idle" } | { readonly kind: "finding" } | { readonly kind: "failed"; readonly message: string } | { readonly kind: "found"; readonly destinations: readonly Destination[] };

const isFindResponse = (value: unknown): value is FindResponse =>
  typeof value === "object" && value !== null && "destinations" in value && Array.isArray(value.destinations);

/** What a destination is, where, and when, in one line. */
const useDescribe = () => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const format = useFormat();
  const projects = useProjects().data?.projects ?? [];
  return (destination: Destination): string => {
    const project = destination.projectId === null ? null : (projects.find((candidate) => candidate.id === destination.projectId)?.name ?? destination.projectId);
    return [t(`kinds.${destination.kind}`), project, destination.runId, destination.at === null ? null : format.dateTime(destination.at)].filter((part) => part !== null).join(" · ");
  };
};

const Preview = ({ destination, onGuide }: Readonly<{ destination: Destination; onGuide: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const describe = useDescribe();
  return (
    <Paper p="xs" radius="md" withBorder data-testid="guidance-preview">
      <Stack gap={4}>
        <Text size="sm" fw={600}>
          {destination.title}
        </Text>
        <Text size="xs" c="dimmed">
          {describe(destination)}
        </Text>
        {destination.matched.length > 0 && <Text size="xs">{t("find.matched", { words: destination.matched.join(", ") })}</Text>}
        <Group gap="xs">
          <Button size="compact-xs" onClick={onGuide}>
            {t("find.guide")}
          </Button>
          <Anchor component={Link} to={destination.path} size="xs">
            {t("find.open")}
          </Anchor>
        </Group>
      </Stack>
    </Paper>
  );
};

/** One match, shown as the person chose: the answer alone, a link, a preview, or a way to be taken there. */
const Match = ({ destination, mode, previewed, onPreview, onGuide }: Readonly<{ destination: Destination; mode: GuidanceMode; previewed: boolean; onPreview: () => void; onGuide: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const describe = useDescribe();
  const line = (
    <Text size="xs" c="dimmed">
      {describe(destination)}
    </Text>
  );
  if (mode === GUIDANCE_MODES.link) {
    return (
      <Stack gap={0} data-testid="guidance-match">
        <Anchor component={Link} to={destination.path} size="sm">
          {destination.title}
        </Anchor>
        {line}
      </Stack>
    );
  }
  if (mode === GUIDANCE_MODES.answer) {
    return (
      <Stack gap={0} data-testid="guidance-match">
        <Text size="sm">{destination.title}</Text>
        {line}
      </Stack>
    );
  }
  return (
    <Stack gap={4} data-testid="guidance-match">
      <Group justify="space-between" wrap="nowrap">
        <Stack gap={0} style={{ minInlineSize: 0, flex: 1 }}>
          <Text size="sm" truncate>
            {destination.title}
          </Text>
          {line}
        </Stack>
        {mode === GUIDANCE_MODES.guide ? (
          <Button size="compact-xs" variant="light" style={{ flex: "none" }} aria-label={t("find.guideTo", { title: destination.title })} onClick={onGuide}>
            {t("find.guide")}
          </Button>
        ) : (
          <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} aria-label={t("find.previewOf", { title: destination.title })} aria-pressed={previewed} onClick={onPreview}>
            {t("find.preview")}
          </Button>
        )}
      </Group>
      {previewed && <Preview destination={destination} onGuide={onGuide} />}
    </Stack>
  );
};

/**
 * Finding a place in the person's own words, in the assistant: the matches, best first, answered,
 * linked, previewed or guided to as the person chose. Guidance moves this window only, keeps every
 * unsent draft in the panel, and never overrides a move the person made after asking.
 */
export const GuidanceSearch = () => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const catalog = useCatalog();
  const navigate = useNavigate();
  const problemOf = useReceiptProblem();
  const guide = useGuide();
  const [request, setRequest] = useState("");
  const [mode, setMode] = useState<GuidanceMode>(GUIDANCE_MODES.guide);
  const [found, setFound] = useState<Found>({ kind: "idle" });
  const [shown, setShown] = useState(MATCHES_AT_ONCE);
  const [previewed, setPreviewed] = useState<string | null>(null);

  const find = async (): Promise<void> => {
    const asked = catalog.state().revision;
    const wanted = mode;
    setFound({ kind: "finding" });
    setPreviewed(null);
    guide.clearEnding();
    const receipt = await catalog.execute(clickCall(REPRESENTATIVE_KEYS.find, { request: request.trim() }));
    if (receipt.status !== RECEIPT_STATUSES.executed || !isFindResponse(receipt.result)) {
      setFound({ kind: "failed", message: problemOf(receipt) });
      return;
    }
    const destinations = receipt.result.destinations;
    setShown(MATCHES_AT_ONCE);
    setFound({ kind: "found", destinations });
    const only = destinations.length === 1 ? destinations[0] : undefined;
    // One clear place is guided to from the window as it was when the person asked.
    if (wanted === GUIDANCE_MODES.guide && only !== undefined) guide.start(only, asked);
  };
  const submit = () => {
    if (request.trim() === "") return;
    find().catch((error: unknown) => {
      reportError(error, REPRESENTATIVE_KEYS.find);
      setFound({ kind: "failed", message: t("find.failed") });
    });
  };

  const current = guide.guide;
  return (
    <Stack gap="xs" p="xs" data-testid="guidance">
      <form onSubmit={(event) => { event.preventDefault(); submit(); }}>
        <Group gap="xs" wrap="nowrap" align="flex-end">
          <TextInput
            style={{ flex: 1 }}
            size="xs"
            label={t("find.label")}
            placeholder={t("find.placeholder")}
            value={request}
            onChange={(event) => { setRequest(event.currentTarget.value); }}
          />
          <Button size="xs" type="submit" leftSection={<IconSearch size={14} />} disabled={request.trim() === ""} loading={found.kind === "finding"}>
            {t("find.submit")}
          </Button>
        </Group>
      </form>
      <SegmentedControl
        size="xs"
        aria-label={t("find.mode")}
        value={mode}
        onChange={(value) => { setMode(value); }}
        data={MODES.map((value) => ({ value, label: t(`modes.${value}`) }))}
      />
      {current !== null && (
        <Group gap="xs" justify="space-between" wrap="nowrap" role="status" data-testid="guide-status" data-paused={current.paused} data-arrived={guide.arrived}>
          <Text size="xs" truncate>
            {guide.arrived ? t("guide.here", { title: current.destination.title }) : t("guide.going", { title: current.destination.title, done: current.done, total: current.steps.length })}
          </Text>
          <Group gap={4} wrap="nowrap">
            {!guide.arrived &&
              (current.paused ? (
                <Button size="compact-xs" variant="subtle" leftSection={<IconPlayerPlay size={12} />} onClick={guide.resume}>
                  {t("guide.resume")}
                </Button>
              ) : (
                <Button size="compact-xs" variant="subtle" leftSection={<IconPlayerPause size={12} />} onClick={guide.pause}>
                  {t("guide.pause")}
                </Button>
              ))}
            <Button size="compact-xs" variant="subtle" leftSection={<IconArrowBack size={12} />} onClick={() => { void navigate(-1); }}>
              {t("guide.back")}
            </Button>
            <Button size="compact-xs" variant="subtle" color="gray" leftSection={<IconX size={12} />} onClick={guide.cancel}>
              {guide.arrived ? t("guide.done") : t("guide.cancel")}
            </Button>
          </Group>
        </Group>
      )}
      {guide.ending !== null && (
        <Text size="xs" c="dimmed" role="status" data-testid="guide-ended">
          {guide.ending === GUIDE_ENDINGS.movedOn ? t("guide.movedOn") : t("guide.failed")}
        </Text>
      )}
      {found.kind === "failed" && <StateView state={{ kind: "failed", message: found.message }} />}
      {found.kind === "found" && found.destinations.length === 0 && <Text size="xs" c="dimmed">{t("find.none")}</Text>}
      {found.kind === "found" && found.destinations.length > 0 && (
        <Stack gap={6} data-testid="guidance-matches">
          {found.destinations.length > 1 && <Text size="xs">{t("find.several", { count: found.destinations.length })}</Text>}
          {found.destinations.slice(0, shown).map((destination) => (
            <Match
              key={destination.path}
              destination={destination}
              mode={mode}
              previewed={previewed === destination.path}
              onPreview={() => { setPreviewed((open) => (open === destination.path ? null : destination.path)); }}
              onGuide={() => { guide.start(destination, catalog.state().revision); }}
            />
          ))}
          {found.destinations.length > shown && (
            <Button size="compact-xs" variant="subtle" style={{ alignSelf: "flex-start" }} onClick={() => { setShown(shown + MATCHES_AT_ONCE); }}>
              {t("find.more", { count: Math.min(MATCHES_AT_ONCE, found.destinations.length - shown) })}
            </Button>
          )}
        </Stack>
      )}
    </Stack>
  );
};
