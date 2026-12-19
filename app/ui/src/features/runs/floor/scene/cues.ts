import { MathUtils } from "three";
import { type SeatedFigure, TABLE_POSES, type TablePose } from "./competition";
import type { DirectedFigure, Posture, Swing } from "./figure";

const REST: Swing = { raise: -0.5, out: 0 };
const swing = (raise: number, out = 0): Swing => ({ raise, out });
const posture = (left: Swing, right: Swing, lean = 0): Posture => ({ arms: [left, right], lean });

/** The upper body in each pose of the judging table, `held` gestures after it began. What somebody holds is in the right hand. */
const POSTURES: Readonly<Record<TablePose, (held: number) => Posture>> = {
  [TABLE_POSES.listen]: () => posture(REST, REST),
  // Bent over the papers, the right hand up at the chin or with a glass before the face.
  [TABLE_POSES.examine]: (held) => posture(swing(-0.8), swing(-1.75 + Math.sin(held * 1.3) * 0.05, -0.2), 0.14),
  [TABLE_POSES.note]: (held) => posture(swing(-1.05 + Math.sin(held * 9) * 0.06, 0.35 + Math.sin(held * 4) * 0.08), swing(-1.1), 0.1),
  // The right arm up to the board, the left one open to the table.
  [TABLE_POSES.present]: (held) => posture(swing(-0.95 + Math.sin(held * 2.2) * 0.15, -0.35), swing(-2.35 + Math.sin(held * 1.7) * 0.08, 0.15)),
  [TABLE_POSES.vote]: (held) => posture(REST, swing(MathUtils.lerp(REST.raise, -1.9, MathUtils.smoothstep(held, 0, 0.5)), 0.05)),
  [TABLE_POSES.celebrate]: (held) => posture(swing(-2.6 + Math.sin(held * 9) * 0.2, -0.3), swing(-2.2 + Math.sin(held * 4.5) * 0.1, 0.2)),
  [TABLE_POSES.applaud]: (held) => {
    const clap = 0.2 + Math.sin(held * 13) * 0.18;
    return posture(swing(-1.35, clap), swing(-1.35, -clap));
  },
  // Up to both sides, then kept low: the shrug stays readable once nothing moves.
  [TABLE_POSES.shrug]: (held) => {
    const lift = held < 0.5 ? MathUtils.smoothstep(held, 0, 0.5) : MathUtils.lerp(1, 0.6, MathUtils.smoothstep(held, 1, 2));
    return posture(swing(MathUtils.lerp(REST.raise, -1.1, lift), -0.75 * lift), swing(MathUtils.lerp(REST.raise, -1.1, lift), 0.75 * lift));
  },
};

/** A figure of the floor as the judging table directs it: it turns to the table for as long as it has a part there. */
export const atTable = (figure: DirectedFigure, facing: number): SeatedFigure => ({
  act: (cue) => {
    figure.pose(cue === null ? null : POSTURES[cue.pose](cue.held));
    figure.gaze(cue?.gaze == null ? null : { at: cue.gaze });
    figure.hold(cue?.prop ?? null);
    figure.turn(cue === null ? null : facing);
  },
});
