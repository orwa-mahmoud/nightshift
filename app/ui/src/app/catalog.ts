import { APPROVAL_POLICIES } from "@contracts/catalog";
import { reportError } from "@shared/api/report-error";
import { ActionCatalog } from "@shared/catalog/catalog";

/** The app's one catalog: the screens, the assistant and the doors for outside agents all call it. */
export const catalog = new ActionCatalog(APPROVAL_POLICIES.writes, (error, key) => { reportError(error, `action:${key}`); });
