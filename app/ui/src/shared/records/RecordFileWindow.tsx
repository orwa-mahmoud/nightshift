import { fileNameOf } from "@core/path-names";
import { Text } from "@mantine/core";
import { Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { QueryState } from "@shared/ui/QueryState";
import { type ReactNode, useMemo, useState } from "react";
import { useRecordFile } from "./api";
import { recordLinks } from "./paths";
import { type RecordFile, RecordFileContext } from "./RecordFileLink";
import { READER_SURFACES, RecordReader } from "./RecordReader";

/** What a record's file says, laid out as the Markdown it is. */
const FileText = ({ projectId, path }: Readonly<RecordFile>) => {
  const file = useRecordFile(projectId, path);
  const links = useMemo(() => recordLinks(projectId, path), [projectId, path]);
  return (
    <QueryState isPending={file.isPending} error={file.error} hasData={file.data !== undefined} onRetry={() => void file.refetch()}>
      <Text component="div" size="sm">
        <Blocks blocks={parseBlocks(file.data ?? "")} context={links} />
      </Text>
    </QueryState>
  );
};

/** Lets every link to a record's file open it in one window over the page; a link inside the file opens in that same window. */
export const RecordFileProvider = ({ children }: Readonly<{ children: ReactNode }>) => {
  const [file, setFile] = useState<RecordFile | null>(null);
  const entries = useMemo(
    () => (file === null ? [] : [{ key: file.path, title: fileNameOf(file.path), filePath: file.path, render: () => <FileText {...file} /> }]),
    [file],
  );
  return (
    <RecordFileContext value={setFile}>
      {children}
      <RecordReader projectId={file?.projectId ?? null} entries={entries} openKey={file?.path ?? null} onOpen={() => { setFile(null); }} surface={READER_SURFACES.dialog} />
    </RecordFileContext>
  );
};
