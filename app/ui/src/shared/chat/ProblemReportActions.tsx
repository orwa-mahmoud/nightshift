import { ACTION_KINDS } from "@contracts/catalog";
import { projectIdField, requiredTextArgument } from "@shared/catalog/arguments";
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
          "Use it when you found a bug in Nightshift or cannot fix the problem, show the text in the conversation too, and never open the form yourself.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: {
            projectId: PROJECT,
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
        const report = await writeProblemReport(projectId, { happened, steps, error });
        showReport(report);
        return report;
      },
    }),
    [],
  );
  return null;
};
