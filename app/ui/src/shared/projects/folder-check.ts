import type { RecordsResponse, RecordsWay } from "@contracts/projects";
import { CHECK_AFTER_MS, NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { useDebouncedValue } from "@mantine/hooks";
import { worded } from "@shared/api/worded";
import { useTranslation } from "react-i18next";
import { useRecordsPreview } from "./records";
import { useHome } from "./use-projects";

/** Where the words keep the core's reasons against a records folder. */
const REFUSED = "records.refused";

/** The core's reason against starting fresh in a folder that holds records already. */
const HELD = "recordsFolderHeld";

/** Says what stands in the way of a change, a sentence each: the shifts at work, or the core's reason in the reader's language, or in the core's own words when the app has none for it. */
export const useRefusals = (): ((answer: Pick<RecordsResponse, "atWork" | "said" | "why">) => readonly string[]) => {
  const { t, i18n } = useTranslation(NAMESPACES.projects);
  const home = useHome();
  return ({ atWork, said, why }) => {
    if (atWork.length > 0) return atWork.map((name) => (name === "" ? t("migrate.atWorkUnnamed") : t("migrate.atWork", { name: leftToRight(name) })));
    const reason = why === undefined || why === null ? null : worded({ i18n, ns: NAMESPACES.projects, home }, REFUSED, why);
    return [reason ?? said];
  };
};

/** What a typed records folder comes to. */
export interface FolderCheck {
  /** Its whole path; null while nothing is known of it. */
  readonly place: string | null;
  /** Why it cannot be used, in words; null while nothing speaks against it. */
  readonly problem: string | null;
  /** It holds records already, so it can be taken into use instead of filled with new ones. */
  readonly holdsRecords: boolean;
}

const UNKNOWN: FolderCheck = { place: null, problem: null, holdsRecords: false };

/** Looks at the folder a person types while they type it, the way `way` would use it; nothing is looked at while `folder` is null. */
export const useFolderCheck = (projectId: string, way: RecordsWay, folder: string | null): FolderCheck => {
  const refusals = useRefusals();
  const [settled] = useDebouncedValue(folder, CHECK_AFTER_MS);
  const { data } = useRecordsPreview(projectId, settled === null || settled === "" || settled !== folder ? null : { way, folder: settled });
  if (data === undefined) return UNKNOWN;
  // A shift at work speaks against the change, not against the folder.
  const refused = !data.able && data.atWork.length === 0;
  return { place: data.to, problem: refused ? refusals(data).join(" ") : null, holdsRecords: refused && data.why?.key === HELD };
};
