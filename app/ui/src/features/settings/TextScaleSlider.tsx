import { TEXT_SCALE } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { applyTextScale } from "@core/theme";
import { Group, Slider, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { IconLetterCaseToggle } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** The marks under the slider, in percent. The slider is inset so the end marks' labels stay inside the row. */
const MARKS = [TEXT_SCALE.min, TEXT_SCALE.default, 125, TEXT_SCALE.max] as const;

interface Props {
  readonly value: number;
  readonly labelId: string;
  /** The reading text's size on screen now, in pixels, measured from text on the page. */
  readonly bodyPixels: number | null;
  /** Saves the size; false when it could not be saved. */
  readonly onSave: (percent: number) => Promise<boolean>;
}

/**
 * Text size as a percent, every level together. While the person drags, the whole app takes the
 * size so the page itself is the preview; it is saved when they let go, and put back if it cannot be.
 */
export const TextScaleSlider = ({ value, labelId, bodyPixels, onSave }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const format = useFormat();
  /** The size the person chose, until it is saved or could not be; null while the saved one stands. */
  const [chosen, setChosen] = useState<number | null>(null);
  const shown = chosen ?? value;
  const percent = (scale: number) => format.percent(scale / TEXT_SCALE.default);
  const release = (next: number) => {
    void onSave(next).then((saved) => {
      // A size chosen since is on its way itself.
      setChosen((now) => (now === next ? null : now));
      if (!saved) applyTextScale(value);
    });
  };
  return (
    <Stack gap={6}>
      <Group justify="space-between" gap="xs">
        <IconLetterCaseToggle size={16} aria-hidden />
        <Text size="sm" fw={600} aria-live="polite">
          {t("textSize.value", { px: bodyPixels === null ? "—" : format.number(Math.round(bodyPixels * 10) / 10), percent: format.number(shown) })}
        </Text>
      </Group>
      <Slider
        aria-labelledby={labelId}
        thumbLabel={t("textSize.label")}
        thumbValueText={percent}
        min={TEXT_SCALE.min}
        max={TEXT_SCALE.max}
        step={TEXT_SCALE.step}
        value={shown}
        label={percent}
        marks={MARKS.map((mark) => ({ value: mark, label: mark === TEXT_SCALE.default ? t("textSize.default") : percent(mark) }))}
        onChange={(next) => {
          setChosen(next);
          applyTextScale(next);
        }}
        onChangeEnd={release}
        mb="lg"
        mx="md"
      />
    </Stack>
  );
};
