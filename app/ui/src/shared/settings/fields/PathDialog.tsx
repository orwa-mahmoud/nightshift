import type { RuleSettingPath } from "@contracts/plans";
import { FolderDialog } from "@shared/folders/FolderDialog";
import { shortPath } from "@shared/folders/short-path";
import { groupOf } from "../rule-words";

interface Props {
  /** The name of the setting the path is for. */
  readonly setting: string;
  /** The folder its paths start from, as the server names it; null where it names none. */
  readonly from: string | null;
  /** Whether a folder or a file is picked. */
  readonly path: RuleSettingPath;
  readonly opened: boolean;
  readonly title: string;
  readonly error: string | null;
  readonly onClose: () => void;
  /** Takes the path as the setting keeps it. */
  readonly onPick: (path: string) => void;
}

/** Picks a folder or a file for a setting of a project, starting in the folder its paths are read from. */
export const PathDialog = ({ setting, from, path, opened, title, error, onClose, onPick }: Props) => {
  const start = from ?? undefined;
  // `~` stands for the person's home in the paths of a catalog alone.
  const takesHome = groupOf(setting) === "catalogs";
  return <FolderDialog opened={opened} title={title} start={start} files={path === "file"} error={error} onClose={onClose} onPick={(picked, home) => { onPick(shortPath(picked, { from: start, home: takesHome ? home : undefined })); }} />;
};
