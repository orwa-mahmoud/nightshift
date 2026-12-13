/** Orders strings by UTF-16 code unit, as a plain `sort()` does: byte order for the ASCII file names the tools sort, the order the core uses for the contract digest. */
export const byCodeUnit = (left: string, right: string): number => {
  if (left === right) return 0;
  return left < right ? -1 : 1;
};
