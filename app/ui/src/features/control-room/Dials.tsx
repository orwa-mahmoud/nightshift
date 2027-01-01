import { AGENT_DOING, type AgentDoing, type ControlPoint, type ControlRoom } from "@contracts/control-room";
import { NAMESPACES } from "@core/constants";
import { MINUTE_MS } from "@core/time";
import { MEASURE_ICONS, useFigureWords } from "@shared/computer-use/figure-words";
import { useFormat } from "@shared/format";
import { useTranslation } from "react-i18next";
import { Dial, type DialPart } from "./Dial";
import classes from "./dial.module.css";
import { FigureLine } from "./FigureLine";
import { GROUPS, isInScope, type Measured, narrowed, type Scope, SCOPES } from "./groups";
import { DOING_TONES, GROUP_TONES } from "./tones";
import { isOnlyOpen, useLiveWords } from "./words";

const DOINGS: readonly AgentDoing[] = [AGENT_DOING.working, AGENT_DOING.waiting, AGENT_DOING.idle, AGENT_DOING.unknown];

/** Points further apart than this had no screen open between them, so nothing was read there. */
const POINTS_JOINED_MS = 2.5 * MINUTE_MS;

/** Memory or the processor: how much is used, whose it is, and how the last hour went. */
const MeasuredDial = ({ measured, room, scope }: Readonly<{ measured: Measured; room: ControlRoom; scope: Scope }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const { name, ofComputer } = useFigureWords();
  const live = useLiveWords();
  const { say } = live;
  const whole = { memory: room.computer.memory, processor: room.computer.cores }[measured];
  const dial = narrowed(room, measured, scope);
  const missing = live.isAwaited && measured === "processor" ? t("dials.awaited") : say(measured, null);
  const parts: readonly DialPart[] = GROUPS.map((group) => ({
    key: group,
    label: t(group === "other" && scope !== SCOPES.all ? "groups.rest" : `groups.${group}`),
    tone: GROUP_TONES[group],
    value: dial[group],
    words: say(measured, dial[group]),
  }));
  return (
    <Dial
      measure={measured}
      icon={MEASURE_ICONS[measured]}
      label={name(measured)}
      figure={dial.used === null ? "—" : say(measured, dial.used)}
      against={dial.used === null ? missing : (ofComputer(measured, room.computer) ?? "")}
      parts={parts}
      whole={whole}
    >
      <FigureLine<ControlPoint>
        moments={room.line}
        valueOf={(point) => point[measured].used}
        partOf={(point) => (point[measured].agent === null ? null : point[measured].agent + (point[measured].started ?? 0))}
        joinedWithin={POINTS_JOINED_MS}
        label={t("dials.hour", { measure: name(measured) })}
        say={(value) => say(measured, value)}
        highest={(amount, when) => t("dials.highest", { amount, when })}
        testId="last-hour"
      />
    </Dial>
  );
};

const DiskDial = ({ disk }: Readonly<Pick<ControlRoom, "disk">>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const { name, say } = useFigureWords();
  const used = disk === null ? null : disk.total - disk.free;
  const parts: readonly DialPart[] = [
    { key: "used", label: t("dials.used"), tone: "plain", value: used, words: say("disk", used) },
    { key: "free", label: t("dials.free"), tone: null, value: disk?.free ?? null, words: say("disk", disk?.free ?? null) },
  ];
  return (
    <Dial
      measure="disk"
      icon={MEASURE_ICONS.disk}
      label={name("disk")}
      figure={used === null ? "—" : say("disk", used)}
      against={disk === null ? say("disk", null) : t("dials.diskHas", { amount: say("disk", disk.total) })}
      parts={parts}
      whole={disk?.total ?? null}
    />
  );
};

const AgentsDial = ({ room, scope }: Readonly<{ room: ControlRoom; scope: Scope }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const { name } = useFigureWords();
  const format = useFormat();
  const agents = room.agents.filter((agent) => isInScope(agent, scope) && !isOnlyOpen(agent));
  const count = (doing: AgentDoing): number => agents.filter((agent) => agent.doing === doing).length;
  // An agent that keeps nothing of what it does is rare, and named only then.
  const shown = DOINGS.filter((doing) => doing !== AGENT_DOING.unknown || count(doing) > 0);
  return (
    <Dial
      measure="agents"
      icon={MEASURE_ICONS.agents}
      label={name("agents")}
      figure={room.unlisted ? "—" : format.number(agents.length)}
      against={t(room.unlisted ? "unlisted" : "dials.running")}
      parts={room.unlisted ? [] : shown.map((doing) => ({ key: doing, label: t(`doing.${doing}`), tone: DOING_TONES[doing], value: count(doing), words: format.number(count(doing)) }))}
      whole={room.unlisted ? null : agents.length}
    />
  );
};

/** The whole computer at a glance: memory, processor and disk against what there is, and the agents by what they do. */
export const Dials = ({ room, scope }: Readonly<{ room: ControlRoom; scope: Scope }>) => (
  <div className={classes.dials}>
    <MeasuredDial measured="memory" room={room} scope={scope} />
    <MeasuredDial measured="processor" room={room} scope={scope} />
    <DiskDial disk={room.disk} />
    <AgentsDial room={room} scope={scope} />
  </div>
);
