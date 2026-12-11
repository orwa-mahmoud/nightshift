import { Code, Image, Paper, Stack } from "@mantine/core";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { useState } from "react";
import { receiptImageUrl } from "./api";

/** A line that is only an image of a file beside the receipt: `![alt](./folder/name.svg)`. */
const IMAGE_LINE = /^!\[([^\]]*)\]\(\.\/([^)\s]+)\)\s*$/;

type Part = { readonly kind: "text"; readonly text: string } | { readonly kind: "image"; readonly alt: string; readonly path: string };

/** The receipt's text in order, each image line split out as its own part. */
export const receiptParts = (markdown: string): readonly Part[] => {
  const parts: Part[] = [];
  let text: string[] = [];
  const flush = () => {
    const joined = text.join("\n").trim();
    if (joined !== "") parts.push({ kind: "text", text: joined });
    text = [];
  };
  for (const line of readableMarkdown(markdown).split("\n")) {
    const image = IMAGE_LINE.exec(line);
    if (image?.[2] === undefined) {
      text.push(line);
      continue;
    }
    flush();
    parts.push({ kind: "image", alt: image[1] ?? "", path: image[2] });
  }
  flush();
  return parts;
};

/** One image from the run's receipts folder, on a white card; nothing when the file cannot be loaded. */
export const ReceiptImage = ({ projectId, runId, path, alt }: Readonly<{ projectId: string; runId: string; path: string; alt: string }>) => {
  const [failed, setFailed] = useState(false);
  if (failed) return null;
  return (
    <Paper withBorder radius="md" p="sm" bg="white" style={{ overflowX: "auto" }}>
      <Image src={receiptImageUrl(projectId, runId, path)} alt={alt} fit="contain" w="auto" maw="100%" onError={() => {
          setFailed(true);
        }} />
    </Paper>
  );
};

/** A receipt as a person reads it: its text, with the images it names drawn where it names them. */
export const ReceiptMarkdown = ({ projectId, runId, markdown }: Readonly<{ projectId: string; runId: string; markdown: string }>) => (
  <Stack gap="sm">
    {receiptParts(markdown).map((part, index) =>
      part.kind === "image" ? (
        <ReceiptImage key={`${String(index)}-${part.path}`} projectId={projectId} runId={runId} path={part.path} alt={part.alt} />
      ) : (
        <Code key={`${String(index)}-text`} block style={{ whiteSpace: "pre-wrap" }}>
          {part.text}
        </Code>
      ),
    )}
  </Stack>
);
