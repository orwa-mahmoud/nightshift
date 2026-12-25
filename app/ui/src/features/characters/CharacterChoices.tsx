import { type CharacterChoice, type CharactersResponse, type EffectiveCharacter, CHARACTER_SCOPES } from "@contracts/characters";
import { NAMESPACES } from "@core/constants";
import { Anchor, Group, Stack, Text } from "@mantine/core";
import { CharacterPicker, useCharacterLookup } from "@shared/characters/characters";
import { useProjectNames } from "@shared/project-names";
import { useProjects } from "@shared/projects/use-projects";
import { PROJECTS_LIST_PATH } from "@shared/project-tabs";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useCall } from "./use-call";
import type { CharacterChanges } from "./use-character-changes";

/** The person's default, and each project's own choice, each with a reset. */
export const CharacterChoices = ({ response, changes }: Readonly<{ response: CharactersResponse; changes: CharacterChanges }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const projects = useProjects();
  const projectNames = useProjectNames();
  const lookup = useCharacterLookup();
  const call = useCall("character.choose");
  const personal: EffectiveCharacter = { character: response.personDefault, from: response.personDefault === null ? null : CHARACTER_SCOPES.person };
  const choose = (choice: CharacterChoice) => { void call.run(() => changes.choose(choice)); };
  const defaultName = lookup(response.personDefault)?.name ?? t(response.personDefault === null ? "pick.none" : "pick.gone");
  // With no character and no choice made, every picker would open onto nothing.
  if (response.characters.length === 0 && response.personDefault === null && Object.keys(response.projects).length === 0) {
    return (
      <Section title={t("choices.label")}>
        <Text size="sm" c="dimmed" data-testid="character-choices-empty">
          {t("choices.none")}
        </Text>
      </Section>
    );
  }
  return (
    <Section title={t("choices.label")}>
      <Stack gap="sm">
        <Text size="xs" c="dimmed">
          {t("choices.hint")}
        </Text>
        <Group justify="space-between" wrap="nowrap" data-testid="character-choice" data-scope="person">
          <Text size="sm">{t("choices.person")}</Text>
          <CharacterPicker
            effective={personal}
            scope={CHARACTER_SCOPES.person}
            label={t("choices.person")}
            place={t("choices.personPlace")}
            busy={call.pending}
            onChoose={(character) => { choose({ scope: CHARACTER_SCOPES.person, character }); }}
          />
        </Group>
        <Text size="sm" fw={500}>
          {t("choices.projects")}
        </Text>
        <QueryState isPending={projects.isPending} error={projects.error} hasData={projects.data !== undefined} onRetry={() => void projects.refetch()}>
          {projects.data?.projects.length === 0 && (
            <Text size="xs" c="dimmed">
              {t("choices.noProjects")}{" "}
              <Anchor inherit component={Link} to={PROJECTS_LIST_PATH}>
                {t("choices.addProject")}
              </Anchor>
            </Text>
          )}
          {projects.data?.projects.map((project) => {
            const name = projectNames.get(project.id) ?? project.name;
            const own = response.projects[project.id] ?? null;
            const effective: EffectiveCharacter = own === null ? personal : { character: own, from: CHARACTER_SCOPES.project };
            return (
              <Group key={project.id} justify="space-between" wrap="nowrap" data-testid="character-choice" data-scope="project" data-project={project.id}>
                <Stack gap={0} style={{ minInlineSize: 0 }}>
                  <Text size="sm" truncate>
                    {name}
                  </Text>
                  {own === null && (
                    <Text size="xs" c="dimmed">
                      {t("choices.followsDefault", { name: defaultName })}
                    </Text>
                  )}
                </Stack>
                <CharacterPicker
                  effective={effective}
                  scope={CHARACTER_SCOPES.project}
                  label={t("choices.projectOf", { project: name })}
                  place={name}
                  busy={call.pending}
                  onChoose={(character) => { choose({ scope: CHARACTER_SCOPES.project, target: project.id, character }); }}
                />
              </Group>
            );
          })}
        </QueryState>
        {call.error !== null && <StateView state={{ kind: "failed", message: call.error }} />}
      </Stack>
    </Section>
  );
};
