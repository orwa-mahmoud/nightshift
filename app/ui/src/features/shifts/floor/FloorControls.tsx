import { NAMESPACES } from "@core/constants";
import { MINUTE_MS, SECOND_MS } from "@core/time";
import { ActionIcon, Button, Group, Paper, SegmentedControl, Slider, Text, Tooltip } from "@mantine/core";
import { useFormat } from "@shared/format";
import { IconArrowsMaximize, IconArrowsMinimize, IconPlayerPauseFilled, IconPlayerPlayFilled } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import classes from "./floor.module.css";
import { type Speed, SPEEDS } from "./playback";
import type { useFloorPlayback } from "./use-floor-playback";

const PlayButton = ({ playing, onClick }: Readonly<{ playing: boolean; onClick: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Button size="xs" radius="xl" leftSection={playing ? <IconPlayerPauseFilled size={14} /> : <IconPlayerPlayFilled size={14} />} onClick={onClick}>
      {playing ? t("floor.pause") : t("floor.play")}
    </Button>
  );
};

/** Fills the screen with the scene and its controls, or gives the lists their place back. */
const FullScreenButton = ({ filled, onClick }: Readonly<{ filled: boolean; onClick: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const label = filled ? t("floor.exitFullScreen") : t("floor.fullScreen");
  return (
    <Tooltip label={label} withinPortal={false}>
      <ActionIcon variant="light" size={30} aria-label={label} onClick={onClick}>
        {filled ? <IconArrowsMinimize size={16} /> : <IconArrowsMaximize size={16} />}
      </ActionIcon>
    </Tooltip>
  );
};

/** One of the floor's switches, filled while it is on. */
const SwitchButton = ({ isOn, onClick, children }: Readonly<{ isOn: boolean; onClick: () => void; children: string }>) => (
  <Button size="xs" variant={isOn ? "filled" : "light"} aria-pressed={isOn} onClick={onClick}>
    {children}
  </Button>
);

interface FloorControlsProps {
  readonly span: Readonly<{ from: number; to: number }>;
  readonly playback: ReturnType<typeof useFloorPlayback>;
  /** The shift still runs, so its newest moment can be followed. */
  readonly live: boolean;
  /** The camera that moves by itself; null where nothing moves. */
  readonly camera: { readonly isOn: boolean; readonly toggle: () => void } | null;
  readonly fullScreen: { readonly filled: boolean; readonly toggle: () => void };
}

/** The bar under the scene: playing the shift, following it live, the camera, the moment shown and the speed. */
export const FloorControls = ({ span, playback, live, camera, fullScreen }: FloorControlsProps) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const timeOf = (instant: number): string => format.dateTime(new Date(instant).toISOString());
  const { at, playing, following, speed } = playback;
  return (
    <Paper withBorder radius="lg" p="sm" className={classes.bar}>
      <Group gap="sm" className={classes.controls}>
        <PlayButton playing={playing} onClick={playback.togglePlay} />
        {camera !== null && (
          <SwitchButton isOn={camera.isOn} onClick={camera.toggle}>{t("floor.camera")}</SwitchButton>
        )}
        {live && (
          <SwitchButton isOn={following} onClick={playback.toggleFollowing}>{t("floor.live")}</SwitchButton>
        )}
        <Slider
          className={classes.slider}
          min={span.from}
          max={span.to}
          step={SECOND_MS}
          largeStep={MINUTE_MS}
          value={at}
          onChange={playback.seek}
          label={timeOf}
          thumbLabel={t("floor.moments")}
          thumbValueText={timeOf}
        />
        <Text size="xs" className={classes.when}>
          {timeOf(at)}
        </Text>
        <SegmentedControl size="xs" aria-label={t("floor.speed")} value={speed} onChange={(value) => { playback.setSpeed(value); }} data={(Object.keys(SPEEDS) as Speed[]).map((value) => ({ value, label: t(`floor.speeds.${value}`) }))} />
        {document.fullscreenEnabled && <FullScreenButton filled={fullScreen.filled} onClick={fullScreen.toggle} />}
      </Group>
    </Paper>
  );
};
