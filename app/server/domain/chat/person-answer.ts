import { QUESTION_TOOL } from "../../../contracts/chat.js";

/** The person's answer to a permission or a question an agent raised. */
export type PersonAnswer =
  | { readonly behavior: "allow"; readonly updatedInput?: unknown }
  | { readonly behavior: "deny"; readonly message: string };

export interface PersonQuestion {
  readonly question: string;
  readonly options: readonly string[];
}

/** A host's questions as the one ask the session records and the screen answers: the question tool and its input. */
export const questionAsk = (questions: readonly PersonQuestion[]): { readonly tool: string; readonly input: unknown } => ({
  tool: QUESTION_TOOL,
  input: { questions: questions.map((question) => ({ question: question.question, options: question.options.map((label) => ({ label })) })) },
});

/** The option the person chose for each question, keyed by the question's text; none when they declined. */
export const chosenAnswers = (answer: PersonAnswer): Readonly<Record<string, string>> | undefined => {
  if (answer.behavior === "deny") return undefined;
  const updated = answer.updatedInput;
  const answers = typeof updated === "object" && updated !== null && "answers" in updated ? updated.answers : undefined;
  if (typeof answers !== "object" || answers === null || Array.isArray(answers)) return undefined;
  return Object.fromEntries(Object.entries(answers).filter((entry): entry is [string, string] => typeof entry[1] === "string"));
};
