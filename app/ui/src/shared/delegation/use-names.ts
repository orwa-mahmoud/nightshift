import { NAMESPACES } from "@core/constants";
import { useTranslation } from "react-i18next";
import { useCharacters } from "../characters/api";
import { useSessions } from "../chat/api";
import { useProjectNames } from "../project-names";
import { useProjects } from "../projects/use-projects";

/** What stands for an id whose name is not known: that it is still read, that it could not be read, or that it is gone. */
const useUnnamed = (): ((query: { readonly isPending: boolean; readonly data: unknown }, gone: string) => string) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const { t: tCommon } = useTranslation();
  return (query, gone) => {
    if (query.data !== undefined) return gone;
    return query.isPending ? tCommon("states.loading") : t("gone.unread");
  };
};

/** A character's name from its id, saying that it is retired or gone. */
export const useCharacterName = (): ((id: string) => string) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const { t: tCharacters } = useTranslation(NAMESPACES.characters);
  const characters = useCharacters();
  const unnamed = useUnnamed();
  return (id) => {
    const character = characters.data?.characters.find((each) => each.id === id);
    if (character === undefined) return unnamed(characters, t("gone.character"));
    return character.retired ? tCharacters("pick.retiredName", { name: character.name }) : character.name;
  };
};

/** What a delegation names by its id, as a person reads it: a name while it is there, words for one that is gone. */
export const useDelegationNames = () => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const projects = useProjects();
  const projectNames = useProjectNames();
  const sessions = useSessions();
  const characterName = useCharacterName();
  const unnamed = useUnnamed();
  const projectName = (id: string): string => projectNames.get(id) ?? unnamed(projects, t("gone.project"));
  return {
    characterName,
    projectName,
    /** A conversation by its title, and by its project's name where `withProject`: two can share a title. */
    sessionTitle: (id: string, withProject = false): string => {
      const session = sessions.data?.sessions.find((each) => each.id === id);
      if (session === undefined) return unnamed(sessions, t("gone.session"));
      return withProject && session.projectId !== null ? `${session.title} · ${projectName(session.projectId)}` : session.title;
    },
  };
};
