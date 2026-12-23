import { useMemo } from "react";
import { type BlockContext, Inlines } from "./Blocks";
import { type Inline, parseInline } from "./parse";

/** One line of a record, already taken apart, with its marks (bold, code, links) and read in its own direction. */
export const InlineRuns = ({ inline, context }: Readonly<{ inline: readonly Inline[]; context?: BlockContext }>) => (
  <bdi>
    <Inlines inline={inline} {...(context === undefined ? {} : { context })} />
  </bdi>
);

/** One line of record text an agent wrote in Markdown, shown as {@link InlineRuns} shows it. */
export const InlineText = ({ text, context }: Readonly<{ text: string; context?: BlockContext }>) => {
  const inline = useMemo(() => parseInline(text), [text]);
  return <InlineRuns inline={inline} {...(context === undefined ? {} : { context })} />;
};
