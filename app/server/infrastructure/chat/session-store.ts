import { appendFile, mkdir, readdir, readFile, rename, writeFile } from "node:fs/promises";
import { join } from "node:path";
import type { SessionStore, StoredSession } from "../../application/chat/ports.js";

const SESSIONS = "sessions";
const TRANSCRIPTS = "transcripts";
const SESSION_FILE = /^[0-9a-f-]{36}\.json$/;

const isMissing = (error: unknown): boolean => error instanceof Error && "code" in error && error.code === "ENOENT";

/** Sessions and their Markdown transcripts in the person's app folder. */
export const fileSessionStore = (appFolder: string): SessionStore => {
  const sessions = join(appFolder, SESSIONS);
  const transcripts = join(appFolder, TRANSCRIPTS);
  return {
    async list() {
      let names: string[];
      try {
        names = await readdir(sessions);
      } catch (error) {
        if (isMissing(error)) return [];
        throw new Error(`reading chat sessions from ${sessions} failed`, { cause: error });
      }
      const found: StoredSession[] = [];
      for (const name of names.filter((candidate) => SESSION_FILE.test(candidate))) {
        const path = join(sessions, name);
        try {
          found.push(JSON.parse(await readFile(path, "utf8")) as StoredSession);
        } catch (error) {
          throw new Error(`reading the chat session ${path} failed`, { cause: error });
        }
      }
      return found;
    },
    async save(session) {
      await mkdir(sessions, { recursive: true });
      const path = join(sessions, `${session.summary.id}.json`);
      const temporary = `${path}.${String(process.pid)}.tmp`;
      await writeFile(temporary, `${JSON.stringify(session, null, 2)}\n`);
      await rename(temporary, path);
    },
    async appendTranscript(sessionId, markdown) {
      await mkdir(transcripts, { recursive: true });
      await appendFile(join(transcripts, `${sessionId}.md`), markdown);
    },
    async readTranscript(sessionId) {
      try {
        return await readFile(join(transcripts, `${sessionId}.md`), "utf8");
      } catch (error) {
        if (isMissing(error)) return undefined;
        throw new Error(`reading the transcript of ${sessionId} failed`, { cause: error });
      }
    },
  };
};
