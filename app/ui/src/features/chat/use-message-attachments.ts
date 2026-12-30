import { ATTACHMENT_KINDS, RECORD_ATTACHMENTS } from "@contracts/chat";
import { fileNameOf } from "@core/path-names";
import { useFailureText } from "@shared/api/failure";
import { attachRecord, uploadAttachment } from "@shared/chat/api";
import { ACTION_KINDS } from "@contracts/catalog";
import { textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useDraftAttachments } from "./attachments";
import type { RecordChoice } from "./RecordMenu";
import { onSession } from "./on-session";

interface AttachTo {
  readonly sessionId: string | null;
  /** The conversation the attachments are kept in, started when there is none yet. */
  readonly ensureSession: () => Promise<string>;
  /** Whether the conversation has a project whose records can be attached. */
  readonly takesRecords: boolean;
}

/** What goes with the message being written: files the person picks, and records of the project, by hand or by an agent. */
export const useMessageAttachments = ({ sessionId, ensureSession, takesRecords }: AttachTo) => {
  const failure = useFailureText();
  const files = useDraftAttachments(ensureSession, failure);
  const attachFiles = (picked: readonly File[]) => {
    for (const file of picked) {
      void files.attach({ name: file.name, bytes: file.size, kind: ATTACHMENT_KINDS.upload, record: null, mediaType: file.type }, (id) => uploadAttachment(id, file));
    }
  };
  const attachChoice = (choice: Pick<RecordChoice, "label" | "request">) =>
    files.attach({ name: choice.label, bytes: 0, kind: ATTACHMENT_KINDS.record, record: choice.request.record, mediaType: "" }, (id) => attachRecord(id, { ...choice.request, name: choice.label }));
  useAction(
    () => ({
      descriptor: {
        key: "chat.attachRecord",
        kind: ACTION_KINDS.write,
        description:
          "Attach one of the project's records to the message being written in the open conversation: a receipt, a decision, a plan, a shift's evidence or a shift's shift log. The record stays where it is and goes to the agent by its path when the person sends the message. Name it by its path inside the project, as the shift, decision and plan screens name it.",
        arguments: {
          type: "object",
          properties: {
            record: { type: "string", enum: Object.values(RECORD_ATTACHMENTS), description: "Which kind of record it is." },
            path: { type: "string", description: "The record's path inside the project." },
          },
          required: ["record", "path"],
          additionalProperties: false,
        },
        ...onSession(sessionId),
      },
      isAvailable: () => takesRecords,
      run: async (args) => {
        const record = Object.values(RECORD_ATTACHMENTS).find((candidate) => candidate === args.record);
        const path = textArgument(args.path);
        if (record === undefined) throw new Error(`the record must be one of ${Object.values(RECORD_ATTACHMENTS).join(", ")}, not ${JSON.stringify(args.record)}`);
        if (path === "") throw new Error("name the record by its path inside the project");
        const attached = await attachChoice({ label: fileNameOf(path), request: { record, path } });
        if ("error" in attached) throw new Error(`the ${record} at ${path} could not be attached: ${attached.error}`);
        return attached.attachment;
      },
    }),
    [takesRecords, ensureSession],
  );
  return { files, attachFiles, attachChoice };
};
