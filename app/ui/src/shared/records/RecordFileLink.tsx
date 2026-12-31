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

/** What a click on a link to a record's file does: it opens the file over the page, and the browser's own ways to a new tab still work. */
export const useRecordFileClick = () => {
  const open = use(RecordFileContext);
  return (file: RecordFile) => (event: MouseEvent): void => {
    if (open === null || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    open(file);
  };
};

/** The link to a record's file. */
export const RecordFileLink = ({ projectId, path, children, ...look }: Readonly<RecordFile & AnchorProps & { children: ReactNode }>) => {
  const onClick = useRecordFileClick()({ projectId, path });
  return (
    <Anchor {...look} href={recordFileUrl(projectId, path)} target="_blank" rel="noreferrer" onClick={onClick}>
      {children}
    </Anchor>
  );
};
