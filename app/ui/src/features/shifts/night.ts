import { HELPER_ENDS, type TimelineEvent, type TimelineHelper, type TimelineResponse, TIMELINE_KINDS } from "@contracts/timeline";
import { byTime, isoOfEpoch } from "@core/time";

/** A moment of a shift; one about an agent that was noticed at work carries that agent. */
export interface NightEvent extends TimelineEvent {
  readonly helper?: TimelineHelper;
}

/** A shift's timeline with the agents noticed at work among its moments, so whatever follows the moments follows them too. */
export interface Night extends Omit<TimelineResponse, "events"> {
  readonly events: readonly NightEvent[];
}

/** When a noticed agent began and, once it has, when it ended. */
const momentsOf = (helper: TimelineHelper): readonly NightEvent[] => {
  const moment = (kind: NightEvent["kind"], seconds: number, failed: boolean): NightEvent => ({
    id: `${helper.id}:${kind}`, kind, at: isoOfEpoch(seconds), itemId: helper.itemId, decisionId: null, title: helper.task, role: null, number: null, failed, left: null, said: null, helper,
  });
  const began = moment(TIMELINE_KINDS.agentJoined, helper.from, false);
  return helper.to === null ? [began] : [began, moment(TIMELINE_KINDS.agentEnded, helper.to, helper.ended === HELPER_ENDS.failed)];
};

/** The timeline as it is shown. */
export const nightOf = (timeline: TimelineResponse): Night => {
  const { helpers = [] } = timeline;
  return helpers.length === 0 ? timeline : { ...timeline, events: [...timeline.events, ...helpers.flatMap(momentsOf)].toSorted(byTime) };
};

/** Every noticed agent the moments name, the first to begin first. */
export const helpersIn = (events: readonly NightEvent[]): readonly TimelineHelper[] =>
  events.flatMap(({ kind, helper }) => (kind === TIMELINE_KINDS.agentJoined && helper !== undefined ? [helper] : []));
