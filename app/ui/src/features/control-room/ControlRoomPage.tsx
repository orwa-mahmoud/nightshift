import { NAMESPACES } from "@core/constants";
import { Stack } from "@mantine/core";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { isFirstLook, useControlRoom } from "./api";
import { ControlFilters, useScope } from "./ControlFilters";
import { ControlRoomActions } from "./ControlRoomActions";
import { Crew } from "./Crew";
import { Dials } from "./Dials";
import { SCOPES } from "./groups";
import { OtherPrograms } from "./OtherPrograms";
import { CONTROL_ROOM_PAGE_PATHS } from "@shared/control-room-paths";
import { StorageBay } from "./storage/StorageBay";
import { Textures } from "./tones";
import { AwaitedContext } from "./words";

/** The whole computer, live: what is used and whose it is, the agents that run, the largest programs no agent started, and the room the agents' sessions take. */
export const ControlRoomPage = () => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const room = useControlRoom();
  const [scope, setScope] = useScope();
  const { data } = room;
  return (
    <Stack gap="lg">
      <PageHeading name={t("title")} />
      <ControlFilters scope={scope} onChange={setScope} />
      <QueryState isPending={room.isPending} error={room.error} hasData={data !== undefined} onRetry={() => void room.refetch()}>
        {data === null && <StateView state={{ kind: "empty", message: t("olderCore") }} />}
        {data != null && (
          <AwaitedContext value={isFirstLook(data)}>
            <Textures />
            <Dials room={data} scope={scope} />
            <ControlRoomActions />
            <Crew room={data} scope={scope} />
            {scope === SCOPES.all && data.others.length > 0 && <OtherPrograms programs={data.others} />}
          </AwaitedContext>
        )}
      </QueryState>
      <StorageBay listPath={CONTROL_ROOM_PAGE_PATHS.sessions} />
    </Stack>
  );
};
