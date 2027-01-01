import type common from "../locales/en/common.json";
import type projects from "../locales/en/projects.json";
import type settings from "../locales/en/settings.json";
import type shifts from "../locales/en/shifts.json";
import type plans from "../locales/en/plans.json";
import type decisions from "../locales/en/decisions.json";
import type drafts from "../locales/en/drafts.json";
import type approval from "../locales/en/approval.json";
import type findings from "../locales/en/findings.json";
import type history from "../locales/en/history.json";
import type usage from "../locales/en/usage.json";
import type catalogs from "../locales/en/catalogs.json";
import type health from "../locales/en/health.json";
import type agents from "../locales/en/agents.json";
import type schedules from "../locales/en/schedules.json";
import type chat from "../locales/en/chat.json";
import type characters from "../locales/en/characters.json";
import type delegation from "../locales/en/delegation.json";
import type attestation from "../locales/en/attestation.json";
import type told from "../locales/en/told.json";
import type controlRoom from "../locales/en/control-room.json";

/** Keys are typed from the English files: a key that does not exist fails the typecheck. */
declare module "i18next" {
  interface CustomTypeOptions {
    defaultNS: "common";
    resources: {
      common: typeof common;
      projects: typeof projects;
      settings: typeof settings;
      shifts: typeof shifts;
      plans: typeof plans;
      decisions: typeof decisions;
      drafts: typeof drafts;
      approval: typeof approval;
      findings: typeof findings;
      history: typeof history;
      usage: typeof usage;
      catalogs: typeof catalogs;
      health: typeof health;
      agents: typeof agents;
      schedules: typeof schedules;
      chat: typeof chat;
      characters: typeof characters;
      delegation: typeof delegation;
      attestation: typeof attestation;
      told: typeof told;
      "control-room": typeof controlRoom;
    };
  }
}
