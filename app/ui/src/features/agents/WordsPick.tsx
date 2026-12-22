import type { AgentInfo, AgentModel } from "@contracts/agents";
import { AGENT_WORD } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { MultiSelect } from "@mantine/core";
import { withSaved } from "@shared/ui/choices";
import { useClearButton } from "@shared/ui/use-clear-button";
import { useState } from "react";
import { useTranslation } from "react-i18next";

const wordsOf = (agents: readonly AgentInfo[], read: (model: AgentModel) => readonly string[]): string[] => [
  ...new Set(agents.flatMap((agent) => agent.connections.flatMap((connection) => connection.models.flatMap(read)))),
];

/** The words `read` finds on the agent's own models; while they carry none, the ones any agent's models carry. */
export const knownWords = (agent: AgentInfo, agents: readonly AgentInfo[], read: (model: AgentModel) => readonly string[]): string[] => {
  const own = wordsOf([agent], read);
  return own.length > 0 ? own : wordsOf(agents, read);
};

type Props = Readonly<{
  label: string;
  description?: string | undefined;
  known: readonly string[];
  value: readonly string[];
  onChange: (words: string[]) => void;
  disabled?: boolean;
}>;

/** Words picked from the ones that are known. One that is not among them is a line of its own to choose, so a misspelled word is never taken for a new one. */
export const WordsPick = ({ label, description, known, value, onChange, disabled = false }: Props) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const clearButtonProps = useClearButton({ label });
  const [search, setSearch] = useState("");
  const typed = search.trim();
  const isKnown = [...known, ...value].some((word) => word.toLowerCase() === typed.toLowerCase());
  const added = !isKnown && AGENT_WORD.test(typed) ? [{ value: typed, label: t("models.addWord", { word: typed }) }] : [];
  return (
    <MultiSelect
      label={label}
      description={description}
      data={[...withSaved(known.map((word) => ({ value: word, label: word })), value), ...added]}
      value={[...value]}
      onChange={onChange}
      searchValue={search}
      onSearchChange={setSearch}
      nothingFoundMessage={typed === "" ? t("models.typeWord") : t("models.wordShape")}
      // Enter picks the line that is marked; with none, what is typed stays for the person to correct.
      onKeyDown={(event) => { if (event.key === "Enter" && typed !== "") event.preventDefault(); }}
      disabled={disabled}
      searchable
      selectFirstOptionOnChange
      hidePickedOptions
      clearable
      clearButtonProps={clearButtonProps}
    />
  );
};
