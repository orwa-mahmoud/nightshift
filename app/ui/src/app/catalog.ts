import { APPROVAL_POLICIES } from "@contracts/catalog";
import { reportUnexplained } from "@shared/api/failure";
import { ActionCatalog } from "@shared/catalog/catalog";
import { askAuthority } from "@shared/delegation/api";

/** The app's one catalog: the screens, the assistant and the doors for outside agents all call it. A failure the server explained is the person's to read, not a fault to log. */
export const catalog = new ActionCatalog(APPROVAL_POLICIES.writes, (error, key) => { reportUnexplained(error, `action:${key}`); });
// An agent session's call is decided by the person's delegations when it would run.
catalog.setAuthority(askAuthority);
