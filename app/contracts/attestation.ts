/**
 * Who did what, independently verifiable: signed actions in each writer's own event stream, the
 * workspace's append-only key roster, and each person's own trust store. Verification never claims
 * completeness: a clone knows only the revocations it has seen. Every answer is read from `ns verify`.
 */

export const ATTESTATION_PATHS = {
  /** GET: every signed or unsigned action in the project, each classified. */
  verify: "/api/projects/:projectId/attestation",
  /** GET: claims made in the person's name that do not verify. */
  alerts: "/api/projects/:projectId/attestation/alerts",
  /** POST an `ActionDispute`, by the person's own click: record a dispute as a new signed action; the original stays. Answers the `VerifyResponse` after it. */
  dispute: "/api/projects/:projectId/attestation/disputes",
  /** GET: the roster's keys and the person's own trust in each. */
  keys: "/api/projects/:projectId/attestation/keys",
  /** POST a `KeyChange`, by the person's own click: register, endorse, rotate, revoke or trust a key, or grant an agent one. Answers the `KeysResponse` after it. */
  keyChange: "/api/projects/:projectId/attestation/keys",
} as const;

/** What verification found for one action. */
export const VERIFICATIONS = ["unsigned", "unknown", "invalid", "revoked", "verified", "disputed", "stale"] as const;
export type Verification = (typeof VERIFICATIONS)[number];

/** The part each person or agent played. */
export const ROLES = ["proposed", "executed", "escalated", "approved"] as const;
export type Role = (typeof ROLES)[number];

/** The canonical payload a signature covers, version 1; keys are written sorted. */
export interface ActionPayload {
  readonly v: 1;
  readonly action: string;
  readonly actionId: string;
  readonly workspace: string;
  readonly targets: readonly string[];
  /** The digest of the record's revision acted on. */
  readonly revision: string;
  readonly outcome: string;
  readonly at: string;
  readonly actor: string;
  readonly role: Role;
  /** The character the actor acted as, and who controlled it then. */
  readonly character: { readonly id: string; readonly name: string; readonly controlledBy: string } | null;
  readonly delegation: string | null;
  readonly agent: { readonly sessionId: string; readonly host: string; readonly model: string | null } | null;
  readonly keyId: string | null;
}

/** One action as verification sees it. */
export interface VerifiedAction {
  readonly payload: ActionPayload;
  /** The computer it was recorded on; empty when it had no name. No signature covers it. */
  readonly computer: string;
  readonly verification: Verification;
  /** Why, in words a person reads: which key, which revocation, which revision moved. */
  readonly reason: string;
  /** The signature's time falls in a window the roster marks uncertain after a compromise. */
  readonly uncertainTiming: boolean;
  /** Where the line came from in Git, apart from who signed: commit, author and pull request when known. */
  readonly introduced: { readonly commit: string; readonly author: string; readonly pullRequest: string | null } | null;
  /** Other approvals of the same target and revision that disagree with this one. */
  readonly conflicts: readonly string[];
  /** Whether the key had the authority the action needed, weighed apart from the signature; null when no verified key's authority could be weighed. */
  readonly authority: { readonly held: boolean; readonly reason: string } | null;
  /** The rules' `signing.require` names this action: it must verify, with its authority held. */
  readonly required: boolean;
}

export interface VerifyResponse {
  readonly actions: readonly VerifiedAction[];
  /** Streams or revisions the clone cannot account for. */
  readonly missingHistory: readonly string[];
  /** Always true: a clone knows only the revocations it has seen. */
  readonly incomplete: true;
}

/** The alerts route's answer: claims in the person's name that do not verify as theirs. */
export interface AlertsResponse {
  readonly actions: readonly VerifiedAction[];
}

export interface ActionDispute {
  readonly actionId: string;
  readonly reason: string;
}

/** What the roster records for a key, and what the person's own trust store says of it. */
export interface RosterKey {
  readonly keyId: string;
  readonly person: string;
  readonly fingerprint: string;
  /** A device's own key, or an agent's scoped, expiring grant. */
  readonly kind: "device" | "agent";
  readonly addedAt: string;
  readonly revokedAt: string | null;
  readonly replacedBy: string | null;
  /** The key whose entry vouched for it while trusted, `"recovery"` for a recovery registration, null for a key that vouched for itself. */
  readonly authorizedBy: string | null;
  /** The person compared this fingerprint out of band. */
  readonly trustedByMe: boolean;
  /** The person's trust reaches it: compared by hand, first seen on the computer that reads the roster, or vouched for by a key trusted then. */
  readonly trusted: boolean;
  /** The computer that reads the roster first saw this key, and no other, for the person. */
  readonly firstSeen: boolean;
  /** When that computer first saw the key; null when it is not the first seen for that person. */
  readonly knownSince: string | null;
  /** Who brought the key in through Git; null when Git does not say. */
  readonly broughtBy: string | null;
  /** One of the person's own keys: the screens offer rotate and revoke only on these. */
  readonly mine: boolean;
  /** The name it was registered under, such as the device's. */
  readonly label: string;
  /** Its private half is kept on this device. */
  readonly here: boolean;
  /** For an agent's key: what it may sign and until when. */
  readonly grant: { readonly actions: readonly string[]; readonly until: string | null } | null;
}

export interface KeysResponse {
  /** The name a new key of the person's is registered under: the one they set, or Git's. Null when there is neither. */
  readonly person: string | null;
  readonly keys: readonly RosterKey[];
}

export type KeyChange =
  | { readonly op: "register"; readonly label: string; readonly person?: string; readonly recovery?: string }
  | { readonly op: "endorse"; readonly keyId: string }
  | { readonly op: "rotate"; readonly keyId: string }
  | { readonly op: "revoke"; readonly keyId: string; readonly uncertainSince?: string }
  | { readonly op: "trust"; readonly keyId: string; readonly fingerprint: string }
  /** `actions` is never empty: a grant is always scoped. */
  | { readonly op: "grant"; readonly agentSession: string; readonly actions: readonly string[]; readonly until: string | null; readonly delegation?: string };
