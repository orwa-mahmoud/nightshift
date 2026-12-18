import { useMemo } from "react";
import { Inlines } from "./Blocks";
import { parseInline } from "./parse";

/** One line of record text an agent wrote in Markdown, shown with its marks (bold, code, links) and read in its own direction. */
export const InlineText = ({ text }: Readonly<{ text: string }>) => {
  const inline = useMemo(() => parseInline(text), [text]);
  return <bdi><Inlines inline={inline} /></bdi>;
};
