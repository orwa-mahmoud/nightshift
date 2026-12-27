import { mkdir, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";

/** The file a list keeps its contract in, and the folder with a file for each of its items. */
export const CONTRACT = "contract.md";
export const ITEMS = "items";

const HEADING = "## Items";
const BOLD = /^- \[(?<state>.)\] \*\*(?<title>.+?)\*\*(?<rest>.*)$/u;
const PLAIN = /^- \[(?<state>.)\] (?<title>.+?)(?<rest> <!-- id: .*)?$/u;
const ID = /<!-- id: ([a-z0-9]{4}) -->/u;
const NAVIGATION = /<!-- nightshift:nav -->[\s\S]*?<!-- \/nightshift:nav -->\n\n?/gu;
const ITEM = /^# (?<title>.+)\n\n- \[(?<state>.)\] (?:Done|Stopped)(?<rest>.*)\n(?:\n(?<own>[\s\S]*))?$/u;

const idIn = (line: string): string | undefined => ID.exec(line)?.[1];

/** The name of an item's file: its place, its title and its id. */
const nameOf = (place: number, title: string, id: string | undefined): string => {
  const words = title.replace(/^\d+\. /u, "").toLowerCase().replaceAll(/[^a-z0-9]+/gu, "-").replaceAll(/^-|-$/gu, "");
  return `${[String(place).padStart(2, "0"), words, ...(id === undefined ? [] : [id])].join("-")}.md`;
};

/**
 * Write the list `text`, its contract, `## Items` and its items, as the files of `folder`: what a
 * person or an agent who writes a list by hand leaves, before Nightshift links its pages.
 */
export const writeList = async (folder: string, text: string): Promise<void> => {
  const end = text.includes("\r\n") ? "\r\n" : "\n";
  const write = (path: string, said: string) => writeFile(path, said.replaceAll("\n", end));
  const [contract = "", items = ""] = text.replaceAll("\r\n", "\n").split(new RegExp(`^${HEADING}$`, "mu"));
  await rm(join(folder, ITEMS), { recursive: true, force: true });
  await mkdir(join(folder, ITEMS), { recursive: true });
  await write(join(folder, CONTRACT), `${contract.trimEnd()}\n`);
  const blocks = items.split(/^(?=- \[)/mu).filter((block) => block.trim() !== "");
  await Promise.all(blocks.map(async (block, index) => {
    const [first = "", ...lines] = block.trimEnd().split("\n");
    const { state = " ", title = "", rest = "" } = (BOLD.exec(first) ?? PLAIN.exec(first))?.groups ?? {};
    const own = lines.map((line) => line.replace(/^ {2}/u, "")).join("\n");
    const file = `# ${title}\n\n- [${state}] ${state === "-" ? "Stopped" : "Done"}${rest}\n${own === "" ? "" : `\n${own}\n`}`;
    await write(join(folder, ITEMS, nameOf(index + 1, title, idIn(rest))), file);
  }));
};

/** The path of each item's file under `folder`, in the order of the list. */
export const itemFiles = async (folder: string): Promise<string[]> =>
  (await readdir(join(folder, ITEMS))).filter((name) => name.endsWith(".md")).sort().map((name) => join(folder, ITEMS, name));

/** The list of `folder` as one text, the way `writeList` takes it: without the pages' navigation. */
export const readList = async (folder: string): Promise<string> => {
  const end = (await readFile(join(folder, CONTRACT), "utf8")).includes("\r\n") ? "\r\n" : "\n";
  const said = async (file: string) => (await readFile(file, "utf8")).replaceAll(end, "\n").replaceAll(NAVIGATION, "");
  const items = await Promise.all((await itemFiles(folder)).map(async (file) => {
    const text = await said(file);
    const { title = "", state = "", rest = "", own = "" } = ITEM.exec(text)?.groups ?? {};
    if (title === "") throw new Error(`${file} is not an item's file:\n${text}`);
    const lines = own.trimEnd().split("\n").filter((line) => line !== "").map((line) => `  ${line}\n`);
    return `- [${state}] **${title}**${rest}\n${lines.join("")}`;
  }));
  return `${(await said(join(folder, CONTRACT))).trimEnd()}\n\n${HEADING}\n\n${items.join("")}`.replaceAll("\n", end);
};
