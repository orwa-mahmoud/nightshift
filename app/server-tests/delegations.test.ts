import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, ERROR_CODES, HTTP_STATUS } from "../contracts/api.js";
import { ACTION_KINDS, NO_ARGUMENTS } from "../contracts/catalog.js";
import { CHARACTER_PATHS, type CharacterResponse } from "../contracts/characters.js";
import { CHAT_PATHS } from "../contracts/chat.js";
import type { AuthorityAnswer, AuthorityRequest, Delegation, FindResponse } from "../contracts/delegation.js";
import { AUTHORITY, DELEGATION_LEVELS, DELEGATION_PATHS, PERSON_CLICK_HEADER } from "../contracts/delegation.js";
import { removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";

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
    root = await temporaryFolder("nightshift-delegations-");
    const config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    await writeFile(join(config, "nightshift", "projects.md"), "");
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config });
    const descriptor = { key: "runs.stop", description: "Stop a run.", kind: ACTION_KINDS.write, arguments: NO_ARGUMENTS };
    expect((await send(CHAT_PATHS.catalogEntries, "PUT", { screenId: "screen-1", descriptors: [descriptor] })).status).toBe(HTTP_STATUS.noContent);
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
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

  it("still changes a delegation whose character was retired since, and takes no new name that is not there", async () => {
    const { character } = (await (await send(CHARACTER_PATHS.characters, "POST", { name: "Ada" }, byPerson)).json()) as CharacterResponse;
    const { delegation } = (await (await send(DELEGATION_PATHS.delegations, "POST", { representative: character.id, level: DELEGATION_LEVELS.execute }, byPerson)).json()) as { delegation: Delegation };
    expect((await send(CHARACTER_PATHS.character(character.id), "PATCH", { retired: true }, byPerson)).ok).toBe(true);
    const change = (body: unknown) => send(DELEGATION_PATHS.delegation(delegation.id), "PATCH", body, byPerson);
    expect((await change({ level: DELEGATION_LEVELS.draft })).status).toBe(HTTP_STATUS.ok);
    expect(await listed()).toMatchObject([{ id: delegation.id, representative: character.id, level: DELEGATION_LEVELS.draft }]);
    expect((await change({ projects: ["gone"] })).status).toBe(HTTP_STATUS.badRequest);
    expect((await send(DELEGATION_PATHS.delegations, "POST", { representative: character.id, level: DELEGATION_LEVELS.draft }, byPerson)).status).toBe(HTTP_STATUS.badRequest);
  });

  it("answers no place for a request the records do not hold", async () => {
    const found = await send(`${DELEGATION_PATHS.find}?${new URLSearchParams({ q: "the lighthouse keeper" }).toString()}`, "GET");
    expect(found.status).toBe(HTTP_STATUS.ok);
    expect(((await found.json()) as FindResponse).destinations).toEqual([]);
  });
});
