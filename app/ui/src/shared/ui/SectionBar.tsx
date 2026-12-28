import { createContext, type ReactNode, use, useState } from "react";
import { createPortal } from "react-dom";
import { ViewSwitch, type ViewOption } from "./ViewSwitch";
import classes from "./section-bar.module.css";

/** Where the open section's list puts its tools: null until the bar stands, undefined where a list has no such bar. */
const ToolsContext = createContext<HTMLElement | null | undefined>(undefined);

/** A list's tools at the end of the bar of the sections it is in; `alone` is how it draws them where there is no such bar. */
export const InSectionBar = ({ children, alone }: Readonly<{ children: ReactNode; alone: ReactNode }>) => {
  const place = use(ToolsContext);
  if (place === undefined) return alone;
  return place === null ? null : createPortal(children, place);
};

/** The sections of one record, such as a shift, one at a time: a bar over the page like the page's own, where only the open one shows its name, with the tools of its list beside them, and that section under it. */
export const SectionBar = <V extends string>({ label, value, options, onChange, children }: Readonly<{ label: string; value: V; options: readonly ViewOption<V>[]; onChange: (value: V) => void; children: ReactNode }>) => {
  const [tools, setTools] = useState<HTMLElement | null>(null);
  return (
    <>
      <div className={classes.bar} data-testid="section-bar">
        <div className={classes.sections}>
          <ViewSwitch inBar label={label} value={value} options={options} onChange={onChange} />
        </div>
        <div ref={setTools} className={classes.tools} />
      </div>
      <section className={classes.section} aria-label={options.find((option) => option.value === value)?.label}>
        <ToolsContext value={tools}>{children}</ToolsContext>
      </section>
    </>
  );
};
