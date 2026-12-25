import { ACTION_KINDS } from "@contracts/catalog";
import { projectIdField, requiredTextArgument, textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { writeProblemReport } from "./ReportProblem";
import { showReport } from "./problem-report";

const PROJECT = projectIdField();

/** An agent writes a report; the dialog shows it, and only the person's click opens the form. */
export const ProblemReportActions = () => {
  useAction(
    () => ({
      descriptor: {
        key: "problem.report",
        kind: ACTION_KINDS.navigate,
        description:
          "Write a report of a problem in Nightshift and show it to the person, who opens the public bug form with it or closes it. Use it when you found a bug in Nightshift or cannot fix the problem. Private names, paths, addresses and keys are taken out. Show the returned text in the conversation too, and never open the form yourself.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: {
            projectId: PROJECT,
            host: { type: "string", description: "The agent the problem is about, by the app's id for it, when it is about one." },
            happened: { type: "string", description: "What happened, in English." },
            steps: { type: "string", description: "The steps that lead to it, in English." },
            error: { type: "string", description: "The error, in English." },
          },
          required: ["projectId", "happened", "steps", "error"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const happened = requiredTextArgument(args, "happened");
        const steps = requiredTextArgument(args, "steps");
        const error = requiredTextArgument(args, "error");
        const host = textArgument(args.host);
        const report = await writeProblemReport(projectId, { ...(host === "" ? {} : { host }), happened, steps, error });
        showReport(report);
        // Without the form's address: opening it is the person's yes.
        return { fields: report.fields, removed: report.removed };
      },
    }),
    [],
  );
  return null;
};
