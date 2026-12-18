import { classNames } from "@core/class-names";
import { useId, type ReactNode } from "react";
import classes from "./settings.module.css";

interface Props {
  readonly label: string;
  readonly hint: string;
  /** Lines the control up with the top of the label, for a control taller than one line. */
  readonly alignTop?: boolean;
  /** The control, given the id of the label that names it. */
  readonly children: (labelId: string) => ReactNode;
}

/** One setting: its name and a line about it, then its control. */
export const SettingRow = ({ label, hint, alignTop = false, children }: Readonly<Props>) => {
  const labelId = useId();
  return (
    <div className={classNames(classes.row, alignTop ? classes.top : undefined)}>
      <div>
        <p id={labelId} className={classes.label}>
          {label}
        </p>
        <p className={classes.hint}>{hint}</p>
      </div>
      <div>{children(labelId)}</div>
    </div>
  );
};
