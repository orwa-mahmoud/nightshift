import type { PromoteAnswer } from "@contracts/sharing";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Autocomplete, Badge, Button, Group, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { requiredText } from "@shared/characters/requests";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { keepRoomHistory, promoteRecord, useRoom } from "./api";
import { Part, PathText, Row } from "./parts";
import { useClick } from "./use-click";

const HISTORY_KEY = "room.history";
const PROMOTE_PREVIEW_KEY = "room.promotePreview";
const PROMOTE_KEY = "room.promote";

/** What a promote would copy, or copied: from where to where, the personal records it links to, and anything sensitive. */
const PromoteView = ({ answer, where }: Readonly<{ answer: PromoteAnswer; where: (path: string) => string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return (
    <Stack gap="xs" data-testid="room-promote-preview">
      <Text size="sm">
        {t("room.from")}: <PathText path={where(answer.from)} />
      </Text>
      <Text size="sm">
        {t("room.to")}: <PathText path={where(answer.to)} />
      </Text>
      {answer.dependencies.length === 0 ? (
        <Text size="sm" c="dimmed">
          {t("room.noDependencies")}
        </Text>
      ) : (
        <Part title={t("room.dependencies")}>
          {answer.dependencies.map((path) => (
            <Group key={path} data-testid="room-dependency">
              <PathText path={where(path)} />
            </Group>
          ))}
        </Part>
      )}
      {answer.sensitive.length > 0 && (
        <Part title={t("sharing.sensitive")}>
          {answer.sensitive.map((one) => (
            <Row key={one.path} testId="room-sensitive">
              <Group gap="xs" wrap="wrap">
                <PathText path={where(one.path)} />
                <Badge size="sm" color="red" variant="light" tt="none">
                  {t(`sharing.sensitiveKinds.${one.kind}`)}
                </Badge>
              </Group>
            </Row>
          ))}
        </Part>
      )}
    </Stack>
  );
};

/**
 * The person's room: where it is, whether it keeps its own history, the personal paths its layout
 * moves, and promoting one record into the shared tree after its preview. Nothing is staged.
 */
export const RoomPanel = ({ projectId, personal, where }: Readonly<{ projectId: string; personal: readonly string[]; where: (path: string) => string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const queryClient = useQueryClient();
  const room = useRoom(projectId);
  const { click, busy, error } = useClick();
  const [path, setPath] = useState("");
  const [preview, setPreview] = useState<{ path: string; answer: PromoteAnswer } | null>(null);
  const [promoted, setPromoted] = useState<PromoteAnswer | null>(null);
  const project = { type: "string" as const, enum: [projectId], description: "The project's id." };
  const promoteSchema = {
    type: "object",
    properties: { projectId: project, path: { type: "string", description: "The personal record to promote, as the project names it." } },
    required: ["projectId", "path"],
    additionalProperties: false,
  };

  useAction(
    () => ({
      descriptor: {
        key: HISTORY_KEY,
        kind: ACTION_KINDS.write,
        description: "Make the person's room its own Git repository, local only with no remote, so personal records keep their own history.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: project }, required: ["projectId"], additionalProperties: false },
      },
      personOnly: true,
      isAvailable: () => room.data?.history === false,
      run: async () => {
        const answer = await keepRoomHistory(projectId);
        await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.room(projectId) });
        return answer;
      },
    }),
    [projectId, room.data?.history, queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: PROMOTE_PREVIEW_KEY,
        kind: ACTION_KINDS.read,
        description: "Preview promoting a personal record into the shared tree: where it would be copied, the personal records it links to, and sensitive content. Changes nothing.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: promoteSchema,
      },
      run: async (args) => {
        const named = requiredText(args, "path");
        const answer = await promoteRecord(projectId, { path: named, apply: false });
        setPath(named);
        setPromoted(null);
        setPreview({ path: named, answer });
        return answer;
      },
    }),
    [projectId],
  );

  useAction(
    () => ({
      descriptor: {
        key: PROMOTE_KEY,
        kind: ACTION_KINDS.write,
        description: "Copy a personal record into the shared tree, without staging it. Preview it first with room.promotePreview.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: promoteSchema,
      },
      personOnly: true,
      run: async (args) => {
        const answer = await promoteRecord(projectId, { path: requiredText(args, "path"), apply: true });
        setPreview(null);
        setPromoted(answer);
        await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.sharing(projectId) });
        return answer;
      },
    }),
    [projectId, queryClient],
  );

  // A preview stands only for the path it was asked for; editing the path asks for a new one.
  const previewed = preview !== null && preview.path === path ? preview : null;

  return (
    <Part title={t("room.title")}>
      <Stack gap="sm" data-testid="room">
        <Text size="sm" c="dimmed">
          {t("room.intro")}
        </Text>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
        <QueryState isPending={room.isPending} error={room.error} hasData={room.data !== undefined} onRetry={() => void room.refetch()}>
          {room.data !== undefined && (
            <Stack gap="xs">
              <Text size="sm" data-testid="room-location">
                {t("room.location")}: <PathText path={room.data.path} />
              </Text>
              <Group gap="sm">
                <Text size="sm" data-testid="room-history">
                  {room.data.history ? t("room.history") : t("room.noHistory")}
                </Text>
                {!room.data.history && (
                  <Button size="xs" variant="default" loading={busy === HISTORY_KEY} onClick={() => void click(HISTORY_KEY, { projectId })}>
                    {t("room.keepHistory")}
                  </Button>
                )}
              </Group>
              {room.data.overrides.length > 0 && (
                <Part title={t("room.overrides")}>
                  {room.data.overrides.map((override) => (
                    <Group key={override.key} gap="xs" wrap="wrap" data-testid="room-override">
                      <Badge size="sm" variant="default" tt="none" dir="ltr">
                        {override.key}
                      </Badge>
                      <PathText path={override.path} />
                      {override.refused !== null && (
                        <Text size="xs" c="orange" data-testid="room-override-refused">
                          {t("room.overrideRefused", { reason: override.refused })}
                        </Text>
                      )}
                    </Group>
                  ))}
                </Part>
              )}
            </Stack>
          )}
        </QueryState>
        <Part title={t("room.promote")}>
          <Text size="sm" c="dimmed">
            {t("room.promoteIntro")}
          </Text>
          <Group gap="sm" align="flex-end" wrap="wrap">
            <Autocomplete
              label={t("room.promotePath")}
              data={personal.map((one) => ({ value: one, label: where(one) }))}
              value={path}
              onChange={(value) => {
                setPath(value);
                setPromoted(null);
              }}
            />
            <Button variant="default" loading={busy === PROMOTE_PREVIEW_KEY} disabled={path.trim() === ""} onClick={() => void click(PROMOTE_PREVIEW_KEY, { projectId, path })}>
              {t("room.promotePreview")}
            </Button>
          </Group>
          {previewed !== null && (
            <>
              <PromoteView answer={previewed.answer} where={where} />
              <Group>
                <Button loading={busy === PROMOTE_KEY} onClick={() => void click(PROMOTE_KEY, { projectId, path: previewed.path })}>
                  {t("room.promoteApply")}
                </Button>
              </Group>
            </>
          )}
          {promoted !== null && (
            <Alert color="teal" variant="light" role="status" data-testid="room-promoted">
              <Stack gap="xs">
                <Text size="sm">{t("room.promoted")}</Text>
                <PromoteView answer={promoted} where={where} />
              </Stack>
            </Alert>
          )}
        </Part>
      </Stack>
    </Part>
  );
};
