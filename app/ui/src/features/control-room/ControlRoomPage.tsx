import { NAMESPACES } from "@core/constants";
import { Stack } from "@mantine/core";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { AlertedProvider, useAlerted } from "./alerts/alerted";
import { Alerts, OfAlert } from "./alerts/Alerts";
import { isFirstLook, useControlRoom } from "./api";
import { ControlFilters, useScope } from "./ControlFilters";
import { ControlRoomActions } from "./ControlRoomActions";
import { Crew } from "./Crew";
import { Dials } from "./Dials";
import { SCOPES } from "./groups";
import { OtherPrograms } from "./OtherPrograms";
import classes from "./page.module.css";
import { CONTROL_ROOM_PAGE_PATHS } from "@shared/control-room-paths";
import { StorageBay } from "./storage/StorageBay";
import { Textures } from "./tones";
import { AwaitedContext } from "./words";

/** The whole computer, live: what is used and whose it is, the agents that run, what needs the person, the room the agents' sessions take, and the largest programs no agent started. */
export const ControlRoomPage = () => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const room = useControlRoom();
  const [scope, setScope] = useScope();
  const alerted = useAlerted();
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
            <div className={classes.floor}>
              <div className={classes.side}><Alerts /></div>
              <div className={classes.crew}>
                <AlertedProvider value={alerted.pids}>
                  {alerted.kind !== null && <OfAlert kind={alerted.kind} how="marked" onAll={alerted.clear} />}
                  <Crew room={data} scope={scope} />
                </AlertedProvider>
              </div>
            </div>
          </AwaitedContext>
        )}
      </QueryState>
      <StorageBay listPath={CONTROL_ROOM_PAGE_PATHS.sessions} />
      {data != null && scope === SCOPES.all && data.others.length > 0 && (
        <AwaitedContext value={isFirstLook(data)}><OtherPrograms programs={data.others} /></AwaitedContext>
      )}
    </Stack>
  );
};
