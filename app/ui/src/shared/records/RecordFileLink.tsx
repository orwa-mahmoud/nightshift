import { Anchor, type AnchorProps } from "@mantine/core";
import { createContext, type MouseEvent, type ReactNode, use } from "react";
import { recordFileUrl } from "./paths";

/** One Markdown record as the file it is: its project, and its path there. */
export interface RecordFile {
  readonly projectId: string;
  readonly path: string;
}

/** Opens a record's file in a window over the page; null where the app has no such window. */
export const RecordFileContext = createContext<((file: RecordFile) => void) | null>(null);

/** The link to a record's file: a click opens it over the page, and the browser's own ways to a new tab still work. */
export const RecordFileLink = ({ projectId, path, children, ...look }: Readonly<RecordFile & AnchorProps & { children: ReactNode }>) => {
  const open = use(RecordFileContext);
  const onClick = (event: MouseEvent): void => {
    if (open === null || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    open({ projectId, path });
  };
  return (
    <Anchor {...look} href={recordFileUrl(projectId, path)} target="_blank" rel="noreferrer" onClick={onClick}>
      {children}
    </Anchor>
  );
};
