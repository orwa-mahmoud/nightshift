/** A box of a treemap, in percent of the picture's width and height. */
export interface Box {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

export const WHOLE: Box = { x: 0, y: 0, width: 100, height: 100 };

/** The worst shape of a row of `areas` laid along a side of `length`: 1 is a square, more is longer. */
const worstShape = (areas: readonly number[], length: number): number => {
  const sum = areas.reduce((total, area) => total + area, 0);
  return Math.max(...areas.map((area) => Math.max((length * length * area) / (sum * sum), (sum * sum) / (length * length * area))));
};

/**
 * One box inside `within` for each weight, its area in proportion, kept as near a square as it goes.
 * `aspect` is the picture's width over its height, so the shapes are judged as they are seen. The
 * weights come largest first; one that is zero or less gets a box with no size.
 */
export const boxesOf = (weights: readonly number[], within: Box, aspect: number): readonly Box[] => {
  const total = weights.reduce((sum, weight) => sum + Math.max(0, weight), 0);
  const scale = total === 0 ? 0 : (within.width * aspect * within.height) / total;
  const areas = weights.map((weight) => Math.max(0, weight) * scale);
  const boxes: Box[] = [];
  // Widths are measured in the unit of the height until a box is handed out.
  let left = { x: within.x * aspect, y: within.y, width: within.width * aspect, height: within.height };
  let at = 0;
  while (at < areas.length) {
    const side = Math.min(left.width, left.height);
    let row = areas.slice(at, at + 1);
    if (side <= 0 || (row[0] ?? 0) <= 0) {
      boxes.push({ x: left.x / aspect, y: left.y, width: 0, height: 0 });
      at += 1;
      continue;
    }
    for (let next = areas[at + row.length]; next !== undefined && next > 0 && worstShape([...row, next], side) <= worstShape(row, side); next = areas[at + row.length]) row = [...row, next];
    const thickness = row.reduce((sum, area) => sum + area, 0) / side;
    const stands = left.width >= left.height;
    let along = 0;
    for (const area of row) {
      const length = area / thickness;
      boxes.push(stands ? { x: left.x / aspect, y: left.y + along, width: thickness / aspect, height: length } : { x: (left.x + along) / aspect, y: left.y, width: length / aspect, height: thickness });
      along += length;
    }
    left = stands ? { ...left, x: left.x + thickness, width: left.width - thickness } : { ...left, y: left.y + thickness, height: left.height - thickness };
    at += row.length;
  }
  return boxes;
};

/** One block of a picture in groups: a part, or the small ones of its group together. */
export interface GroupBlock<TGroup, TPart> {
  readonly group: TGroup;
  readonly parts: readonly TPart[];
  readonly weight: number;
  readonly box: Box;
}

/**
 * Every part as a block in proportion to its weight, the parts of a group together and the largest first.
 * The parts of a group that weigh less than `ownShare` of the whole stand as one block.
 */
export const groupBlocks = <TGroup, TPart>(groups: readonly { readonly group: TGroup; readonly parts: readonly TPart[] }[], weightOf: (part: TPart) => number, ownShare: number, aspect: number): readonly GroupBlock<TGroup, TPart>[] => {
  const sumOf = (parts: readonly TPart[]): number => parts.reduce((sum, part) => sum + weightOf(part), 0);
  const weighed = groups
    .map(({ group, parts }) => ({ group, parts: parts.filter((part) => weightOf(part) > 0) }))
    .map((each) => ({ ...each, weight: sumOf(each.parts) }))
    .filter(({ weight }) => weight > 0)
    .sort((left, right) => right.weight - left.weight);
  const least = weighed.reduce((sum, { weight }) => sum + weight, 0) * ownShare;
  const places = boxesOf(weighed.map(({ weight }) => weight), WHOLE, aspect);
  return weighed.flatMap(({ group, parts }, at) => {
    const small = parts.filter((part) => weightOf(part) < least);
    // One small part alone keeps its name: joining it to nothing would only hide it.
    const joined = new Set(small.length > 1 ? small : []);
    const blocks = [...parts.filter((part) => !joined.has(part)).map((part) => [part]), ...(joined.size === 0 ? [] : [[...joined]])]
      .map((each) => ({ parts: each, weight: sumOf(each) }))
      .sort((left, right) => right.weight - left.weight);
    const boxes = boxesOf(blocks.map(({ weight }) => weight), places[at] ?? WHOLE, aspect);
    return blocks.map((block, index) => ({ group, ...block, box: boxes[index] ?? WHOLE }));
  });
};
