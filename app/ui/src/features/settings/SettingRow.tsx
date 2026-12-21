import { classNames } from "@core/class-names";
import { useId, type ReactNode, type Ref } from "react";
import { useFound } from "./search";
import classes from "./settings.module.css";

interface Props {
  readonly label: string;
  readonly hint: string;
  /** Lines the control up with the top of the label, for a control taller than one line. */
  readonly alignTop?: boolean;
  /** Says what the rows after it are about, such as whose they are: it stays while a search shows any of them, and is not found by itself. */
  readonly heads?: boolean;
  /** The label's element, for a row that reads how its own text is drawn. */
  readonly labelRef?: Ref<HTMLParagraphElement>;
  /** The control, given the id of the label that names it. */
  readonly children: (labelId: string) => ReactNode;
}

/** One setting: its name and a line about it, then its control. */
export const SettingRow = ({ label, hint, alignTop = false, heads = false, labelRef, children }: Readonly<Props>) => {
  const labelId = useId();
  const found = useFound(label, hint);
  if (!found && !heads) return null;
  return (
    <div data-setting={heads ? undefined : true} className={classNames(classes.row, alignTop ? classes.top : undefined)}>
      <div>
        <p ref={labelRef} id={labelId} className={classes.label}>
          {label}
        </p>
        <p className={classes.hint}>{hint}</p>
      </div>
      <div>{children(labelId)}</div>
    </div>
  );
};
