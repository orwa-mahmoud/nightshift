import { Anchor, Blockquote, Code, Divider, List, Stack, Table, Text, ThemeIcon } from "@mantine/core";
import { IconSquare, IconSquareCheck } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { Link } from "react-router";
import type { Block, Inline, ListItem } from "./parse";
import { plainText } from "./parse";
import { withKeys } from "@shared/ui/keys";

/** Where a link a record writes leads: an address the browser opens, a page of the app, or something the app does. */
export type LinkTarget = { readonly href: string } | { readonly path: string; readonly onFollow: () => void } | { readonly onClick: () => void };

/** What a record's surroundings give its text: how its images are drawn and where its links lead. */
export interface BlockContext {
  /** Draws an image the record names by its path; without it the image shows as its words and path. */
  readonly image?: (src: string, alt: string) => ReactNode;
  /** Where a link leads; null shows it as the path it names. Without it only web addresses are links. */
  readonly link?: (href: string) => LinkTarget | null;
  /** A single line break flows as a space, as Markdown reads text wrapped in its source; without it every line break shows. */
  readonly softBreaks?: boolean;
}

const WEB_ADDRESS = /^https?:\/\//i;
const MIN_TABLE_WIDTH = 480;
/** A heading inside a record's part is one step smaller than the part's own title. */
const HEADING_SIZES: Readonly<Record<number, string>> = { 1: "lg", 2: "md", 3: "sm", 4: "sm", 5: "xs", 6: "xs" };
const HEADING_TAGS: Readonly<Record<number, "h2" | "h3" | "h4" | "h5" | "h6">> = { 1: "h2", 2: "h3", 3: "h4", 4: "h5", 5: "h6" };

const targetOf = (href: string, context: BlockContext): LinkTarget | null => {
  if (WEB_ADDRESS.test(href)) return { href };
  return context.link?.(href) ?? null;
};

const InlineRun = ({ run, context }: Readonly<{ run: Inline; context: BlockContext }>) => {
  switch (run.kind) {
    case "text":
      return <>{run.text}</>;
    case "strong":
      return (
        <Text span inherit fw={600}>
          <Inlines inline={run.children} context={context} />
        </Text>
      );
    case "emphasis":
      return (
        <Text span inherit fs="italic">
          <Inlines inline={run.children} context={context} />
        </Text>
      );
    case "code":
      return <Code dir="ltr">{run.text}</Code>;
    case "image":
      return <>{context.image?.(run.src, run.alt) ?? <FilePath path={run.src} label={run.alt} />}</>;
    case "link": {
      const target = targetOf(run.href, context);
      const label = <Inlines inline={run.children} context={context} />;
      if (target === null) return <FilePath path={run.href} label={plainText(run.children)} />;
      if ("href" in target) {
        return (
          <Anchor inherit href={target.href} target="_blank" rel="noreferrer">
            {label}
          </Anchor>
        );
      }
      if ("path" in target) {
        return (
          <Anchor inherit component={Link} to={target.path} onClick={target.onFollow}>
            {label}
          </Anchor>
        );
      }
      return (
        <Anchor inherit component="button" type="button" onClick={target.onClick}>
          {label}
        </Anchor>
      );
    }
  }
};

/** The line a file's path may end with, as agents point into a file: `:12`, `:12:4` or `#L12`. */
const LINE_MARK = /(?::\d+(?:[:-]\d+)*|#L\d+(?:-L?\d+)?)$/;
const ROOTED = /^(?:\/|[a-z]:[\\/])/i;

/** Whether a file's words are the end of its whole path, so that they say which file it is on their own. */
const saysFile = (label: string, path: string): boolean => {
  const said = label.replace(LINE_MARK, "");
  return said !== "" && ROOTED.test(path) && path.replace(LINE_MARK, "").replaceAll("\\", "/").endsWith(`/${said.replaceAll("\\", "/")}`);
};

/** A file a record names without the app being able to open it: its words, then where it is, unless the words say that. */
export const FilePath = ({ path, label }: Readonly<{ path: string; label: string }>) =>
  saysFile(label, path) ? (
    <Code dir="ltr" title={path}>{label}</Code>
  ) : (
    <Text span inherit>
      {label !== "" && label !== path && `${label} `}
      <Code dir="ltr">{path}</Code>
    </Text>
  );

export const Inlines = ({ inline, context = {} }: Readonly<{ inline: readonly Inline[]; context?: BlockContext }>) => (
  <>
    {withKeys(inline, (run) => JSON.stringify(run)).map(({ key, item: run }) => (
      <InlineRun key={key} run={run} context={context} />
    ))}
  </>
);

const Item = ({ item, context }: Readonly<{ item: ListItem; context: BlockContext }>) => {
  // With soft breaks, an item's wrapped lines (read as a paragraph under its first line) flow on with it.
  const [first, ...rest] = item.children;
  const flows = context.softBreaks === true && first?.kind === "paragraph";
  const children = flows ? rest : item.children;
  const body = (
    <>
      <Inlines inline={item.inline} context={context} />
      {flows && (
        <>
          {" "}
          <Inlines inline={first.inline} context={context} />
        </>
      )}
      {children.length > 0 && <Blocks blocks={children} context={context} gap={4} />}
    </>
  );
  if (item.checked === null) return <List.Item>{body}</List.Item>;
  return (
    <List.Item
      icon={
        <ThemeIcon size={18} variant="transparent" color={item.checked ? "teal" : "gray"}>
          {item.checked ? <IconSquareCheck size={16} /> : <IconSquare size={16} />}
        </ThemeIcon>
      }
    >
      {body}
    </List.Item>
  );
};

const BlockView = ({ block, context }: Readonly<{ block: Block; context: BlockContext }>) => {
  switch (block.kind) {
    case "heading":
      return (
        <Text component={HEADING_TAGS[block.level] ?? "h6"} dir="auto" fw={600} size={HEADING_SIZES[block.level] ?? "sm"} m={0}>
          <Inlines inline={block.inline} context={context} />
        </Text>
      );
    case "paragraph":
      return (
        <Text size="sm" dir="auto" style={{ whiteSpace: context.softBreaks === true ? "normal" : "pre-line", overflowWrap: "anywhere" }}>
          <Inlines inline={block.inline} context={context} />
        </Text>
      );
    case "list":
      return (
        <List dir="auto" type={block.ordered ? "ordered" : "unordered"} size="sm" spacing={4} withPadding={false} style={{ overflowWrap: "anywhere", ...(context.softBreaks === true ? { whiteSpace: "normal" } : {}) }}>
          {withKeys(block.items, (item) => JSON.stringify(item)).map(({ key, item }) => (
            <Item key={key} item={item} context={context} />
          ))}
        </List>
      );
    case "table":
      return (
        <Table.ScrollContainer minWidth={MIN_TABLE_WIDTH}>
          <Table withTableBorder withColumnBorders striped fz="sm">
            <Table.Thead>
              <Table.Tr>
                {withKeys(block.header, plainText).map(({ key, item: cell }, index) => (
                  <Table.Th key={key} ta={block.align[index] ?? undefined}>
                    <Inlines inline={cell} context={context} />
                  </Table.Th>
                ))}
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {withKeys(block.rows, (row) => JSON.stringify(row)).map(({ key, item: row }) => (
                <Table.Tr key={key}>
                  {withKeys(row, plainText).map(({ key: cellKey, item: cell }, index) => (
                    <Table.Td key={cellKey} ta={block.align[index] ?? undefined}>
                      <Inlines inline={cell} context={context} />
                    </Table.Td>
                  ))}
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </Table.ScrollContainer>
      );
    case "code":
      return (
        <Code block dir="ltr" style={{ whiteSpace: "pre-wrap" }}>
          {block.text}
        </Code>
      );
    case "quote":
      return (
        <Blockquote p="sm" radius="md">
          <Blocks blocks={block.blocks} context={context} />
        </Blockquote>
      );
    case "image":
      return <>{context.image?.(block.src, block.alt) ?? <FilePath path={block.src} label={block.alt} />}</>;
    case "rule":
      return <Divider />;
  }
};

/** A record's blocks drawn as a person reads them: text, lists, tables and pictures, never the Markdown itself. */
export const Blocks = ({ blocks, context = {}, gap = "xs" }: Readonly<{ blocks: readonly Block[]; context?: BlockContext; gap?: number | string }>) => (
  <Stack gap={gap} data-testid="record-text">
    {withKeys(blocks, (block) => JSON.stringify(block)).map(({ key, item: block }) => (
      <BlockView key={key} block={block} context={context} />
    ))}
  </Stack>
);
