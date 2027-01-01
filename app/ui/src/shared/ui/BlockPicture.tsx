import { Tooltip, UnstyledButton } from "@mantine/core";
import { useElementSize } from "@mantine/hooks";
import type { CSSProperties, ReactNode } from "react";
import { FIELDSET_RESET } from "./fieldset";
import type { Box } from "./treemap";
import classes from "./block-picture.module.css";

/** The picture's shape until its own size is known. */
const ASPECT = 2.4;

/** A picture of blocks, drawn for the shape it has on the page. */
export const BlockPicture = ({ label, children }: Readonly<{ label: string; children: (aspect: number) => ReactNode }>) => {
  const { ref, width, height } = useElementSize();
  return (
    <fieldset style={FIELDSET_RESET} aria-label={label}>
      {/* The blocks are placed by percentages, which a fieldset does not measure by its own height. */}
      <div ref={ref} className={classes.picture}>
        {children(width > 0 && height > 0 ? width / height : ASPECT)}
      </div>
    </fieldset>
  );
};

interface BlockProps {
  readonly box: Box;
  readonly name: string;
  /** How much it stands for, in a few characters. */
  readonly size: string;
  /** What is said of it on hover, on focus and to a screen reader, its name first. */
  readonly said: readonly string[];
  readonly striped?: boolean;
  /** The colour of its group, where no style of the page gives it one. */
  readonly tint?: string;
  readonly onPress: () => void;
}

/** One block of the picture. */
export const PictureBlock = ({ box, name, size, said, striped = false, tint, onPress, ...data }: Readonly<BlockProps & Record<`data-${string}`, string>>) => {
  const place: CSSProperties & { "--tint"?: string } = {
    insetInlineStart: `${String(box.x)}%`,
    top: `${String(box.y)}%`,
    width: `${String(box.width)}%`,
    height: `${String(box.height)}%`,
    ...(tint === undefined ? {} : { "--tint": tint }),
  };
  return (
    <Tooltip.Floating label={<>{said.map((line) => <div key={line}>{line}</div>)}</>}>
      <UnstyledButton className={classes.block} data-striped={striped} aria-label={said.join(", ")} style={place} onClick={onPress} {...data}>
        <span className={classes.fill}>
          <span className={classes.name}><bdi>{name}</bdi></span>
          <span className={classes.size}>{size}</span>
        </span>
      </UnstyledButton>
    </Tooltip.Floating>
  );
};
