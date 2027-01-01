import { AGENT_DOING, CONTROL_GROUPS, type AgentDoing, type ControlGroup } from "@contracts/control-room";
import classes from "./tones.module.css";

/** The looks a part of a dial can have: each a colour and a texture of its own, so neither is needed to tell them apart. */
export const TONES = ["solid", "striped", "dotted", "plain"] as const;
export type Tone = (typeof TONES)[number];

export const GROUP_TONES: Readonly<Record<ControlGroup, Tone>> = {
  [CONTROL_GROUPS.agent]: "solid",
  [CONTROL_GROUPS.started]: "striped",
  [CONTROL_GROUPS.nightshift]: "dotted",
  [CONTROL_GROUPS.other]: "plain",
};

export const DOING_TONES: Readonly<Record<AgentDoing, Tone>> = {
  [AGENT_DOING.working]: "solid",
  [AGENT_DOING.waiting]: "striped",
  [AGENT_DOING.idle]: "plain",
  [AGENT_DOING.unknown]: "dotted",
};

const SWATCH = 12;
const patternId = (tone: Tone): string => `control-room-${tone}`;

/** What a part in this tone is drawn with. */
export const paintOf = (tone: Tone): string => `url(#${patternId(tone)})`;

/** The textures, once on the page for every dial and swatch. */
export const Textures = () => (
  <svg className={classes.textures} aria-hidden>
    <defs>
      {TONES.map((tone) => (
        <pattern key={tone} id={patternId(tone)} className={classes[tone]} patternUnits="userSpaceOnUse" width={6} height={6} {...(tone === "striped" ? { patternTransform: "rotate(45)" } : {})}>
          <rect width={6} height={6} className={classes.ground} />
          {tone === "striped" && <rect width={2} height={6} className={classes.texture} />}
          {tone === "dotted" && <circle cx={3} cy={3} r={1.3} className={classes.texture} />}
        </pattern>
      ))}
    </defs>
  </svg>
);

/** The mark beside a name that says which part of a dial it is; hollow for the part no arc is drawn for. */
export const Swatch = ({ tone }: Readonly<{ tone: Tone | null }>) => (
  <svg className={classes.swatch} width={SWATCH} height={SWATCH} aria-hidden>
    {tone === null ? <rect x={1} y={1} width={SWATCH - 2} height={SWATCH - 2} rx={2} className={classes.hollow} /> : <rect width={SWATCH} height={SWATCH} rx={3} fill={paintOf(tone)} />}
  </svg>
);
