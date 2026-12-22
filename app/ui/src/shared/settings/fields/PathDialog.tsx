import type { RuleSettingPath } from "@contracts/plans";
import { FolderDialog } from "@shared/folders/FolderDialog";
import { shortPath } from "@shared/folders/short-path";
import { usePathBase } from "./path-base";

interface Props {
  readonly projectId: string;
  /** The name of the setting the path is for. */
  readonly setting: string;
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
export const PathDialog = ({ projectId, setting, path, opened, title, error, onClose, onPick }: Props) => {
  const { from, takesHome } = usePathBase(projectId, setting);
  return <FolderDialog opened={opened} title={title} start={from} files={path === "file"} error={error} onClose={onClose} onPick={(picked, home) => { onPick(shortPath(picked, { from, home: takesHome ? home : undefined })); }} />;
};
