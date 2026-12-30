import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { UnstyledButton } from "@mantine/core";
import { InPageBar } from "@shared/ui/PageActions";
import slab from "@shared/ui/slab.module.css";
import { useTranslation } from "react-i18next";
import classes from "./floor-button.module.css";

/** Written the same in every language. */
const DEPTH = "3D";

/** The way onto the shift's 3D floor, in the bar beside its name: a cube that turns and raised letters say what is behind it. */
export const FloorButton = ({ onClick }: Readonly<{ onClick: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const word = t("floor.word");
  return (
    <InPageBar slot="primary">
      <UnstyledButton className={classNames(slab.slab, classes.button)} aria-label={`${DEPTH} ${word}`} onClick={onClick}>
        <span className={classes.stage} aria-hidden>
          <span className={classes.cube}>
            <span className={classes.front} />
            <span className={classes.side} />
            <span className={classes.top} />
          </span>
        </span>
        <span className={classes.depth}>{DEPTH}</span>
        <span className={classes.word}>{word}</span>
      </UnstyledButton>
    </InPageBar>
  );
};
