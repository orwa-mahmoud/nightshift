import { classNames } from "@core/class-names";
import { UnstyledButton } from "@mantine/core";
import { IconAlertTriangle, type TablerIcon } from "@tabler/icons-react";
import { type ReactNode, useLayoutEffect, useRef, useState } from "react";
import classes from "./record-sections.module.css";

/** The icon of a section in the list. */
export const partIcon = (Icon: TablerIcon) => <Icon size={16} aria-hidden />;

/** One section of a long record, and how the list beside it names it. */
export interface RecordSectionEntry {
  readonly key: string;
  readonly title: string;
  readonly icon: ReactNode;
  /** It says something its reader should not pass over. */
  readonly warns?: boolean;
  /** How many comments are on it, since a section that is not open cannot show them. */
  readonly comments?: number;
  readonly content: ReactNode;
}

/**
 * A long record one section at a time: a press in the list opens a section and hides the one before
 * it. The list is at the side, or a row on top where the screen is narrow. What stands above and
 * below the section belongs to the whole record, and stays.
 */
export const RecordSections = ({ label, sections, above, below }: Readonly<{ label: string; sections: readonly RecordSectionEntry[]; above?: ReactNode; below?: ReactNode }>) => {
  const [picked, setPicked] = useState<string | null>(null);
  const open = sections.find((section) => section.key === picked) ?? sections[0];
  const list = useRef<HTMLElement>(null);
  const body = useRef<HTMLDivElement>(null);
  // A section picked from far down a long one starts at its own top; otherwise the page stays where it is.
  useLayoutEffect(() => {
    if (picked === null || list.current === null || body.current === null) return;
    if (body.current.getBoundingClientRect().top < list.current.getBoundingClientRect().top) body.current.scrollIntoView({ block: "start" });
  }, [picked]);
  return (
    <div className={classes.beside}>
      <nav ref={list} className={classNames(classes.side, classes.list)} aria-label={label}>
        {sections.map(({ key, title, icon, warns = false, comments = 0 }) => (
          <UnstyledButton key={key} className={classes.pick} aria-current={key === open?.key ? "true" : undefined} onClick={() => { setPicked(key); }}>
            <span className={classes.icon}>{warns ? <IconAlertTriangle size={16} color="var(--mantine-color-orange-6)" aria-hidden /> : icon}</span>
            <span className={classes.title}>{title}</span>
            {comments > 0 && <span className={classes.count}>{comments}</span>}
          </UnstyledButton>
        ))}
      </nav>
      <div className={classes.body}>
        {above}
        <div ref={body} className={classes.open}>
          {/* A closed section stays in the page, so a comment half written in it is still there. */}
          {sections.map(({ key, content }) => <div key={key} className={classes.section} hidden={key !== open?.key}>{content}</div>)}
        </div>
        {below}
      </div>
    </div>
  );
};
