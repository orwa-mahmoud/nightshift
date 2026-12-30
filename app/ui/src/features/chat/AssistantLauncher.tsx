import type { AssistantPlace } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Tooltip, useDirection } from "@mantine/core";
import { IconChevronDown, IconSparkles } from "@tabler/icons-react";
import { useDrag } from "@shared/hooks/use-drag";
import { useTranslation } from "react-i18next";
import classes from "./assistant.module.css";
import { LAUNCHER_SIZE, launcherStyle, placeOf } from "./assistant-place";
import { TOUR_ASSISTANT, TOUR_TARGET_ATTRIBUTE } from "@shared/ui/tour-target";

/** The tooltip goes beside the button, toward the middle of the window, so it never covers the open panel. */
const tooltipSide = (place: AssistantPlace, dir: "ltr" | "rtl"): "left" | "right" => ((place.inline === "end") === (dir === "ltr") ? "left" : "right");

interface Props {
  readonly place: AssistantPlace;
  readonly opened: boolean;
  /** The panel fills the window, so the button steps aside. */
  readonly hidden: boolean;
  readonly onToggle: () => void;
  readonly onMove: (place: AssistantPlace) => void;
}

/**
 * The assistant's button, floating above everything else. A click opens or closes the assistant; a
 * drag carries the button to any spot in the window, where it stays. Escape drops a drag where it started.
 */
export const AssistantLauncher = ({ place, opened, hidden, onToggle, onMove }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { dir } = useDirection();
  const { drag, handlers, endsDrag } = useDrag<HTMLButtonElement, true>(
    () => true,
    ({ x, y }) => { onMove(placeOf(x, y, window.innerWidth, window.innerHeight, dir)); },
  );
  const dragging = drag !== null;

  const label = opened ? t("collapsePanel") : t("openAssistant");
  const half = LAUNCHER_SIZE / 2;
  return (
    <Tooltip label={`${label} · ${t("dragAnywhere")}`} disabled={dragging} position={tooltipSide(place, dir)}>
      <button
        type="button"
        className={classes.launcher}
        data-dragging={dragging}
        aria-label={label}
        aria-expanded={opened}
        data-hidden={hidden}
        {...{ [TOUR_TARGET_ATTRIBUTE]: TOUR_ASSISTANT }}
        style={{ width: LAUNCHER_SIZE, height: LAUNCHER_SIZE, ...(drag === null ? launcherStyle(place) : { left: drag.x - half, top: drag.y - half }) }}
        {...handlers}
        onClick={() => {
          if (!endsDrag()) onToggle();
        }}
      >
        {opened ? <IconChevronDown size={24} stroke={2} /> : <IconSparkles size={24} stroke={1.8} />}
      </button>
    </Tooltip>
  );
};
