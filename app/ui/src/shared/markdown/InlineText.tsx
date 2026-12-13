import { useMemo } from "react";
import { Inlines } from "./Blocks";
import { parseInline } from "./parse";

/** One line of record text an agent wrote in Markdown, shown with its marks: bold, code, links. */
export const InlineText = ({ text }: Readonly<{ text: string }>) => {
  const inline = useMemo(() => parseInline(text), [text]);
  return <Inlines inline={inline} />;
};
