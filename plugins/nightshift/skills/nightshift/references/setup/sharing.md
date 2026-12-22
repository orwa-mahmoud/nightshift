# Sharing records through Git, by category or path

Changing what a site shares, the repository that holds the records, the personal room, and changes
that come in with a pull.

To share more or less, use `"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" share`, the same operation the
app's Sharing section and the CLI use. `ns share` shows each category (plans, decisions, receipts,
evidence, events, catalogs, rules) and each path with its actual files, what Git tracks, ignores or
does not know, links in shared records others cannot follow, and secrets, keys, raw sessions,
runtime state or databases that would be shared. `ns share --set <category|path>=shared|personal`
previews a change; show the owner that preview, including any tracked path it would ignore and that
ignoring it does not withdraw copies already in Git history, and add `--apply` only on their yes.
Apply rewrites only Nightshift's own block of `$NS/.gitignore` and keeps every line the owner wrote;
it never stages, untracks, commits, pushes or changes a remote. A public and a private repository
are treated the same.

## The repository that holds the records

`ns share` prints it as `repository`. It is `$NS/`'s own when that has a remote, else the one the project is
in, and everything works the same in both: `ns share` and `--apply`, Doctor, accepting what a pull changed,
and the code each shift's folder ends in. A repository inside `$NS/` with no remote is the owner's private
backup: it is shared with nobody, the project's Git cannot see into it, and `--apply` refuses beside it.

To share records that have a private backup, or to start a repository of their own:

1. Without `$NS/.git`, run `git -C "$NS" init`. When the project is in a repository too, keep a
   `.nightshift/` line in its `.gitignore`.
2. Before the first commit, run `"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" scaffold shared`. It keeps a `.gitignore` that is there. A
   backup's leaves out less than a team's does, so for one offer the owner the shipped team file in its place,
   `$NIGHTSHIFT_PLUGIN_ROOT/skills/nightshift/references/templates/gitignore.txt`, and carry over the lines they wrote.
3. Show what the first push would send. `git -C "$NS" ls-files -ci --exclude-standard` lists the files the
   backup committed that the rules now keep private: with the owner's yes, `git -C "$NS" rm --cached --quiet`
   on each stops tracking it. Earlier commits still hold them, so say that a push of that history shares them
   too, and that a new repository is the way to share none of it.
4. The owner creates the remote, adds it and pushes. Then run `ns share` and read back what it calls sensitive.

Never add the remote and never push yourself, unless the owner orders that exact step.

## The room, and what a pull changes

Each person also has a room outside the repository for what stays theirs: `ns room` names it,
`ns room --init-git` gives it its own local Git history, and `ns room --promote <path>` previews
copying one personal record into the shared tree, with what it links to and anything sensitive,
before `--apply` copies it. When a pull changes shared rules, plans or catalogs, they stay data
until the owner accepts them with `ns share --accept`.

Shared records carry each person's name, so tell the owner which name theirs is: `ns person` prints it,
with Git's while they set none. Record another only when they give one, with `ns person --name "<name>"`,
and `--computer "<name>"` when they work on several computers and want them told apart. Both stay in the
person's own folder and are never shared as a setting.
