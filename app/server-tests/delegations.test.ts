import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, ERROR_CODES, HTTP_STATUS } from "../contracts/api.js";
import { ACTION_KINDS, NO_ARGUMENTS } from "../contracts/catalog.js";
import { CHAT_PATHS } from "../contracts/chat.js";
import type { AuthorityAnswer, AuthorityRequest, Delegation, FindResponse } from "../contracts/delegation.js";
import { AUTHORITY, DELEGATION_LEVELS, DELEGATION_PATHS, PERSON_CLICK_HEADER } from "../contracts/delegation.js";
import { type RunningServer, startServer } from "./support/server.js";

/** What a browser adds to a request from the app's own page. */
const FROM_THE_APP = { "sec-fetch-site": "same-origin" } as const;

describe("delegations over HTTP", () => {
  let root: string;
  let app: RunningServer;
  const send = (path: string, method: string, body?: unknown, extra: Record<string, string> = {}) =>
    fetch(`${app.url}${path}`, { method, headers: { [AUTH.headerName]: app.key, "content-type": "application/json", ...extra }, ...(body === undefined ? {} : { body: JSON.stringify(body) }) });
  const byPerson = { [PERSON_CLICK_HEADER]: "1", ...FROM_THE_APP };
  const listed = async () => ((await (await send(DELEGATION_PATHS.delegations, "GET")).json()) as { delegations: Delegation[] }).delegations;
  const stopRun: AuthorityRequest = { representative: null, action: "runs.stop", projectId: null, sessionId: null, conversation: null };
  const authority = async (request: AuthorityRequest) => (await (await send(DELEGATION_PATHS.authority, "POST", request)).json()) as AuthorityAnswer;

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-delegations-"));
    const config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    await writeFile(join(config, "nightshift", "projects.md"), "");
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config });
    const descriptor = { key: "runs.stop", description: "Stop a run.", kind: ACTION_KINDS.write, arguments: NO_ARGUMENTS };
    expect((await send(CHAT_PATHS.catalogEntries, "PUT", { screenId: "screen-1", descriptors: [descriptor] })).status).toBe(HTTP_STATUS.noContent);
  });

  afterEach(async () => {
    await app.close();
    await rm(root, { recursive: true, force: true });
  });

  it("grants only on the person's own click, and a revocation turns a queued call back to the person at once", async () => {
    const grant = { representative: null, actions: ["runs.stop"], level: DELEGATION_LEVELS.execute };
    for (const headers of [{}, { [PERSON_CLICK_HEADER]: "1" }, FROM_THE_APP]) {
      const refused = await send(DELEGATION_PATHS.delegations, "POST", grant, headers);
      expect(refused.status).toBe(HTTP_STATUS.forbidden);
      expect(((await refused.json()) as { error: string }).error).toBe(ERROR_CODES.forbiddenOrigin);
    }
    expect(await listed()).toEqual([]);
    expect(await authority(stopRun)).toMatchObject({ authority: AUTHORITY.ask, delegation: null });

    const granted = await send(DELEGATION_PATHS.delegations, "POST", grant, byPerson);
    expect(granted.status).toBe(HTTP_STATUS.created);
    const { delegation } = (await granted.json()) as { delegation: Delegation };
    expect(delegation).toMatchObject({ representative: null, actions: ["runs.stop"], level: "execute", revokedAt: null, decisions: false });
    expect(await listed()).toEqual([delegation]);

    // A call queued under the delegation would run while it stands.
    expect(await authority(stopRun)).toMatchObject({ authority: AUTHORITY.run, delegation: delegation.id });
    expect((await send(DELEGATION_PATHS.delegation(delegation.id), "DELETE", undefined, FROM_THE_APP)).status).toBe(HTTP_STATUS.forbidden);
    expect((await listed())[0]?.revokedAt).toBeNull();

    const revoked = await send(DELEGATION_PATHS.delegation(delegation.id), "DELETE", undefined, byPerson);
    expect(revoked.status).toBe(HTTP_STATUS.ok);
    const [kept] = await listed();
    expect(kept).toMatchObject({ id: delegation.id, level: "execute" });
    expect(kept?.revokedAt).toEqual(expect.any(String));
    // The same call, checked again when its turn comes after the revocation, goes to the person.
    expect(await authority(stopRun)).toMatchObject({ authority: AUTHORITY.ask, delegation: null });
    expect((await send(DELEGATION_PATHS.delegation(delegation.id), "PATCH", { level: "draft" }, byPerson)).status).toBe(HTTP_STATUS.badRequest);
  });

  it("answers no place for a request the records do not hold", async () => {
    const found = await send(`${DELEGATION_PATHS.find}?${new URLSearchParams({ q: "the lighthouse keeper" }).toString()}`, "GET");
    expect(found.status).toBe(HTTP_STATUS.ok);
    expect(((await found.json()) as FindResponse).destinations).toEqual([]);
  });
});
