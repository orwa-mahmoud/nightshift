// Moves sets of files to the Trash as Finder does, so that "Put Back" knows where each was.
// The sets come as JSON, and for each goes back null, or why it stayed.
ObjC.import("Foundation");

function run([given]) {
  const files = $.NSFileManager.defaultManager;
  const at = (path) => $.NSURL.fileURLWithPath($(path));
  const answers = JSON.parse(given).map((set) => {
    const moved = [];
    for (const from of set) {
      const to = $();
      const why = $();
      if (files.trashItemAtURLResultingItemURLError(at(from), to, why)) {
        moved.unshift({ from, to });
        continue;
      }
      let said = why.localizedDescription.js;
      for (const one of moved) {
        const stays = $();
        if (!files.moveItemAtURLToURLError(one.to, at(one.from), stays)) {
          said += ` ${one.from} is in the Trash and could not be put back: ${stays.localizedDescription.js}`;
        }
      }
      return said;
    }
    return null;
  });
  return JSON.stringify(answers);
}
