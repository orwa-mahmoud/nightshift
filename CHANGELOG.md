# Changelog

Installs pin to the `version` in `plugins/nightshift/.claude-plugin/plugin.json`, so every entry here is a
version users receive. Dates are release dates; the tags carry the exact trees.

## [0.77.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.76.0...v0.77.0) (2027-01-02)


### Features

* a shared event history holds the signed actions and public keys ([83792e4](https://github.com/orwa-mahmoud/nightshift/commit/83792e4d0c6be67e247c0dc9f4af2b327851a4cd))
* run core 0.17.0 ([#555](https://github.com/orwa-mahmoud/nightshift/issues/555)) ([d1451fb](https://github.com/orwa-mahmoud/nightshift/commit/d1451fb84b9d354fdb8d99185bdfaf9c6f5956b0))


### Bug Fixes

* ask once about the same uncommitted files in a merged worktree ([c09a4fa](https://github.com/orwa-mahmoud/nightshift/commit/c09a4fa0d8b0e84a225312aac4c701b55205bcd9))

## [0.76.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.75.0...v0.76.0) (2027-01-02)


### Features

* a session of any agent is read in the app and followed while it works ([25845b9](https://github.com/orwa-mahmoud/nightshift/commit/25845b947a38270d8d18d50a5e424425b90fe99c))
* a storage bay draws every agent's sessions by the room they take ([83a5f91](https://github.com/orwa-mahmoud/nightshift/commit/83a5f916a2b234a88a0676751e24d0a17a0dc314))
* chosen sessions of agents go to the Trash from the list ([c2662c9](https://github.com/orwa-mahmoud/nightshift/commit/c2662c9156181509941ef9969644c3abe0cbca8a))
* run core 0.16.0 ([#550](https://github.com/orwa-mahmoud/nightshift/issues/550)) ([226c6d4](https://github.com/orwa-mahmoud/nightshift/commit/226c6d49dbc62c40c54f69b90df96f0373f13915))
* show the computer in the Control Room ([f0183d5](https://github.com/orwa-mahmoud/nightshift/commit/f0183d57a82665b547c5b3f6c5d00bb046aa03ec))
* tell what runs on the computer and whose it is ([e780627](https://github.com/orwa-mahmoud/nightshift/commit/e7806272dea632970d0a82b7f90b9707d6b6e789))
* the Control Room tells what needs the person, by limits they set ([849887c](https://github.com/orwa-mahmoud/nightshift/commit/849887cd48a51ae4425d88c49a8a715a11625d05))

## [0.75.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.74.0...v0.75.0) (2027-01-01)


### Features

* an item shows what changed in it, when and by whom ([5e6932d](https://github.com/orwa-mahmoud/nightshift/commit/5e6932d56aff9bb90af70d3958caf232312bcf7b))
* old build output and indexes of projects that are gone go by themselves ([0b5d945](https://github.com/orwa-mahmoud/nightshift/commit/0b5d9457089e809694de98526fa74f3e345332fc))
* run core 0.15.0 ([#545](https://github.com/orwa-mahmoud/nightshift/issues/545)) ([837f50d](https://github.com/orwa-mahmoud/nightshift/commit/837f50df209dceeaf843ed809fb650190bf55cea))

## [0.74.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.73.0...v0.74.0) (2026-12-31)


### Features

* a new contract holds only the person's own rules ([2003f5a](https://github.com/orwa-mahmoud/nightshift/commit/2003f5a2546ba14459aebb23f99c0abb0e9cd67b))
* give the agent the contract and the gates itself ([afb7420](https://github.com/orwa-mahmoud/nightshift/commit/afb74206823da0c15ef0e7e05e4f56b38f2a692d))
* keep a plan's gates and who works it outside its contract ([d9bb555](https://github.com/orwa-mahmoud/nightshift/commit/d9bb555416d4dc05ea0ad491005dae75f436e18a))
* keep every change of a shift's contract and gates ([1664e32](https://github.com/orwa-mahmoud/nightshift/commit/1664e321f48ddebe07e3f15834739ed155f42d05))
* read and change the contract and gates on a shift's page ([71b7109](https://github.com/orwa-mahmoud/nightshift/commit/71b710923114848611747488bccd1ced13c3389a))
* run core 0.14.0 ([#538](https://github.com/orwa-mahmoud/nightshift/issues/538)) ([bb42751](https://github.com/orwa-mahmoud/nightshift/commit/bb4275179ee9ff81326ab9811c2aad51170892e0))
* show a plan's order and recommendations above its items ([e61d119](https://github.com/orwa-mahmoud/nightshift/commit/e61d119ba70e0bd7bd6b348975d071762e76f99f))
* warn about missing gates and evidence only when asked to ([5d877d1](https://github.com/orwa-mahmoud/nightshift/commit/5d877d1257816476a18550c08ae8b14b242d9368))


### Bug Fixes

* **codex:** give background shifts the scheduled sandbox ([#528](https://github.com/orwa-mahmoud/nightshift/issues/528)) ([d16b3ca](https://github.com/orwa-mahmoud/nightshift/commit/d16b3ca73119d54d84d0496a12911cf532d6b8ae))

## [0.73.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.72.0...v0.73.0) (2026-12-31)


### Features

* keep every action with the thing it was clicked on ([ea52506](https://github.com/orwa-mahmoud/nightshift/commit/ea52506b368a45ebc2546f9e9e5ba11908e7a430))
* run core 0.13.0 ([#533](https://github.com/orwa-mahmoud/nightshift/issues/533)) ([d6e4e78](https://github.com/orwa-mahmoud/nightshift/commit/d6e4e78476df343f8e8e836cd721342091dba05f))
* show an item its own findings, whatever its receipt says ([7588ad8](https://github.com/orwa-mahmoud/nightshift/commit/7588ad8f248d72d6f2fd65348150705ba8cbbea0))
* show Codex the fresh-session offer from the hooks ([0765269](https://github.com/orwa-mahmoud/nightshift/commit/0765269574e820f926a229f86f4d49f5fae2d4b3))


### Bug Fixes

* run the real Cursor CLI and honour a plan's own helper ([2cdbfe8](https://github.com/orwa-mahmoud/nightshift/commit/2cdbfe870d495b13bfdb1a279df5a8fda5073de0))
* start the only waiting plan without asking ([3d0482c](https://github.com/orwa-mahmoud/nightshift/commit/3d0482cf470dd8650de63c8977ac66c945d638c2))

## [0.72.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.71.0...v0.72.0) (2026-12-30)


### Features

* put agents a script ran on the shift's record ([dfa3e40](https://github.com/orwa-mahmoud/nightshift/commit/dfa3e40aedff1a76f21f4eacf0526366c6dbeb7c))
* run core 0.12.0 ([#526](https://github.com/orwa-mahmoud/nightshift/issues/526)) ([9143393](https://github.com/orwa-mahmoud/nightshift/commit/91433931a4c665d366d641b2b524e3c90ba2622b))

## [0.71.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.70.0...v0.71.0) (2026-12-30)


### Features

* copy chosen Nightshift records to the team's repository with /nightshift:sync-to-repo ([#506](https://github.com/orwa-mahmoud/nightshift/issues/506)) ([d141e5c](https://github.com/orwa-mahmoud/nightshift/commit/d141e5cb8f63f7d2dfaa18ce3c3a98a59d81c086))


### Bug Fixes

* run core 0.11.1 ([#519](https://github.com/orwa-mahmoud/nightshift/issues/519)) ([cdcc400](https://github.com/orwa-mahmoud/nightshift/commit/cdcc4000ca809e5a908a269300fcbe123fb78740))

## [0.70.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.69.0...v0.70.0) (2026-12-30)


### Features

* ask another agent one short question with ns ask-agent ([83c13e1](https://github.com/orwa-mahmoud/nightshift/commit/83c13e12c086241d1566f0d9f322de8108cdc8f1))
* ask once in a chat before a decision is signed as the person ([4f3904d](https://github.com/orwa-mahmoud/nightshift/commit/4f3904d9135c913383d76fd873b50307c1fa1aba))
* change a started shift, copy its settings and sign what a person does ([fb96406](https://github.com/orwa-mahmoud/nightshift/commit/fb964064abe1ee8cd1fa79c9196237ac37f17f45))
* choose whether a shift fixes every bug it finds ([3a4f019](https://github.com/orwa-mahmoud/nightshift/commit/3a4f019037c97f7ee0bbe40b5bc1522895344fcd))
* decide what becomes of a shift's worktree when it is archived ([5bc4960](https://github.com/orwa-mahmoud/nightshift/commit/5bc496000a78093f258e8cf4cc881758f9ac9fd9))
* give a new plan its skills as it is made ([be774c1](https://github.com/orwa-mahmoud/nightshift/commit/be774c10d84f3c835cd5abbcc2dce7b7a29ca427))
* have a second model look for overlap in what agents are told ([28516d1](https://github.com/orwa-mahmoud/nightshift/commit/28516d14d893ec2f39b4c3bb272bda7288ed8ed3))
* keep a record of every agent that works on a shift ([239bbab](https://github.com/orwa-mahmoud/nightshift/commit/239bbab5646bb764348ffc4427773fc4a5ad23a5))
* keep every snag in a file of its own ([f1c1be4](https://github.com/orwa-mahmoud/nightshift/commit/f1c1be4bdd37217d823eec28249be4f489dee441))
* keep one set of catalogs for every project ([a5eecc3](https://github.com/orwa-mahmoud/nightshift/commit/a5eecc314f3528f08413c43c4d3f6203a8863b3c))
* let a stop finish the running command first ([449777c](https://github.com/orwa-mahmoud/nightshift/commit/449777c839a93ce10cf6bba8b97c6b3e1d442f36))
* let several Reviewers read one item, and say how they agree ([130d97b](https://github.com/orwa-mahmoud/nightshift/commit/130d97b7aeb7ebf7c711f2a503da323f78773415))
* limit how many rounds of review an item gets ([2524e62](https://github.com/orwa-mahmoud/nightshift/commit/2524e628cf29c0de957a7216c92be89ae52f2f07))
* record a decision made in a conversation outside a shift ([df57c39](https://github.com/orwa-mahmoud/nightshift/commit/df57c395f316a7ffbb1e3c93e0e636e13e871174))
* record what is decided in a shift's chat with the shift ([4f9b39e](https://github.com/orwa-mahmoud/nightshift/commit/4f9b39e1e54995bff03f387565a2075d5bd6034c))
* run core 0.11.0 ([#512](https://github.com/orwa-mahmoud/nightshift/issues/512)) ([84103b3](https://github.com/orwa-mahmoud/nightshift/commit/84103b37260ea4f47fca69abdd9c2d14c3f0a0c2))
* run several accounts of one agent, each with its own name ([b9690f6](https://github.com/orwa-mahmoud/nightshift/commit/b9690f6fc1af8fac2cf1cf970fac8f6ce9cf4e29))
* say what each clean-up in Health removes, keeps and frees ([2869903](https://github.com/orwa-mahmoud/nightshift/commit/28699038f8e6962320d81a21aca4291acb12c2ee))
* show and change everything an agent is told ([d082b2e](https://github.com/orwa-mahmoud/nightshift/commit/d082b2e20319a19e95ba7eef961147eef4412100))


### Bug Fixes

* answer Stop at once, however large the conversation is ([fb96406](https://github.com/orwa-mahmoud/nightshift/commit/fb964064abe1ee8cd1fa79c9196237ac37f17f45))
* count a worktree that a session made with Git itself ([de9d3c9](https://github.com/orwa-mahmoud/nightshift/commit/de9d3c93bfa12681283e8e197333b32aaba9302e))
* count what a shift used from each session's own turns ([acacfe8](https://github.com/orwa-mahmoud/nightshift/commit/acacfe8964fc86e7028d3ecc62ecd327bcb1f321))
* run each hook once in Cursor when the Claude Code copy is loaded too ([fb96406](https://github.com/orwa-mahmoud/nightshift/commit/fb964064abe1ee8cd1fa79c9196237ac37f17f45))
* say what to do when an agent cannot start a turn ([fb96406](https://github.com/orwa-mahmoud/nightshift/commit/fb964064abe1ee8cd1fa79c9196237ac37f17f45))
* start an agent without the marks of the conversation that starts it ([0c03df9](https://github.com/orwa-mahmoud/nightshift/commit/0c03df96efd5e6f5627221c355e507250e082de3))

## [0.69.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.68.0...v0.69.0) (2026-12-28)


### Features

* carry an answer to the shift that goes on with its default ([521440f](https://github.com/orwa-mahmoud/nightshift/commit/521440fdbd045a9d4c48f0cdce63bac50d764043))
* draw database changes as a clear diagram ([41c9251](https://github.com/orwa-mahmoud/nightshift/commit/41c925197346a2f08913121e5a581bbc5a328f0b))
* keep the contract and each item of a punch list in files of their own ([5140977](https://github.com/orwa-mahmoud/nightshift/commit/5140977b7686abbc5ec99f1a93741056bd607f2b))
* look at earlier work before planning proposes an approach ([80ff750](https://github.com/orwa-mahmoud/nightshift/commit/80ff750f586dc5be66fa7a43a5e1558407d708e0))
* migrate earlier plans and shifts to a file for each item ([802e047](https://github.com/orwa-mahmoud/nightshift/commit/802e04743347c43e46054f6dba0d2a6e2bc73e7c))
* name the lists a migration leaves to somebody, and how to finish them ([0466d1a](https://github.com/orwa-mahmoud/nightshift/commit/0466d1a62d3ea8a6162aa0aec7020bc3548127e4))
* run core 0.10.0 ([#501](https://github.com/orwa-mahmoud/nightshift/issues/501)) ([738895a](https://github.com/orwa-mahmoud/nightshift/commit/738895a0020e6d6369ca2b111326d11bc45d9dd5))


### Bug Fixes

* hold only the conversation that works the shift ([1e5e560](https://github.com/orwa-mahmoud/nightshift/commit/1e5e56034fc9ce1956cbb11ef488773777f0b639))
* open the app at the projects page from any folder ([633f82e](https://github.com/orwa-mahmoud/nightshift/commit/633f82e7f1db71b1770cc974a39a5d856724b2bb))

## [0.68.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.67.0...v0.68.0) (2026-12-26)


### Features

* close an item in one shell call ([2845c87](https://github.com/orwa-mahmoud/nightshift/commit/2845c870a69d2647ff0ad703b139f2c0c7db0124))
* import a skill and choose the skills of one conversation ([6e029a0](https://github.com/orwa-mahmoud/nightshift/commit/6e029a033075ea0f8bf0a1e28aa105f77929d26a))
* let the owner choose the tools a background worker starts with ([b2bdfd6](https://github.com/orwa-mahmoud/nightshift/commit/b2bdfd62d11788284aa5c797a1cde733e49bf722))
* run core 0.9.0 ([#495](https://github.com/orwa-mahmoud/nightshift/issues/495)) ([1b32d30](https://github.com/orwa-mahmoud/nightshift/commit/1b32d30eb4730caad5013e296463082bf1d10d0a))
* show the command that starts the app again once it has stopped ([d37a263](https://github.com/orwa-mahmoud/nightshift/commit/d37a263768770ddc1b6b02206b6ea41684660537))

## [0.67.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.66.0...v0.67.0) (2026-12-26)


### Features

* give every agent a short list of what Nightshift can do ([5a3847b](https://github.com/orwa-mahmoud/nightshift/commit/5a3847bd914827bc2d3368ad1212e47f3d5ec466))
* list each agent connection on its own and add the rest with a button ([1b49324](https://github.com/orwa-mahmoud/nightshift/commit/1b49324e07bed0c68ee018a3fb2c98964468b019))
* name a plan made from a review after what it follows ([585cf62](https://github.com/orwa-mahmoud/nightshift/commit/585cf6233cbc94620719fe114b455dda6cfb9dcc))
* run core 0.8.0 ([#486](https://github.com/orwa-mahmoud/nightshift/issues/486)) ([00c7227](https://github.com/orwa-mahmoud/nightshift/commit/00c72275ebbbc1d063bb5a363f97d417d468d637))
* say the limits of four features in the feature list ([46090e3](https://github.com/orwa-mahmoud/nightshift/commit/46090e3cb741bfa1c604f3c5184d70af832482db))
* tell how a review's plan is named in the feature list ([d70d1fe](https://github.com/orwa-mahmoud/nightshift/commit/d70d1fe47940e5015f402b4d2a90c2b3018584de))
* wake a Codex shift in the chat it is open in ([d4fc840](https://github.com/orwa-mahmoud/nightshift/commit/d4fc840dca710405d7e36079a8e049d3d3aa8a30))
* warn when a parked decision has no priority or default ([22d85ab](https://github.com/orwa-mahmoud/nightshift/commit/22d85abe09fecd194d595576edf2faa8aab3e87f))
* **worktrees:** delete a merged worktree whole and keep what must stay beside the shift ([41bde4f](https://github.com/orwa-mahmoud/nightshift/commit/41bde4f020a93c2dc8b252c7a2919eccb8bc4f00))


### Bug Fixes

* **core:** charge each item for its own work ([8ec6bdf](https://github.com/orwa-mahmoud/nightshift/commit/8ec6bdfd5d6b6ce8a983e251e242e9142f6c2184))
* keep the watchman through a plugin update ([8bca123](https://github.com/orwa-mahmoud/nightshift/commit/8bca12349734566b469bd74281ff51727b21b972))
* run Claude Code on the chosen key when the app starts from its desktop app ([d9b24c3](https://github.com/orwa-mahmoud/nightshift/commit/d9b24c3ef4fd9c49fa9e322389c746e5a0e5237f))
* say when a sandbox hides the core instead of calling it missing ([fe9cb42](https://github.com/orwa-mahmoud/nightshift/commit/fe9cb4208afbb745bd0de78e8eeeddee9727ad28))

## [0.66.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.65.0...v0.66.0) (2026-12-26)


### Features

* ask once at Start, in a big conversation, whether to start the shift in a fresh session ([944563a](https://github.com/orwa-mahmoud/nightshift/commit/944563a0ada6873af897da15d0d13fd23e41ebf6))
* ask where a rejected finished-shift decision goes ([e61aa09](https://github.com/orwa-mahmoud/nightshift/commit/e61aa092662a55e9b75dcf7ef7ebd7c4199aa1f7))
* drop the architecture diagram line from receipts ([987a2bf](https://github.com/orwa-mahmoud/nightshift/commit/987a2bf428fc738b5dd35af523b5cb43357fc06a))
* go on with a shift a teammate started ([577c8e0](https://github.com/orwa-mahmoud/nightshift/commit/577c8e0f8dffe2a5d55b954356a803747937a82f))
* leave no worktree behind that nobody needs ([08d5ba3](https://github.com/orwa-mahmoud/nightshift/commit/08d5ba3c8f5f2daa4afc56708fc0eef6cdd82132))
* let a profile hold only the sections a person picks ([bfa539f](https://github.com/orwa-mahmoud/nightshift/commit/bfa539f7062f25af6b107e3263e5939dd779dff2))
* measure the conversation Start runs in against a threshold the owner sets ([8f32a31](https://github.com/orwa-mahmoud/nightshift/commit/8f32a31ff29d0834694595812fef8201d4ac6fe8))
* offer a fresh session before start-shift moves a plan ([41c1e57](https://github.com/orwa-mahmoud/nightshift/commit/41c1e576342ba30271b7de3d329fe93fb3560460))
* offer a fresh session only for work the owner's answer can start ([b7e3ead](https://github.com/orwa-mahmoud/nightshift/commit/b7e3ead5ec7f8d675630c8ecb04569a9205eab40))
* offer a fresh session when Start runs in a big conversation ([#474](https://github.com/orwa-mahmoud/nightshift/issues/474)) ([896f2d1](https://github.com/orwa-mahmoud/nightshift/commit/896f2d1224767cbbdad0221cca90f7bd70f5abb2))
* offer a new chat when a worker in the background would stop at its first prompt ([2ce8846](https://github.com/orwa-mahmoud/nightshift/commit/2ce8846f4720ee267d51200ed3756653d7c1089c))
* run core 0.7.0 ([#480](https://github.com/orwa-mahmoud/nightshift/issues/480)) ([ee153e2](https://github.com/orwa-mahmoud/nightshift/commit/ee153e2258e1aa670506bc6f358620b0795b5db4))
* say on the morning page what the conversation held at Start ([2b70801](https://github.com/orwa-mahmoud/nightshift/commit/2b70801936d955e53c2df69898ac479a94aa1985))
* set how many failed tries move the coordinator with one rule ([8686935](https://github.com/orwa-mahmoud/nightshift/commit/8686935c1971636fd907db6f207cb2963cc1d6ea))
* show how much room a project's Nightshift folder takes ([a2f54ee](https://github.com/orwa-mahmoud/nightshift/commit/a2f54eeaa742092360e589bff67bc65d432de5f5))
* show what a shift may do before it starts ([5e76923](https://github.com/orwa-mahmoud/nightshift/commit/5e76923a6e0b15f68795f62c4dee536b8150c848))
* tell the person when a shift keeps dying the same way ([f9dd6c7](https://github.com/orwa-mahmoud/nightshift/commit/f9dd6c7a68e45e88ec9e296b2a903e7ce65e7bc3))
* write the history-index entry when a shift is filed ([a08483d](https://github.com/orwa-mahmoud/nightshift/commit/a08483d1b318affa692f08e57fd50fb8d78c674d))


### Bug Fixes

* keep a warning at Start from ending the turn before the shift starts ([e10b53c](https://github.com/orwa-mahmoud/nightshift/commit/e10b53c3dbe53b79a4d5986f0123533ea02362f2))

## [0.65.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.64.0...v0.65.0) (2026-12-25)


### Features

* keep what ran out of receipts unless you ask for it ([d033af0](https://github.com/orwa-mahmoud/nightshift/commit/d033af03ce862b227855f6442df6007c00b77df0))
* let a plan's Coordinator only direct its Builders ([ba8e59f](https://github.com/orwa-mahmoud/nightshift/commit/ba8e59f9bab6d15b59071573e3e32dc6b321fa79))
* run core 0.6.0 ([#471](https://github.com/orwa-mahmoud/nightshift/issues/471)) ([86b79fe](https://github.com/orwa-mahmoud/nightshift/commit/86b79fe3e851db8ddf76a57a8ef368499cd561d2))


### Bug Fixes

* hold a forbidden command to what runs, however git is called ([1e448c5](https://github.com/orwa-mahmoud/nightshift/commit/1e448c58144d39c0378f5a5643ea962751c4d614))
* install the core the agents look for when Node is translated on Apple silicon ([7a0b14f](https://github.com/orwa-mahmoud/nightshift/commit/7a0b14ffe33d707998f79b0e1fd00b9aaccd3cd7))
* keep a records folder that ns work-target makes out of Git ([7222448](https://github.com/orwa-mahmoud/nightshift/commit/7222448fde3bc23231cd28e66f183b837247054a))
* know a global install, a service and a compose file by how they are typed ([5d92113](https://github.com/orwa-mahmoud/nightshift/commit/5d92113db120ea4056fc877cd1f0f635797d8af5))
* name the core's install command by the plugin's own version ([442f440](https://github.com/orwa-mahmoud/nightshift/commit/442f440129030de36eaf2c8151a77e10a3379212))
* say when Git does not work in a project's repository ([75f36e0](https://github.com/orwa-mahmoud/nightshift/commit/75f36e0bef008f5a1c99cd6374a11506df4eb4fd))
* settle a tool install that works, so the shift can start again ([70e6198](https://github.com/orwa-mahmoud/nightshift/commit/70e6198867c8b5b72ae9de066432510710622305))

## [0.64.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.63.0...v0.64.0) (2026-12-24)


### Features

* call the folder of a project's records its storage location ([2487535](https://github.com/orwa-mahmoud/nightshift/commit/2487535bd53dae6a0a51df0a1ad0b9e170380654))
* choose what becomes of each open item and decision when a shift is archived ([1459df4](https://github.com/orwa-mahmoud/nightshift/commit/1459df47d2b6732bad31c3a0e60dc1a9489d6f6d))
* give an archived shift a folder for the drafts closed on it ([ee0069f](https://github.com/orwa-mahmoud/nightshift/commit/ee0069f42dc583b13191c45d0a6bc6e121d6f175))
* let the agent place what a migration cannot ([ea06778](https://github.com/orwa-mahmoud/nightshift/commit/ea067787d257cd68cca6130cba98eb8ba0a9f80e))
* name the changes a migration has waiting when a shift starts ([465b0a5](https://github.com/orwa-mahmoud/nightshift/commit/465b0a59b9349bd3f799fc33e48d78f17083fda3))
* run core 0.5.0 ([#465](https://github.com/orwa-mahmoud/nightshift/issues/465)) ([eca514f](https://github.com/orwa-mahmoud/nightshift/commit/eca514f0a4cf9c6cc6cb4e5299b854b93fabd784))


### Bug Fixes

* a new session says when the plugin's core is not installed ([f99fd1d](https://github.com/orwa-mahmoud/nightshift/commit/f99fd1de499bd797844ed2c5543e216382dc8d55))
* **core:** keep a shift's settings and findings with it until it is filed ([92655ed](https://github.com/orwa-mahmoud/nightshift/commit/92655ed4e418d01f1ea73c2351a606db6515da88))
* say what is left after every migration ([8d11e23](https://github.com/orwa-mahmoud/nightshift/commit/8d11e23281964ece407c56f474a0e81b1087b70f))

## [0.63.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.62.1...v0.63.0) (2026-12-23)


### Features

* add up what a whole project uses of the computer ([66e5d9d](https://github.com/orwa-mahmoud/nightshift/commit/66e5d9dba13c76a480c82f59fd42b29a83f34c43))
* change characters and skill libraries from the command line ([dd0476e](https://github.com/orwa-mahmoud/nightshift/commit/dd0476eb2a7902b7518d33a1f9d1864f3ac2dcee))
* **core:** put an agent started from the conversation on its item ([2b5f057](https://github.com/orwa-mahmoud/nightshift/commit/2b5f057695371e0c76f81e9ce5d20b0b1f2ca88b))
* give each decision in the list of a filed shift a file of its own ([3f79210](https://github.com/orwa-mahmoud/nightshift/commit/3f792102401d4487eac85895db2792a6e2c508e2))
* keep home paths and conversation ids out of shared records ([7d25be3](https://github.com/orwa-mahmoud/nightshift/commit/7d25be39b472fcdd656558e4c1bfb07e71a5b57c))
* keep the measured result of every rejected option ([dfe6995](https://github.com/orwa-mahmoud/nightshift/commit/dfe6995e452e233d9bcdfae0229113b1db622d69))
* let Setup ask where the records go on its one screen ([d085534](https://github.com/orwa-mahmoud/nightshift/commit/d0855340691029d04f0fe7ce9e4e93f73251cf6c))
* list and clean shared records that name a computer ([fbb730c](https://github.com/orwa-mahmoud/nightshift/commit/fbb730c926e4bf4f886b28eadf116eaa19b139b2))
* name the rules a history clean-up used and show them before a direct deletion ([4c6b0e1](https://github.com/orwa-mahmoud/nightshift/commit/4c6b0e1d0b52df976003206008481c8ef0c5b1c4))
* offer the one way a custom agent's tokens are read as a choice ([11f5241](https://github.com/orwa-mahmoud/nightshift/commit/11f5241c318a6c63cbf1269471ffccc699fae2c7))
* offer the raw data of filed shifts first in history cleanup ([c5a3740](https://github.com/orwa-mahmoud/nightshift/commit/c5a3740f4adf7507a74d5fdcb51f75a9cac7b8c4))
* record what a shift uses of the computer while it works ([7ff5258](https://github.com/orwa-mahmoud/nightshift/commit/7ff525831dc1d7395e29ed8dfa2b6ca36033a369))
* run a schedule now from a conversation ([090e6fd](https://github.com/orwa-mahmoud/nightshift/commit/090e6fda59855cdb64a7320e7685094aad94d891))
* run core 0.4.1 ([#457](https://github.com/orwa-mahmoud/nightshift/issues/457)) ([d999ef4](https://github.com/orwa-mahmoud/nightshift/commit/d999ef4f9e0abedb5afc7b9ec384d45233be5429))
* say what raw data a filing holds and offer folders left by interrupted starts ([4092c3b](https://github.com/orwa-mahmoud/nightshift/commit/4092c3bb6124b3cb01e3b7256a2a678f9f1e76a3))


### Bug Fixes

* a shift folder that holds no work is passed over ([a95c777](https://github.com/orwa-mahmoud/nightshift/commit/a95c777f96c6a9ca05f7109bd8465000410430a2))
* a start is bound only when it is armed, and logged with its real time ([cd6c620](https://github.com/orwa-mahmoud/nightshift/commit/cd6c620e0a7e4ba37a7a0842fb810b2c70bd0be1))
* bind the plan room to the conversation that opens it without a second command ([9441c3f](https://github.com/orwa-mahmoud/nightshift/commit/9441c3f045f964ef0602dd776c536f959170d2aa))
* bring a Codex shift back when its watchman started in the sandbox ([e64990f](https://github.com/orwa-mahmoud/nightshift/commit/e64990f90d7ad1c382cb6a50456730a8f7b5cf9e))
* clock a finished Cursor shift out as its session ends ([6d8e386](https://github.com/orwa-mahmoud/nightshift/commit/6d8e386fb86cef1dc33fa2b7c2a5bd601560fe02))
* describe the receipt template and the morning report in plain words ([3166f44](https://github.com/orwa-mahmoud/nightshift/commit/3166f446e0e6ac9670a6e28c96a428e09140dfb3))
* keep a new project's records out of Git until the person shares them ([68fcfb6](https://github.com/orwa-mahmoud/nightshift/commit/68fcfb6ff6ff995fb97d416b14b1f0d05f8a5283))
* keep a receipt's What ran to the commands that did something ([a47386e](https://github.com/orwa-mahmoud/nightshift/commit/a47386e4fa5e236908d5482b236c1e488852e193))
* keep the agent's orders off a ready shift's page ([9af362d](https://github.com/orwa-mahmoud/nightshift/commit/9af362d4bc9e71aecd02f9d253b6241736cda61f))
* keep the raw data of filed shifts out of both repositories ([9433acb](https://github.com/orwa-mahmoud/nightshift/commit/9433acbd22cb8026ab1bac4da5a24f77bbd59fdc))
* let an agent sign what any of its grants covers ([300cce2](https://github.com/orwa-mahmoud/nightshift/commit/300cce20753c80c4f96f9f7bc211b4bf6af008af))
* let the pages Nightshift draws merge without a conflict ([71fc0b6](https://github.com/orwa-mahmoud/nightshift/commit/71fc0b6a4952b130020a0845f1417bd40103cecc))
* name plans, shifts and records from titles in every script ([4ddb726](https://github.com/orwa-mahmoud/nightshift/commit/4ddb726ba1f3d93a0d99f2618351ab820da18312))
* name the catalog when Customize copies, hides or shows an entry ([9f4eea6](https://github.com/orwa-mahmoud/nightshift/commit/9f4eea6f3a64c62c3e88c6a359cd3c9fa8c65de7))
* open no plan room for a planning run nobody attends ([308594c](https://github.com/orwa-mahmoud/nightshift/commit/308594c3881a9f356093411bde4ac3da4c36d053))
* purge every shift of a project, and say what is left when a purge stops ([30495ce](https://github.com/orwa-mahmoud/nightshift/commit/30495cebb581481a131dd8036ceeaaaa18415f6f))
* read names in every script from the core on Windows ([8e79545](https://github.com/orwa-mahmoud/nightshift/commit/8e79545e09d60f2e12199095d47dff46c56a0e54))
* resume a Codex conversation in the folder it was started in ([61a8616](https://github.com/orwa-mahmoud/nightshift/commit/61a8616c8110127162ae77a4d0f0d77b7be51e8e))
* say what the ready shift Ship fast does to the other items ([8ea481b](https://github.com/orwa-mahmoud/nightshift/commit/8ea481b925623019eda43d7afc9ace6e67bd2e9c))
* say when a profile names a template its catalog does not hold ([df6f714](https://github.com/orwa-mahmoud/nightshift/commit/df6f714a005ecb8c4a2c11e1999280691732a355))
* say when a sandbox hides the watchman instead of calling it gone ([036f5fd](https://github.com/orwa-mahmoud/nightshift/commit/036f5fd99d85c7e1c8fc35bc64fd92fbc5f1dcff))
* Setup makes no shift folder of its own ([844dfe0](https://github.com/orwa-mahmoud/nightshift/commit/844dfe0eee6a79d35a645d35f3fedbdd89cf3c0b))
* Start says when the agent may not write the project's git folder ([b1f94b9](https://github.com/orwa-mahmoud/nightshift/commit/b1f94b9cc385465c988abc270c17e067d9574ae8))
* Start warns when Codex's sandbox holds the watchman ([9b41920](https://github.com/orwa-mahmoud/nightshift/commit/9b4192085b9ee25700b7736e88f3e979d7c2fd59))
* tell a Cursor conversation where Nightshift's skills are ([5d71cbf](https://github.com/orwa-mahmoud/nightshift/commit/5d71cbf1e7b9370222420b2e74d76b6d499b9306))
* tell an outage in two lines and wait longer between its tries ([894e3d8](https://github.com/orwa-mahmoud/nightshift/commit/894e3d8888a803d736202076d5ef527492cf8887))
* tell the first item ticked to write the architecture diagram ([7069061](https://github.com/orwa-mahmoud/nightshift/commit/7069061a9dfcccc6bc6a7b55bf77b7fee5a908c2))
* the plan room names its commands the way each agent takes them ([57af033](https://github.com/orwa-mahmoud/nightshift/commit/57af0333522d1bd2f28d25f59ec16bdfff0d43ad))

## [0.62.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.62.0...v0.62.1) (2026-12-22)


### Bug Fixes

* updating nightshift-agents in place installs the screens that fit it ([ba2f223](https://github.com/orwa-mahmoud/nightshift/commit/ba2f223a4041d18792fc148dd86a2fab1199ddea))

## [0.62.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.61.2...v0.62.0) (2026-12-21)


### Features

* add plan items, plan contracts and morning reports to the catalogs ([8f8d009](https://github.com/orwa-mahmoud/nightshift/commit/8f8d0092026f3141b59c77ed86fee014174de8b7))
* add profiles that pick from the catalogs ([c4c188e](https://github.com/orwa-mahmoud/nightshift/commit/c4c188efeb46775e27ca848dc57b34e6da5c9b4c))
* give every shift its own settings, starting from the project's ([a76e6a6](https://github.com/orwa-mahmoud/nightshift/commit/a76e6a659f624a54ed9b549001fb3a4051c92058))
* keep the plan's settings out of its contract and tell the agent the ones in force ([162ba58](https://github.com/orwa-mahmoud/nightshift/commit/162ba58383cd628b2ff78ff81a2f2f13d0697bc7))
* list every run of your schedules, and edit a schedule ([ac9838c](https://github.com/orwa-mahmoud/nightshift/commit/ac9838c4584caab5c6d5337ab9dbd2984d15b677))
* name a team's own folders for every catalog in the rules file ([30639a5](https://github.com/orwa-mahmoud/nightshift/commit/30639a5d313e8b753d1a3d1bab2a54b9e467a68a))
* run core 0.3.0 ([#442](https://github.com/orwa-mahmoud/nightshift/issues/442)) ([ebc8ca7](https://github.com/orwa-mahmoud/nightshift/commit/ebc8ca7fb56885f870b47a458f3318861b3202e3))
* ship a plain plan item, with no Verify and no Commit line ([e4892ca](https://github.com/orwa-mahmoud/nightshift/commit/e4892ca6f689f9962a34837d751ca0e2ccc88f8c))
* sign an agent in from the app ([fca80bc](https://github.com/orwa-mahmoud/nightshift/commit/fca80bca3a0a94edfbe48bdfad2c93e0b1aa5e16))
* start the installed app with npm start ([55f99d8](https://github.com/orwa-mahmoud/nightshift/commit/55f99d8f8ec6a19cdf44db0a39d370ecb2384ba7))


### Bug Fixes

* a finding that became a draft or a plan item leaves the open findings ([71e1a9f](https://github.com/orwa-mahmoud/nightshift/commit/71e1a9f04cb2b81efe3dfaaa3b592b750a456643))

## [0.61.2](https://github.com/orwa-mahmoud/nightshift/compare/v0.61.1...v0.61.2) (2026-12-20)


### Bug Fixes

* run core 0.2.2 ([#435](https://github.com/orwa-mahmoud/nightshift/issues/435)) ([f106889](https://github.com/orwa-mahmoud/nightshift/commit/f1068890af1d93634496e8ea48f294c765d7064b))

## [0.61.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.61.0...v0.61.1) (2026-12-20)


### Bug Fixes

* run core 0.2.1 ([#428](https://github.com/orwa-mahmoud/nightshift/issues/428)) ([ac72b34](https://github.com/orwa-mahmoud/nightshift/commit/ac72b34c9ab0c98d40cc2145f2597ce9bdb98703))

## [0.61.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.60.0...v0.61.0) (2026-12-20)


### Features

* automatically remove merged Builder worktrees after verification ([73e12c1](https://github.com/orwa-mahmoud/nightshift/commit/73e12c1bd6f29f84be44a3de87c918526735cb97))
* choose the Coordinator's agent at Start, and see who watches a shift ([4c04688](https://github.com/orwa-mahmoud/nightshift/commit/4c04688d2c5aacf91a48ba430698fc53118d6fa0))
* detect partial progress across shift and agent worktrees ([bed0357](https://github.com/orwa-mahmoud/nightshift/commit/bed03571ef1d50c5fe2e723b3dbb25d175a7ceeb))
* file a paused shift on request and settle unmatched records by choice ([8c77360](https://github.com/orwa-mahmoud/nightshift/commit/8c77360bd166c9ec1cdf1a5a734876a7136aff53))
* give each Builder an index and resources of its own ([43d5f94](https://github.com/orwa-mahmoud/nightshift/commit/43d5f94756eccd0c9798af22086d021f29ca7354))
* guide every skill by shift ([8bf1b8c](https://github.com/orwa-mahmoud/nightshift/commit/8bf1b8c724cae54010b38e3fa9342d63fe6ac512))
* keep every filed shift in the Archive and every completed item in its summary ([38a1232](https://github.com/orwa-mahmoud/nightshift/commit/38a12324a1ed42a4bc4a5372675ded38f354cfcf))
* keep one folder from planning through archive ([9a9105e](https://github.com/orwa-mahmoud/nightshift/commit/9a9105e7c5744cc9bef9a6933af2d3befcdf1848))
* let the agent name a shift's branch, or use a name checked before the start ([84e34f8](https://github.com/orwa-mahmoud/nightshift/commit/84e34f85a32690e2f539d6c53f2b7e27269870c1))
* let the owner extend an armed shift and change its rules ([2962043](https://github.com/orwa-mahmoud/nightshift/commit/2962043ce88d6750f91744a8871fb2a67a7b82f8))
* load character skills on demand during shifts ([72a4c2a](https://github.com/orwa-mahmoud/nightshift/commit/72a4c2ac6f676c107851b0d29216e29566961ae8))
* merge a Builder's reviewed work into each repository ([60c9956](https://github.com/orwa-mahmoud/nightshift/commit/60c99569bff20a8c13a28e4bbb49e8a769dcf03c))
* migrate a project's shifts to the shifts folder ([3a9a7a6](https://github.com/orwa-mahmoud/nightshift/commit/3a9a7a63ee159481046ce438c322e0352850c388))
* name a shift's branch from the owner's words or the plan ([e579dd3](https://github.com/orwa-mahmoud/nightshift/commit/e579dd3f35c8ad5e23ccdd7bec27d3ea0564b200))
* name shifts in every shipped language ([e7b980c](https://github.com/orwa-mahmoud/nightshift/commit/e7b980cf26355a02f31b6bf9b3e6f6185816f996))
* record how much of Claude's usage windows is left ([a975fc6](https://github.com/orwa-mahmoud/nightshift/commit/a975fc620f57a99d408a32d382a84c514709f1e9))
* review and judge the Builders' work where it is ([3731ccd](https://github.com/orwa-mahmoud/nightshift/commit/3731ccdc87ccbeb80bce993bad939be6d48fc884))
* run core 0.2.0 ([d98e85e](https://github.com/orwa-mahmoud/nightshift/commit/d98e85e224c4962e9a5eaff1cf3658af7650e81a))
* run core 0.2.0 ([#423](https://github.com/orwa-mahmoud/nightshift/issues/423)) ([4aec7d3](https://github.com/orwa-mahmoud/nightshift/commit/4aec7d3d26de6bb8fe7a922464813efee33dc5f8))
* schedule a shift by its command ([e66f7fc](https://github.com/orwa-mahmoud/nightshift/commit/e66f7fcf889723558e613b4d8f6ddfcfacd4c8ba))
* show a shift's branch, and write what each shift delivered ([a9ad9f6](https://github.com/orwa-mahmoud/nightshift/commit/a9ad9f628741736c09fa0d25eb6641a15a17cc27))
* start and select a shift by name ([71849a8](https://github.com/orwa-mahmoud/nightshift/commit/71849a8bb930f388f14c162c6654f491d0582e81))


### Bug Fixes

* keep prompts, keys and tokens out of the process list ([f26a808](https://github.com/orwa-mahmoud/nightshift/commit/f26a80846841eb3eb8b28cf5685cb50f4f53fd88))
* keep quotes and empty arguments on their way through ns.ps1 ([8467122](https://github.com/orwa-mahmoud/nightshift/commit/8467122ac4096715ea53924589c13819146e561b))
* sign a browser in to the app with a session of its own ([2c664a1](https://github.com/orwa-mahmoud/nightshift/commit/2c664a19abe88c477d4dc32f324bb766968c6ced))

## [0.60.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.59.0...v0.60.0) (2026-12-19)


### Features

* add network edge-case pack ([72e691e](https://github.com/orwa-mahmoud/nightshift/commit/72e691ef90f862901eba62587846ae2f328d7a11))
* add network edge-case pack ([#414](https://github.com/orwa-mahmoud/nightshift/issues/414)) ([d132655](https://github.com/orwa-mahmoud/nightshift/commit/d13265529a5c11b96e5ef83bb10fbce77393a236))

## [0.59.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.58.1...v0.59.0) (2026-12-18)


### Features

* download the app's screens in the core, never in the plugin ([f268da2](https://github.com/orwa-mahmoud/nightshift/commit/f268da284f8875bf11923d2eb0485d15c7480edb))
* install the core from the README's step, never by downloading ([e823bdc](https://github.com/orwa-mahmoud/nightshift/commit/e823bdca1da40f24cad62878f6ced296b97fc8ba))
* run a scheduled Codex shift inside the project unless full access is chosen ([eab1f86](https://github.com/orwa-mahmoud/nightshift/commit/eab1f8636283d9ebee6fc90fddd31600fa03837c))
* run core 0.1.0 ([68ed56a](https://github.com/orwa-mahmoud/nightshift/commit/68ed56a6a0c2bb28e9bebcf6f237e3660b60fbc1))
* show subagents that take an item over as the item's helpers ([5fe868a](https://github.com/orwa-mahmoud/nightshift/commit/5fe868a4ffe964e3b78ceb3a0736f351fd359a39))

## [0.58.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.58.0...v0.58.1) (2026-12-17)


### Bug Fixes

* leave out a catalog entry that cannot be read ([f5529e5](https://github.com/orwa-mahmoud/nightshift/commit/f5529e54121de4f021912c561885bb8528497102))
* leave out a catalog entry that cannot be read ([#386](https://github.com/orwa-mahmoud/nightshift/issues/386)) ([0dec5be](https://github.com/orwa-mahmoud/nightshift/commit/0dec5be498d7d91319a439fdb5a6bffdee5a6654))

## [0.58.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.57.0...v0.58.0) (2026-12-16)


### Features

* add a data-pipelines evidence kind ([773d35d](https://github.com/orwa-mahmoud/nightshift/commit/773d35d28b7fc6619943d0b7c80c24c26138c468))
* add a data-pipelines evidence kind ([#383](https://github.com/orwa-mahmoud/nightshift/issues/383)) ([afecf87](https://github.com/orwa-mahmoud/nightshift/commit/afecf879e5b77d76fd576e8f75334d03f0462247))


### Bug Fixes

* fail the draft check when the draft cannot be read ([b50ea25](https://github.com/orwa-mahmoud/nightshift/commit/b50ea2503faebcb95c0caa0130b59574dcd1e816))
* fail the draft check when the draft cannot be read ([#385](https://github.com/orwa-mahmoud/nightshift/issues/385)) ([22601bc](https://github.com/orwa-mahmoud/nightshift/commit/22601bc2ca18df1fe72f45fdefaa859d7488dda2))

## [0.57.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.56.0...v0.57.0) (2026-12-15)


### Features

* add a data-pipelines edge-case pack ([124a5fc](https://github.com/orwa-mahmoud/nightshift/commit/124a5fcc1b4546b6415b8636cfb4f53252616672))
* add a data-pipelines edge-case pack ([#381](https://github.com/orwa-mahmoud/nightshift/issues/381)) ([a965fa5](https://github.com/orwa-mahmoud/nightshift/commit/a965fa5fcb145e25f747b3c335ebb8f76337e2c5))

## [0.56.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.55.1...v0.56.0) (2026-12-14)


### Features

* add a numbers edge-case pack for rounding, money and limits ([0798157](https://github.com/orwa-mahmoud/nightshift/commit/07981578a386bb5236ef20e6ad23f5d8fd963d30))
* add a numbers edge-case pack for rounding, money and limits ([#379](https://github.com/orwa-mahmoud/nightshift/issues/379)) ([6e8b7d8](https://github.com/orwa-mahmoud/nightshift/commit/6e8b7d82ca64bc86b01082ba44e789f10d9c6a1b))

## [0.55.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.55.0...v0.55.1) (2026-12-14)


### Bug Fixes

* Preserve JUnit counts for spaced XML attributes ([d312b9f](https://github.com/orwa-mahmoud/nightshift/commit/d312b9ffbd137a74138cdf426d7845088899c72a))
* Preserve JUnit counts for spaced XML attributes ([#376](https://github.com/orwa-mahmoud/nightshift/issues/376)) ([42c655a](https://github.com/orwa-mahmoud/nightshift/commit/42c655ab35ffe8294cfba5d6f2ce398b7ba6bb19))
* Read JUnit attributes in order and keep multi-line tags whole ([cc10340](https://github.com/orwa-mahmoud/nightshift/commit/cc1034078b1040c8fc8a0bd9ee28562a0ff01f4d))

## [0.55.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.54.2...v0.55.0) (2026-12-11)


### Features

* draw database changes from the facts each item records ([6e6c7b5](https://github.com/orwa-mahmoud/nightshift/commit/6e6c7b54530815a95525c78627108b53b58d4c60))
* stand by instead of waiting out a distant usage limit ([9205653](https://github.com/orwa-mahmoud/nightshift/commit/920565346c7d546c501ce5c41e12e5dc3cc1b064))


### Bug Fixes

* count transcript growth only while the transcript keeps growing ([7ebf71a](https://github.com/orwa-mahmoud/nightshift/commit/7ebf71a1eb7f7e1361743f9fe42eb65c0f4b2a25))
* file each plan's record with the run it started ([cf1952e](https://github.com/orwa-mahmoud/nightshift/commit/cf1952e838ec6fc89c08a521ad4345c8c0b24d58))
* keep every parking-lot bullet when converting it to decisions ([5cce496](https://github.com/orwa-mahmoud/nightshift/commit/5cce49684cd9a5a406e5c9709a820e26ce1ebdcc))

## [0.54.2](https://github.com/orwa-mahmoud/nightshift/compare/v0.54.1...v0.54.2) (2026-12-09)


### Bug Fixes

* keep Windows hooks running for commands with absolute paths ([4a97d67](https://github.com/orwa-mahmoud/nightshift/commit/4a97d67e2d477e074d02e6b022bc8651482f9f67))
* keep Windows hooks running for commands with absolute paths ([#370](https://github.com/orwa-mahmoud/nightshift/issues/370)) ([dec63f9](https://github.com/orwa-mahmoud/nightshift/commit/dec63f9b7cd93d1ea999dd5efae962a5ba34321a))

## [0.54.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.54.0...v0.54.1) (2026-12-09)


### Bug Fixes

* count a coordinator's closing ticks in its model's timeline legend ([b67d436](https://github.com/orwa-mahmoud/nightshift/commit/b67d436601d25d9fdd10228348fb0a0846c24f14))
* total the receipts index from the exact seconds its timeline adds up ([6a50739](https://github.com/orwa-mahmoud/nightshift/commit/6a507399a29508b5f7db078fa4dfb4b7d099af03))

## [0.54.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.53.0...v0.54.0) (2026-12-09)


### Features

* draw an item's database changes in its receipt and the shift's in the index ([cedbbe2](https://github.com/orwa-mahmoud/nightshift/commit/cedbbe2eb82fb422dd13c5bbe27c7a1b09dd49eb))
* keep the architecture diagram on by default ([36f028f](https://github.com/orwa-mahmoud/nightshift/commit/36f028f31c0cacbf002226552413ea626ec12911))
* print one host's block with ns hosts &lt;host&gt; ([11711e1](https://github.com/orwa-mahmoud/nightshift/commit/11711e1b7fdeb93b204c49f5c12adf968a68fe8b))
* propose lint and test gates for JavaScript projects ([eec9d25](https://github.com/orwa-mahmoud/nightshift/commit/eec9d2599990491f9d213f6ef5747d47966bcb96))
* propose lint and test gates for JavaScript projects ([#362](https://github.com/orwa-mahmoud/nightshift/issues/362)) ([4901add](https://github.com/orwa-mahmoud/nightshift/commit/4901add94196a511415b594fa0e9e227c9f108e7))
* show decisions by item title and record watchman notices as information ([ebc37be](https://github.com/orwa-mahmoud/nightshift/commit/ebc37be89087fff699ce997a97ed341a163fc1a2))


### Bug Fixes

* book a helper's time and tokens on the item it works ([b650fac](https://github.com/orwa-mahmoud/nightshift/commit/b650fac5abf8f8564fc652b25f3066134dbe8dd4))
* fit every item name in the receipts timeline ([228f339](https://github.com/orwa-mahmoud/nightshift/commit/228f33925509691c7f7b4b3e1f51815f18fecd57))
* hold the clock-out while the shift session is still working ([770c09f](https://github.com/orwa-mahmoud/nightshift/commit/770c09f18332442b3cf426ed924f45a72145e0f7))
* propose and record Setup's work target through ns verbs ([6eaf933](https://github.com/orwa-mahmoud/nightshift/commit/6eaf9330dd8dc1aa66672e8b4ef8e3c337f90b1f)), closes [#364](https://github.com/orwa-mahmoud/nightshift/issues/364)
* read a file write after a command list as data, and older shipped patterns as current ([364c5f8](https://github.com/orwa-mahmoud/nightshift/commit/364c5f8929b8d0217e1acc8a9e386570593f0974))
* read a plan's name below an opening note ([acda7f0](https://github.com/orwa-mahmoud/nightshift/commit/acda7f00826e0c965799e3db69ab4d2235f77199))
* resume an ended helper in its own worktree ([255eca1](https://github.com/orwa-mahmoud/nightshift/commit/255eca1f04dcda4b96444cba0fc7c0c6c40800c6))
* take a refused start back inside the bind phase ([a79600c](https://github.com/orwa-mahmoud/nightshift/commit/a79600c63ba76ef7b113b34363ff4042a0cefa36))

## [0.53.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.52.0...v0.53.0) (2026-12-05)


### Features

* add any agent CLI as a custom helper with its own usage reader ([3db987d](https://github.com/orwa-mahmoud/nightshift/commit/3db987d44809ec5f7e2729c4e90712ed33dbfe1e))
* add dependency compatibility evidence kind ([83312a3](https://github.com/orwa-mahmoud/nightshift/commit/83312a377005dde88818430110c7b089c44475bb))
* add dependency compatibility evidence kind ([#358](https://github.com/orwa-mahmoud/nightshift/issues/358)) ([11788d3](https://github.com/orwa-mahmoud/nightshift/commit/11788d34c34b4fb8186b420e144e92d4f6f37ee6))
* carry a finished run's open decisions and snags forward ([1ac08da](https://github.com/orwa-mahmoud/nightshift/commit/1ac08dab6b05048bc52b4d8d633d18c22a4f35b7))
* colour each model's work on the receipts timeline ([f918e21](https://github.com/orwa-mahmoud/nightshift/commit/f918e21db7a672eadd8714e0f3553080fa6f48e5))
* list the hosts, versions and models available for workers ([7f44731](https://github.com/orwa-mahmoud/nightshift/commit/7f447310dca3094d62704e9697be2bbf4d36990f))
* move a stalled shift's coordinator to the next host in its fallback order ([c37e1d7](https://github.com/orwa-mahmoud/nightshift/commit/c37e1d7449515d3ab258112a1e9a90eb4701cdac))
* name the worker, reviewer and fallback order per item ([8667bb5](https://github.com/orwa-mahmoud/nightshift/commit/8667bb5db518ad6f73d1c70eee20a6d5e6fd5902))
* set default hosts, models and fallbacks for coordinators, helpers and reviewers ([169bc3a](https://github.com/orwa-mahmoud/nightshift/commit/169bc3a2ff4b6aa271c67b3f65b83a622957e0d6))
* show the model and effort each session ran with ([0763f3b](https://github.com/orwa-mahmoud/nightshift/commit/0763f3bd30310cb411529570e660f321b8b11211))
* start every worker with the model and effort it was given ([ad9bfaa](https://github.com/orwa-mahmoud/nightshift/commit/ad9bfaaf366ae3095f3da75f2ad25eac0110a146))
* turn on Remote Control for every session with ns remote-control ([edd597f](https://github.com/orwa-mahmoud/nightshift/commit/edd597fb1782ba0925a269f882b5f59091cead84))


### Bug Fixes

* bind a conversation to the next run once its last run has ended ([9effbe4](https://github.com/orwa-mahmoud/nightshift/commit/9effbe438b8d692b0377c0a5049e6f83fff28f4d))
* end a headless Cursor turn without waiting on its open stdin ([c420cee](https://github.com/orwa-mahmoud/nightshift/commit/c420ceee67253ce5ac26f58682351cb2bfada0d8))
* hand out again an item whose helper ended with no work ([4673112](https://github.com/orwa-mahmoud/nightshift/commit/4673112a59d871b04af3c52eabc3e55544f243d0))
* remove a finished run's folder when its inbox holds only the template ([eab3287](https://github.com/orwa-mahmoud/nightshift/commit/eab32875d788740cf9595b2463420ee23aa220ee))
* remove a finished run's merged helper worktrees ([71fd238](https://github.com/orwa-mahmoud/nightshift/commit/71fd23886c6f1ca906400edc8c62255692a6d984))
* retry a revival that meets the usage limit instead of standing down ([52e8f0e](https://github.com/orwa-mahmoud/nightshift/commit/52e8f0e36145adfce5cc064084e3e7b4cd5ff7e9))
* revive a Cursor shift headless when its launch options were not recorded ([26a9784](https://github.com/orwa-mahmoud/nightshift/commit/26a97846780de77f3e66d232a0a70997322677fe))
* revive a shift left idle after a usage limit ([8f71394](https://github.com/orwa-mahmoud/nightshift/commit/8f713948ea96e3d827e1fe357889038e956bc9c4))
* treat work that is already done as done, not as a failure ([508ea02](https://github.com/orwa-mahmoud/nightshift/commit/508ea02c5dc4d1e5b220f71dccf612f8ac79de8a))

## [0.52.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.51.0...v0.52.0) (2026-12-05)


### Features

* answer a parked decision with one command ([f6dff97](https://github.com/orwa-mahmoud/nightshift/commit/f6dff976a8157815baf982b230990a2dd4974562))
* give every run an overview page ([772374a](https://github.com/orwa-mahmoud/nightshift/commit/772374a11d23af079a5839e8400b650acb234283))
* keep each parked decision in its own file ([d3afc0c](https://github.com/orwa-mahmoud/nightshift/commit/d3afc0c510a4a5fbcdccbe89e1559156679ae0c5))
* link each receipt to the items around it ([9cc2900](https://github.com/orwa-mahmoud/nightshift/commit/9cc29001c98de8c5ac4b3cba0b21261bc4776961))
* list decisions in tables for each shift and the whole project ([b0f15ea](https://github.com/orwa-mahmoud/nightshift/commit/b0f15ea3ae4d4d9be93d033a5a89c7fb0a047480))
* move an item from one plan to another ([86855dd](https://github.com/orwa-mahmoud/nightshift/commit/86855ddfb08b559faf4193a0caec79fb73cb7ee7))
* open the history index with a table of shifts ([46231eb](https://github.com/orwa-mahmoud/nightshift/commit/46231ebe237ce5e40741f6cef8edc7d4688c3784))
* read and write a record's header ([5d8e869](https://github.com/orwa-mahmoud/nightshift/commit/5d8e86942224dbd1d1df57203a8b73df77daf560))
* read parked decisions from their own files ([310922f](https://github.com/orwa-mahmoud/nightshift/commit/310922f8f2caaf543f39c93cada9c48bef2a4bdc))


### Bug Fixes

* keep a Cursor model name that has spaces ([a0051ac](https://github.com/orwa-mahmoud/nightshift/commit/a0051acfe695f85c01c1f812110e2afbc86f13b9))
* keep a finished run's end record when another plan starts ([29c90da](https://github.com/orwa-mahmoud/nightshift/commit/29c90dadeb6006eaad3b58ffe3c58ea185ca3e7f))
* let a headless Cursor helper finish and close its run ([301a7bb](https://github.com/orwa-mahmoud/nightshift/commit/301a7bb095d882a8281f24a5fc09a506ad22a555))
* pass extra options to Antigravity before the prompt ([4e1429f](https://github.com/orwa-mahmoud/nightshift/commit/4e1429f9cf96d2392ed7f1a1986e283572715853))

## [0.51.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.50.0...v0.51.0) (2026-12-04)


### Features

* file a finished run's whole folder into the archive ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* send a paused run's open items back to staging ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* set up phone questions on Claude Code with one question ([b5e12d2](https://github.com/orwa-mahmoud/nightshift/commit/b5e12d2ea6c6aa8faa793cf495cfcd74c76f53e5))
* set up phone questions on Claude Code with one question ([#353](https://github.com/orwa-mahmoud/nightshift/issues/353)) ([a9691a6](https://github.com/orwa-mahmoud/nightshift/commit/a9691a6b7cbd9c5e6c5109dd655da0049ad0dba2))


### Bug Fixes

* bring old records up to date after a layout migration ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* end a helper's process when its run is stopped ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* end the morning page's span at the recorded end of the shift ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* file the evidence folders a receipt links to ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* head the receipts index with the local day the shift armed ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* index every filed stretch of a run ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* keep a Cursor chat on shift when its revival did nothing ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* keep a shift's helpers inside its own run folder ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* keep reminders off an item nobody has started ([c83f62c](https://github.com/orwa-mahmoud/nightshift/commit/c83f62c329816e89b698bbee6b75dc0bf1a661f6))
* keep the receipts index short and name who did the work ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* keep working on the last good rules when the rules file breaks ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* leave an unreadable lease unread ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* let the coordinator fix and retry a worker that will not start ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* let the model read shift state and write notes that mention it ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* read a guarded command in one pass ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* read the usage-limit reset Codex reports ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* rebuild a damaged shift lease when no other worker is alive ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* rebuild the usage and resumes of items worked without hooks ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* record the model and tokens of Cursor workers ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* record what history cleanup removed ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* refuse malformed settings files on native Windows as on POSIX ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* repair what Start can before refusing a shift ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* resolve the rules reader from a backslash path ([37b8641](https://github.com/orwa-mahmoud/nightshift/commit/37b8641d9f441ac349e90ec569558c45bbec7bee))
* resume the only run with open work and list only runs with open work ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* show when a running helper has finished its work ([89713fa](https://github.com/orwa-mahmoud/nightshift/commit/89713fa9955ce80a4eb777996be1fc9afd4c178f))
* start a fresh worker when a shift's conversation cannot be resumed ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))
* warn the owner as soon as a worker runs without the plugin's hooks ([8d6329a](https://github.com/orwa-mahmoud/nightshift/commit/8d6329a2b142c890ef9a7dae1fc14cda889dbab2))

## [0.50.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.49.1...v0.50.0) (2026-12-04)


### Features

* ask the owner by phone before parking a decision ([48e6fe2](https://github.com/orwa-mahmoud/nightshift/commit/48e6fe2f7766a1ec398c9d8b9cab436bae4471b4))

## [0.49.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.49.0...v0.49.1) (2026-12-03)


### Bug Fixes

* let other conversations work while a recovered shift waits to bind ([961798f](https://github.com/orwa-mahmoud/nightshift/commit/961798ff73b885680906aff867ab6bf0650a295b))

## [0.49.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.48.0...v0.49.0) (2026-12-02)


### Features

* give the Antigravity listing suggested prompts and a host-neutral description ([4cd86e7](https://github.com/orwa-mahmoud/nightshift/commit/4cd86e7d0f8ae981bba3877980656e35d7f44fe5))


### Bug Fixes

* keep the receipts index on the day the shift armed once its policy is filed ([4c92c91](https://github.com/orwa-mahmoud/nightshift/commit/4c92c91b774206bc2ffa7d7fa6c1d669e99d81e4))
* plot the receipts timeline in local date and time ([a184b79](https://github.com/orwa-mahmoud/nightshift/commit/a184b7970944b7de5a7e1a36122a52b2ba47c953))
* read the live worker's process from the lease on native Windows Start ([41536ff](https://github.com/orwa-mahmoud/nightshift/commit/41536ff042588924d7d0e359bf4ab0adce87f8f5))
* record a tick noticed late at the moment the transcript shows it ([b359972](https://github.com/orwa-mahmoud/nightshift/commit/b359972f26ad03f967a9a35e6f9a3d506e191932))
* tell the owner when a revived Codex worker ran without Nightshift's hooks ([25bbe8c](https://github.com/orwa-mahmoud/nightshift/commit/25bbe8c198ab86eb8fe44256e0c2dc375ed15085))

## [0.48.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.47.1...v0.48.0) (2026-12-02)


### Features

* let the owner choose what History cleanup keeps and drops ([a3f18c9](https://github.com/orwa-mahmoud/nightshift/commit/a3f18c9539f61ffeb9b4128e38c7f7d479fd3eaa))
* record each shift's working time and tokens in the history index ([4a1fd1c](https://github.com/orwa-mahmoud/nightshift/commit/4a1fd1c14464f5afa2c3a5c910a0b05cfdc0e102))
* tell the owner when a template they copied has changed in the plugin ([4b29180](https://github.com/orwa-mahmoud/nightshift/commit/4b29180af305ec2ce1b98c6160c65abfe7d70e2e))

## [0.47.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.47.0...v0.47.1) (2026-12-02)


### Bug Fixes

* keep a live worker's branch and the owner's plan edits through Start ([05de2d6](https://github.com/orwa-mahmoud/nightshift/commit/05de2d6d5ca15ecad848d2fa11d25927bf01eadd))
* keep the evidence ledger whole under concurrent writes, retries and bad storage ([32f5128](https://github.com/orwa-mahmoud/nightshift/commit/32f5128bb8184fe7ffa314f5f36ee672fc6c0113))
* refuse history retention while any run is armed ([f2d5ff4](https://github.com/orwa-mahmoud/nightshift/commit/f2d5ff4c9767cf92c737b17ab97f34ad58408a05))
* show an inbox message that arrives mid-read exactly once ([a24820e](https://github.com/orwa-mahmoud/nightshift/commit/a24820e416eacc932efca8a0175527d283a72505))
* start the selected run from a generated schedule ([d9b4c27](https://github.com/orwa-mahmoud/nightshift/commit/d9b4c27e79c2a3c41d6ee0b048a2a4ee7f7f49e3))
* verify the watchman behind a pid file before calling it live ([1ef01e7](https://github.com/orwa-mahmoud/nightshift/commit/1ef01e773b3981b5a09c76a4ad06cfeeadace29a))

## [0.47.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.46.0...v0.47.0) (2026-12-02)


### Features

* register Antigravity in the shared Nightshift plugin ([f58f14e](https://github.com/orwa-mahmoud/nightshift/commit/f58f14e45641a415a74c8cde0564b268e64de9ac))
* run full Nightshift shifts on Antigravity ([4d7f64a](https://github.com/orwa-mahmoud/nightshift/commit/4d7f64a16d37ef9698e95f08e99acac2a4b5469a))


### Bug Fixes

* apply archive retention to the selected root ([#330](https://github.com/orwa-mahmoud/nightshift/issues/330)) ([6b3d4ab](https://github.com/orwa-mahmoud/nightshift/commit/6b3d4ab2858bdad6f7003bc058f85676f1fdf82a))
* hold every host to the same hook and watchman rules ([d92af11](https://github.com/orwa-mahmoud/nightshift/commit/d92af119e0cf0951033434234e605a96f4c0746c))
* retain history under the selected archive root ([658d545](https://github.com/orwa-mahmoud/nightshift/commit/658d545d271cf7c93b6bc8fe6c6de1f2bbae310e))
* run the Claude Code hook dispatchers under any POSIX sh ([2786fe8](https://github.com/orwa-mahmoud/nightshift/commit/2786fe8fc34090fe682c0f965054a8f0085de2e1))
* wait for a usage reset before a finished shift's clock-out ([431ac31](https://github.com/orwa-mahmoud/nightshift/commit/431ac31334c865e5a9abc3da268892500ede6c2a))

## [0.46.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.45.0...v0.46.0) (2026-11-30)


### Features

* add localization evidence to the catalog ([323a250](https://github.com/orwa-mahmoud/nightshift/commit/323a2503c7af25ab3596958f9f04b51dcb7927dd)), closes [#219](https://github.com/orwa-mahmoud/nightshift/issues/219)
* add localization evidence to the catalog ([#299](https://github.com/orwa-mahmoud/nightshift/issues/299)) ([1104eb9](https://github.com/orwa-mahmoud/nightshift/commit/1104eb97780d8089c727abbcc9534a51d2399c6b))

## [0.45.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.44.2...v0.45.0) (2026-11-30)


### Features

* add a Swift Package Manager gate stack ([d89c294](https://github.com/orwa-mahmoud/nightshift/commit/d89c2945f28355d73288d4cf4233923fb0fff63a))
* add a Swift Package Manager gate stack ([#297](https://github.com/orwa-mahmoud/nightshift/issues/297)) ([b860cd8](https://github.com/orwa-mahmoud/nightshift/commit/b860cd872cfa912ab4a89612c0796168d96992e5))

## [0.44.2](https://github.com/orwa-mahmoud/nightshift/compare/v0.44.1...v0.44.2) (2026-11-29)


### Bug Fixes

* start a Windows run when Git has no user name ([c0ba450](https://github.com/orwa-mahmoud/nightshift/commit/c0ba4506c3e6fd56375eea84aed2dc00cf4a1cdf))

## [0.44.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.44.0...v0.44.1) (2026-11-29)


### Bug Fixes

* make helper startup exclusive and retryable ([#287](https://github.com/orwa-mahmoud/nightshift/issues/287)) ([e7029d7](https://github.com/orwa-mahmoud/nightshift/commit/e7029d7389043122bc00b66c48aa8e4d62090668))
* park a ticked item whose evidence cannot be checked ([bbeeca8](https://github.com/orwa-mahmoud/nightshift/commit/bbeeca861a882d096ffb0d071df4fe46e3938c6c))
* release the stop at a usage limit instead of blocking it ([5016ec3](https://github.com/orwa-mahmoud/nightshift/commit/5016ec3f3a4c106599ea87b8696ec8e9ac8f2b75))
* resolve the Stop skill's marker paths through ns path ([916c2da](https://github.com/orwa-mahmoud/nightshift/commit/916c2daef07edabc9b4f8d46b948fcfa6a652028))
* revive a shift left idle after a usage limit ([217dd07](https://github.com/orwa-mahmoud/nightshift/commit/217dd07932c6e2d344d3e700022cd1b8d0e84d5f))
* time the Windows worker start check from the CLI's launch ([38bdb64](https://github.com/orwa-mahmoud/nightshift/commit/38bdb640d8b58b8f6526eece0965017648fe37c1))

## [0.44.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.43.0...v0.44.0) (2026-11-29)


### Features

* condense project history into a summary and detail files ([0024e52](https://github.com/orwa-mahmoud/nightshift/commit/0024e52b81303d568ddc6ab93c26a9e5a282d7d9))
* delete condensed history records on the owner's approval ([4bd9f1c](https://github.com/orwa-mahmoud/nightshift/commit/4bd9f1c6e55e6c311ae128cd0e824c022d874cd8))
* fold new records into the condensed history ([78f0f37](https://github.com/orwa-mahmoud/nightshift/commit/78f0f37667b3b939537783f79455d4ae58934e1e))
* hand a shift item to a helper worker ([d78b0b6](https://github.com/orwa-mahmoud/nightshift/commit/d78b0b6ac2afba86f14b7ecfd4267b8a064a2c51))
* keep a helper's log and exit for its coordinator ([bb99b60](https://github.com/orwa-mahmoud/nightshift/commit/bb99b609aab7b68a1d9ccc4533ca1a9d3c1fb2d2))
* remind the worker of an item's order at its start ([4d5438f](https://github.com/orwa-mahmoud/nightshift/commit/4d5438feb708487715fddb8c7cdb104fbd655739))
* review a finished item with a separate helper ([a5ee6ea](https://github.com/orwa-mahmoud/nightshift/commit/a5ee6eac410b8b19e7c0212175f471b84926a895))
* show parallel work in receipts ([10a3379](https://github.com/orwa-mahmoud/nightshift/commit/10a337990b2f9fd341e2dc05ae476c77a151d289))
* start shift helpers on any installed host ([6482816](https://github.com/orwa-mahmoud/nightshift/commit/64828161cc4d7123f9a942e9cacb7f42de8b5875))
* stop a shift's helpers with the shift ([f49f06b](https://github.com/orwa-mahmoud/nightshift/commit/f49f06b035713c7f192d2831a9d1514dce9fe035))


### Bug Fixes

* check long shell commands in seconds, not minutes ([902dc48](https://github.com/orwa-mahmoud/nightshift/commit/902dc480d3e6261ad5320fb479cc420391d40456))
* discover named runs with open work when starting ([439a6a6](https://github.com/orwa-mahmoud/nightshift/commit/439a6a6bb8b55dbf6c8419d1d6b217df078510e6))
* keep the session ledger for receipts in run folders ([2a11827](https://github.com/orwa-mahmoud/nightshift/commit/2a11827a926dfc28e7cfd0355b574d48749e5b71))
* let a worktree run's worker open its run folder ([5a56cc5](https://github.com/orwa-mahmoud/nightshift/commit/5a56cc54f1ad2e87158aeb2cdb9eecea1c5dd39f))
* name the settings a background worker actually reads ([945dbac](https://github.com/orwa-mahmoud/nightshift/commit/945dbacd0de263f1e7f7f5a035004cb196a7b0d3))
* read a disposition that starts on a wrapped line ([663ab5c](https://github.com/orwa-mahmoud/nightshift/commit/663ab5c066c3aa4bfc9d7c13ad5b8b2f37483f8e))
* release a blocked headless worker and hold its revival ([4f63d28](https://github.com/orwa-mahmoud/nightshift/commit/4f63d28da854f46691daadcd4c1b146a88ca3653))
* stop the watchman as soon as the shift ends ([c5f0961](https://github.com/orwa-mahmoud/nightshift/commit/c5f096174513cb8c7aa837cc1ff2f5a724a9e528))
* warn when Claude Code ignores the project's permission grants ([8a80787](https://github.com/orwa-mahmoud/nightshift/commit/8a80787c607684a11d494fcdfb689af056fd94aa))


### Performance Improvements

* find a rule with one match instead of a row-by-row walk ([3f891a5](https://github.com/orwa-mahmoud/nightshift/commit/3f891a5be531f8877ac69f4f681c3c18ba41bc99))

## [0.43.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.42.0...v0.43.0) (2026-11-28)


### Features

* apply a member's own settings file over the shared rules ([016cf64](https://github.com/orwa-mahmoud/nightshift/commit/016cf6436b3755032ed2ff593c5cbf12506b678f))
* record punch-list changes instead of refusing the stop ([5ef4590](https://github.com/orwa-mahmoud/nightshift/commit/5ef4590e4b84912b26f7673161408e5ccfa7b608))
* share project planning and shift history through git ([a80bea1](https://github.com/orwa-mahmoud/nightshift/commit/a80bea184173d78c360e123a720a23af94c39871))


### Bug Fixes

* accept every shift policy the schema allows on Windows ([4a086d5](https://github.com/orwa-mahmoud/nightshift/commit/4a086d58591e6100187ca2873209f3a037ed9cea))
* check every run when Doctor names none ([e1fe70a](https://github.com/orwa-mahmoud/nightshift/commit/e1fe70a8e48bbbce8971753243bfb496d1ee8726))
* draw a new shift id on Windows whatever the archive holds ([6bb10fd](https://github.com/orwa-mahmoud/nightshift/commit/6bb10fd568b26efad11b0292a9725360b88b25a5))
* give a run to its leased host before its worker records a session ([0c66bc9](https://github.com/orwa-mahmoud/nightshift/commit/0c66bc97f079038d9cf6e0a2496d5017e02cb6a9))
* hand the lease back when a revived worker exits ([1b53a77](https://github.com/orwa-mahmoud/nightshift/commit/1b53a775b82f11ee1b6680cdc064f4e444e67f8d))
* keep the watchman quiet when the workspace folder is removed mid-write ([8590ba2](https://github.com/orwa-mahmoud/nightshift/commit/8590ba229c61aad4c773292b36366821bf5ad040))
* let a background run's worker reach its shift from its worktree ([f0d77a8](https://github.com/orwa-mahmoud/nightshift/commit/f0d77a86509657c6fe673d30deaf6debca5e7e3d))
* name the real reason when the rules file cannot be read ([b7badb2](https://github.com/orwa-mahmoud/nightshift/commit/b7badb26343d6808793c7a6900259452e381e4bd))
* open the plan room on Windows when no run is chosen ([19bf52c](https://github.com/orwa-mahmoud/nightshift/commit/19bf52c7302fe3b3058fd550c8b859aa28c8db59))
* refuse a malformed evidence record the same way on Windows ([176efb5](https://github.com/orwa-mahmoud/nightshift/commit/176efb56efad0c87cee2dbc2939f2c7dd24a50be))
* report a background worker that exits at once ([e64978b](https://github.com/orwa-mahmoud/nightshift/commit/e64978b357da6683a5923cd6cf0472d116c4a1cb))
* report a composed policy's deadline when Start runs on Windows ([88df95b](https://github.com/orwa-mahmoud/nightshift/commit/88df95ba98612191f83b5000076a01d8eca42146))
* resume a stopped run on its own worktree and branch ([81fe960](https://github.com/orwa-mahmoud/nightshift/commit/81fe960ab133a3797bc0b9c7513f63f35efe6d71))
* resume a stopped shift with the policy it was composed with ([8c609d4](https://github.com/orwa-mahmoud/nightshift/commit/8c609d4fe4fd08eff1e881a627593617870f38a5))
* tell a working shift about a stop-work order at its next tool call ([86cb60e](https://github.com/orwa-mahmoud/nightshift/commit/86cb60ea33805af754cf0adf83cadb948b2a16ee))


### Performance Improvements

* index the layout table once per migrate plan ([9a23d7e](https://github.com/orwa-mahmoud/nightshift/commit/9a23d7e0f5142c8b52b7fb5c45408d19e2ab8645))
* load the rules once per hook call ([cbd909d](https://github.com/orwa-mahmoud/nightshift/commit/cbd909d5bc8b5a83d54bb4607106a07494a04e26))
* read every rules fact in one awk pass ([c28223e](https://github.com/orwa-mahmoud/nightshift/commit/c28223e9f436b280c085f49fbb964acbb4ef3f69))

## [0.42.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.41.0...v0.42.0) (2026-11-27)


### Features

* send a question or an answer to a named shift running in the background or in another conversation ([4493b16](https://github.com/orwa-mahmoud/nightshift/commit/4493b16e1482058160947b77a57f3ed712632331))
* start a named plan as its own run ([dcb1527](https://github.com/orwa-mahmoud/nightshift/commit/dcb15275f38106e3acb0cc7dd8137d474906d594))
* status, stop and archive a named run ([f8926ac](https://github.com/orwa-mahmoud/nightshift/commit/f8926ac3d26f95d3e4bf97a54db6f7611cc6df79))


### Bug Fixes

* write the Windows pulse notice as UTF-8 ([940fce8](https://github.com/orwa-mahmoud/nightshift/commit/940fce883eaa5954d4d3e4f90b791b41b146c079))

## [0.41.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.40.1...v0.41.0) (2026-11-26)


### Features

* add a Ruby gate stack ([#270](https://github.com/orwa-mahmoud/nightshift/issues/270)) ([fb68a4a](https://github.com/orwa-mahmoud/nightshift/commit/fb68a4ad53d6df8364ae7ef48e769ba55b001e19))
* add Ruby gate stack to the gates catalog ([12ef85e](https://github.com/orwa-mahmoud/nightshift/commit/12ef85e19185a49b9a0d043885768b2c6ef2b7fa))
* add Ruby gate stack to the gates catalog ([#273](https://github.com/orwa-mahmoud/nightshift/issues/273)) ([f0da4f0](https://github.com/orwa-mahmoud/nightshift/commit/f0da4f000d675b59747cee1c5dd664f2a2ae1d05))
* include accessibility evidence in the next release ([#269](https://github.com/orwa-mahmoud/nightshift/issues/269)) ([ff6a7c3](https://github.com/orwa-mahmoud/nightshift/commit/ff6a7c344ae2972ab8c01b93b962b3d5fe9c7909))
* include Ruby in the shipped gate stack index ([1f7b3d2](https://github.com/orwa-mahmoud/nightshift/commit/1f7b3d2f30a912005c658e076f6e2511c419f491))

## [0.40.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.40.0...v0.40.1) (2026-11-26)


### Bug Fixes

* account for sessions when items reopen ([24cf74b](https://github.com/orwa-mahmoud/nightshift/commit/24cf74bfdc307e28d576142a885c15c6be1d355f))
* resume Codex when exhausted quota windows reset ([c78351a](https://github.com/orwa-mahmoud/nightshift/commit/c78351a5586751813d708f3c27015c69761e91ef))

## [0.40.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.39.1...v0.40.0) (2026-11-22)


### Features

* add baselineGates to record red gates before a shift arms ([dbd380d](https://github.com/orwa-mahmoud/nightshift/commit/dbd380de003e5f5f0651a4c68f5a4c6abefef008)), closes [#259](https://github.com/orwa-mahmoud/nightshift/issues/259)
* warn at Start when the work target has uncommitted changes ([a26c909](https://github.com/orwa-mahmoud/nightshift/commit/a26c9094c99eb6f603e7923fd33c2e4ee7c9ab89)), closes [#260](https://github.com/orwa-mahmoud/nightshift/issues/260)


### Bug Fixes

* record a failed notifyCommand in the shift log ([bc98370](https://github.com/orwa-mahmoud/nightshift/commit/bc98370cfbf578863d014d7190feb9bfae144668)), closes [#258](https://github.com/orwa-mahmoud/nightshift/issues/258)

## [0.39.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.39.0...v0.39.1) (2026-11-22)


### Bug Fixes

* name a missing site and a missing repository in Start preflight ([9c364fc](https://github.com/orwa-mahmoud/nightshift/commit/9c364fca942d312e59f92327f180757efcaf716a))
* recognize Codex desktop sessions as the codex host ([4abdb6f](https://github.com/orwa-mahmoud/nightshift/commit/4abdb6faf4a0614a9573566ed9ae352e552d28d1))

## [0.39.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.38.0...v0.39.0) (2026-11-22)


### Features

* add Not verified and Check it yourself to the item receipt ([44db1a2](https://github.com/orwa-mahmoud/nightshift/commit/44db1a224f6a3283e18dfdc280365a067fceb8f0))
* draw token figures in a receipt only where one exists ([6ae678b](https://github.com/orwa-mahmoud/nightshift/commit/6ae678ba8f9faea7f5279fc62432f5440831722c))
* record parked decisions and snags against the item being worked ([02b7946](https://github.com/orwa-mahmoud/nightshift/commit/02b7946a137ec8ab30035a2017f0d42035dc42c8))
* show what troubled each item on the morning page and rank the review by it ([57548e7](https://github.com/orwa-mahmoud/nightshift/commit/57548e7cac778bbcd2470c3bf1de22afe142ca53))


### Bug Fixes

* count overlapping pauses once in working time ([7b9e500](https://github.com/orwa-mahmoud/nightshift/commit/7b9e5006c617945b32b28be626752b648cdb598c))
* end a pause when work resumes, not at the next tick ([25e92df](https://github.com/orwa-mahmoud/nightshift/commit/25e92df2846bc4f0c07e62ea175bb48066ceac42))
* refuse an empty hook payload during a shift on every runtime ([0080d95](https://github.com/orwa-mahmoud/nightshift/commit/0080d955890f86afc367447fd1a5a5a66f6ccab4))
* report a failed usage hand-over or evidence check instead of dropping it ([f94785e](https://github.com/orwa-mahmoud/nightshift/commit/f94785ef07dc894104bb2849d2bd9156bf77a4a9))
* skip the Claude watchman's log line when the workspace folder is gone ([c192057](https://github.com/orwa-mahmoud/nightshift/commit/c192057c4dd48545279c4dd1f438a0b01ffac1d0))
* word hardhat denials the same on every runtime ([c1cf8ce](https://github.com/orwa-mahmoud/nightshift/commit/c1cf8cef704f273d2ed4e93bc95106ddfdc8f9af))

## [0.38.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.37.2...v0.38.0) (2026-11-20)


### Features

* hold a shift to the owner's instructions ([59b41cf](https://github.com/orwa-mahmoud/nightshift/commit/59b41cf2a571135fe121387555023b3fb409114f))
* keep the plugin's data files in their own config folder ([e1de57c](https://github.com/orwa-mahmoud/nightshift/commit/e1de57c86879a76e717812535570004b49a88c80))

## [0.37.2](https://github.com/orwa-mahmoud/nightshift/compare/v0.37.1...v0.37.2) (2026-11-19)


### Bug Fixes

* record the saved verification profile and tooling policy at Start ([aa665cf](https://github.com/orwa-mahmoud/nightshift/commit/aa665cf2b5c60380ffc04d7cd8e7ff30a729d96c))
* refuse an unreadable hook payload with the true reason on every runtime ([1d3f711](https://github.com/orwa-mahmoud/nightshift/commit/1d3f7119cbd0c6e09ee91c61c41ee648d52917e8))

## [0.37.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.37.0...v0.37.1) (2026-11-19)


### Bug Fixes

* capture UI evidence at the viewport and 1x scale ([94fe7cf](https://github.com/orwa-mahmoud/nightshift/commit/94fe7cf8e2a11643fca7a496f151dcf9ab2cb8c0))

## [0.37.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.36.0...v0.37.0) (2026-11-18)


### Features

* add a changelog tag drift shift that reconciles notes with the last tag ([4c1fdb5](https://github.com/orwa-mahmoud/nightshift/commit/4c1fdb5faa1acb03a17849979b112a5715b5ec1e)), closes [#21](https://github.com/orwa-mahmoud/nightshift/issues/21)
* add a changelog tag drift shift that reconciles notes with the last tag ([#236](https://github.com/orwa-mahmoud/nightshift/issues/236)) ([5b4dc4f](https://github.com/orwa-mahmoud/nightshift/commit/5b4dc4fd071d092549339c55d4919e6f11d9e2a7))

## [0.36.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.35.0...v0.36.0) (2026-11-16)


### Features

* add a license header shift that restores a project's own file h… ([#234](https://github.com/orwa-mahmoud/nightshift/issues/234)) ([9635195](https://github.com/orwa-mahmoud/nightshift/commit/96351951cc8e88647c28643c5ed883353a18396b))
* add a license header shift that restores a project's own file header ([56849d5](https://github.com/orwa-mahmoud/nightshift/commit/56849d54e05ac3b2265bbd2b897221195a818fe5)), closes [#21](https://github.com/orwa-mahmoud/nightshift/issues/21)

## [0.35.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.34.0...v0.35.0) (2026-11-16)


### Features

* add a time edge-case pack for dates, zones and scheduling ([#232](https://github.com/orwa-mahmoud/nightshift/issues/232)) ([7967722](https://github.com/orwa-mahmoud/nightshift/commit/796772223fc10e1a8437ffa21dbfe449f9ae316d))

## [0.34.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.33.2...v0.34.0) (2026-11-14)


### Features

* keep named plans ready for separate shifts ([d92f881](https://github.com/orwa-mahmoud/nightshift/commit/d92f8818e3cc61622bf195eff95a0983744835c9))

## [0.33.2](https://github.com/orwa-mahmoud/nightshift/compare/v0.33.1...v0.33.2) (2026-11-09)


### Bug Fixes

* check names and ids in ASCII on every runtime and locale ([2482457](https://github.com/orwa-mahmoud/nightshift/commit/2482457bbcb4e189027fe1903ef988b137abe473))

## [0.33.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.33.0...v0.33.1) (2026-11-09)


### Bug Fixes

* keep evidence examples inert and catalog lookups contained ([884b29a](https://github.com/orwa-mahmoud/nightshift/commit/884b29ace13e3686f06f650fd1941d640cdfc176))

## [0.33.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.32.0...v0.33.0) (2026-11-09)


### Features

* check reports, drafts and work orders by what they say, not their headings ([2cce4af](https://github.com/orwa-mahmoud/nightshift/commit/2cce4afb3afd8f3b10bf40b8ea12354ff0e19816))
* let catalog entries take any shape and check only what Nightshift reads ([f409f7b](https://github.com/orwa-mahmoud/nightshift/commit/f409f7b71e55750f6aa0ff76e7f5a88ae86aba32))
* read receipt outputs under any heading and show declared paths that name nothing ([28472ec](https://github.com/orwa-mahmoud/nightshift/commit/28472ec8a4250074d82c6dcd0de61d6bb898de89))


### Bug Fixes

* accept any valid JSON evidence and hold the tick on files, not on a heading ([95764a7](https://github.com/orwa-mahmoud/nightshift/commit/95764a7ea35484453a135645faccfd9483ead3d7))
* ask the owner for the shift's hours and never choose them ([d436823](https://github.com/orwa-mahmoud/nightshift/commit/d4368233c3600a609ca5e7aefd5e688cbede4ac4))
* keep owner settings when applying a profile, and name a rules file that cannot load ([3148917](https://github.com/orwa-mahmoud/nightshift/commit/31489171198519b2a3ea645811271931939f949c))
* state in each skill description what the skill does and promises ([ed1e9f2](https://github.com/orwa-mahmoud/nightshift/commit/ed1e9f21aee8ca9d919e9d7fb6721d119185e4a9))
* write the Archive summary from archive.templatePath when the owner sets one ([5b8cd82](https://github.com/orwa-mahmoud/nightshift/commit/5b8cd82910573743f1c1789b1c0e8b44d219de51))

## [0.32.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.31.0...v0.32.0) (2026-11-08)


### Features

* add a customize skill that offers every setting in one place ([8b82de7](https://github.com/orwa-mahmoud/nightshift/commit/8b82de71b53140ef27165979b9567b9762a3d64d))
* give every catalog one model and one owner folder ([18d06ff](https://github.com/orwa-mahmoud/nightshift/commit/18d06ffbaa536a0afa265ee354fb5fc2233497e5))
* set up a project in at most four questions ([9d19343](https://github.com/orwa-mahmoud/nightshift/commit/9d193433369704a53a26eb4aa20b2e98717dc933))
* ship defaults that never block a shift ([e42a97b](https://github.com/orwa-mahmoud/nightshift/commit/e42a97b5e8174120817c1f067ec839325eedab93))
* start a shift from one sentence ([99e492a](https://github.com/orwa-mahmoud/nightshift/commit/99e492aaf2340e9779299a8e53a33f3940faa006))


### Bug Fixes

* find evidence kinds in configured folders without python3 ([1ff4b6d](https://github.com/orwa-mahmoud/nightshift/commit/1ff4b6d5fa030102a77b9ff4cee9363ef30a8e0d))
* read configured catalog folders without python3 ([7722211](https://github.com/orwa-mahmoud/nightshift/commit/7722211d2b4ecb57c4f29ce364c0ac1d49c4f866))

## [0.31.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.30.3...v0.31.0) (2026-11-08)


### Features

* keep edge cases as packs the owner can extend ([218e38a](https://github.com/orwa-mahmoud/nightshift/commit/218e38a5beb632ec44320e43ca6a33a033792a51))
* keep quality gates as one file per stack the owner can extend ([dfdfd06](https://github.com/orwa-mahmoud/nightshift/commit/dfdfd064a6ede58a25d857e8bd76f3c63f40cd13))
* let the owner add and customise evidence kinds ([6ec3ad7](https://github.com/orwa-mahmoud/nightshift/commit/6ec3ad7895bf50dc43e8bf9f89d9a827cc76a997))
* let the owner decide whether evidence blocks a tick ([6d91eff](https://github.com/orwa-mahmoud/nightshift/commit/6d91effadbcbd961d62c0afc5445214b49ceb347))
* split the evidence catalog into one file per kind ([d92b7e9](https://github.com/orwa-mahmoud/nightshift/commit/d92b7e9717836e9c5d59a8898e9009e40571165a))

## [0.30.3](https://github.com/orwa-mahmoud/nightshift/compare/v0.30.2...v0.30.3) (2026-11-07)


### Bug Fixes

* clock out a finished Cursor shift without a stop hook ([db33434](https://github.com/orwa-mahmoud/nightshift/commit/db33434e93c1d4b91944e9c90c10dcf72fe18b86))
* record the Cursor worker's real launch options ([1f5b2d3](https://github.com/orwa-mahmoud/nightshift/commit/1f5b2d3f6d1caf286d183623b905f3ffdf2f4c81))
* revive a worker that is alive but idle ([039df24](https://github.com/orwa-mahmoud/nightshift/commit/039df2493857d221bbb6a7855231e31e544f7c24))
* stop a running watchman whatever its pid file records ([ff1f33d](https://github.com/orwa-mahmoud/nightshift/commit/ff1f33da3ac2fba484bf95dfede6d774070eff5b))

## [0.30.2](https://github.com/orwa-mahmoud/nightshift/compare/v0.30.1...v0.30.2) (2026-11-07)


### Bug Fixes

* keep the watchman working when the host replaces its plugin install ([c7f8f76](https://github.com/orwa-mahmoud/nightshift/commit/c7f8f76a885e23e9a5b156bd55b5c4b6a72ed1e1))
* revive Cursor workers with the shift's model and permissions ([8b1099d](https://github.com/orwa-mahmoud/nightshift/commit/8b1099de621a9806edb431e90f41bca734c25f72))
* stop offering a duplicate Cursor hooks file and warn when one exists ([d57b6fd](https://github.com/orwa-mahmoud/nightshift/commit/d57b6fda5c1e5d8145a08cb23e3475917c3be823))
* stop retrying an unrecoverable Cursor revival and name the working fix ([49cf8d9](https://github.com/orwa-mahmoud/nightshift/commit/49cf8d9882e76576672b086b1e724ce53973987e))

## [0.30.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.30.0...v0.30.1) (2026-11-05)


### Bug Fixes

* answer only the host that installed each plugin copy ([84048c4](https://github.com/orwa-mahmoud/nightshift/commit/84048c477870ad02dd83eb5cc492ad45baf8da76))
* block only host-changing commands in the elevation guard ([56118d1](https://github.com/orwa-mahmoud/nightshift/commit/56118d1273d382fb3c68296a0cc67a14cb0d16e7))
* keep the rest of the shift block when writing remembered defaults ([4ce2de6](https://github.com/orwa-mahmoud/nightshift/commit/4ce2de6cf382073d9cdd99a63e55ba71d323bbd4))
* stand the watchman down only when the owner ends the session ([759e554](https://github.com/orwa-mahmoud/nightshift/commit/759e55476dc4dacaafc4f06962926333b3b5823f))

## [0.30.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.29.2...v0.30.0) (2026-10-29)


### Features

* add an evidence catalog and an optional Evidence line for items ([6f57acc](https://github.com/orwa-mahmoud/nightshift/commit/6f57acc2eabd9da2464cefc17557832393f3b652))
* add item and shift file maps to receipts ([86e0dde](https://github.com/orwa-mahmoud/nightshift/commit/86e0ddef915d9bfc4cfa0f395c438eadae9a9460))
* add shift-wide evidence settings for receipts ([bd4ab0f](https://github.com/orwa-mahmoud/nightshift/commit/bd4ab0f7fb147ce61a654a277f5c1185dfba2ec9))
* carry item evidence in receipts and file it with them ([5af0dd5](https://github.com/orwa-mahmoud/nightshift/commit/5af0dd5a4bf3d9e8ae5c8dabc1d56b788895d3bb))
* keep a shift architecture diagram current at every tick ([a203c28](https://github.com/orwa-mahmoud/nightshift/commit/a203c28a29f01915acad9a68626334463319ea3f))
* offer a pre-mortem and an ordering check when planning ([8cf10ca](https://github.com/orwa-mahmoud/nightshift/commit/8cf10ca402283973ac2635a692c6257bd27c56fe))
* offer an edge-case pass from a catalog when planning ([ab0f67e](https://github.com/orwa-mahmoud/nightshift/commit/ab0f67ec8f4604654454ddd975e7a7d6c6d570f0))

## [0.29.2](https://github.com/orwa-mahmoud/nightshift/compare/v0.29.1...v0.29.2) (2026-10-29)


### Bug Fixes

* attribute Cursor usage to the agent turn that spent it ([dedc4a9](https://github.com/orwa-mahmoud/nightshift/commit/dedc4a93ecf1ce69ac0fbde77f64a4bebc302ae8))
* claim the site and lease locks with an exclusive create ([ddf721a](https://github.com/orwa-mahmoud/nightshift/commit/ddf721a472c610bf69e2558b708e98cb706e28ef))
* hold a Cursor revival when the session returns during the mint ([2df5a25](https://github.com/orwa-mahmoud/nightshift/commit/2df5a254663f593892d2406bd84f6b2cec1d11d2))
* record a Cursor worker only when a revival launches it ([a99d1af](https://github.com/orwa-mahmoud/nightshift/commit/a99d1aff64a3af163acbf5d440c90645977357a9))
* relaunch a headless Cursor worker that exits with open boxes ([ba7f300](https://github.com/orwa-mahmoud/nightshift/commit/ba7f300d34cd77f7930b3933f6e7b18450b1738f))
* write pulse marks under the site lock ([8b87ce9](https://github.com/orwa-mahmoud/nightshift/commit/8b87ce98dabcf15ff7bc590267496251d57e6cb5))

## [0.29.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.29.0...v0.29.1) (2026-10-22)


### Bug Fixes

* keep the plugin's skills out of standalone skill installs ([1fd6e17](https://github.com/orwa-mahmoud/nightshift/commit/1fd6e177822ad254058e8749a98a303f6a5ca72d))
* skill descriptions that strict YAML parsers read ([adeabc5](https://github.com/orwa-mahmoud/nightshift/commit/adeabc590de2df31ffd7dfbdc3c685eafe49f766))

## [0.29.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.28.0...v0.29.0) (2026-10-22)


### Features

* a plan room that reminds instead of fencing ([670b701](https://github.com/orwa-mahmoud/nightshift/commit/670b7017b47b073f7d92d22886befbb6b4e3c61b))
* run shifts in their own worktree ([03b13a8](https://github.com/orwa-mahmoud/nightshift/commit/03b13a84b298c85d5230be302dabce64cb8792c0))


### Bug Fixes

* anchor the receipts run/ ignore to the live folder ([e43cacc](https://github.com/orwa-mahmoud/nightshift/commit/e43cacc1b61614786d2ed31cad98339f1fed6744))
* one complete duplicate rule for the snag log ([79032b0](https://github.com/orwa-mahmoud/nightshift/commit/79032b069aa485bfca229b35a332a574badc15de))
* one Nightshift copy per session, and a truthful morning page ([88980ed](https://github.com/orwa-mahmoud/nightshift/commit/88980ede4956ee7ff273225924086f104ee5a0a9))

## [0.28.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.27.0...v0.28.0) (2026-10-21)


### Features

* verify documentation screenshots against the running UI ([24ddbc0](https://github.com/orwa-mahmoud/nightshift/commit/24ddbc0173776b024cca9a234a8fc910c70ae25c))
* verify documentation screenshots against the running UI ([#195](https://github.com/orwa-mahmoud/nightshift/issues/195)) ([698bd0f](https://github.com/orwa-mahmoud/nightshift/commit/698bd0f9d62cf1d435203aa86adf24a253a8974b))

## [0.27.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.26.1...v0.27.0) (2026-10-18)


### Features

* add environment example drift shift ([0de3469](https://github.com/orwa-mahmoud/nightshift/commit/0de34693137bdd7dcc75fa44d74d7da82a4aadc0))
* add environment example drift shift ([#193](https://github.com/orwa-mahmoud/nightshift/issues/193)) ([520db19](https://github.com/orwa-mahmoud/nightshift/commit/520db19959b3b760e954f5d0259597490e78d2d8))

## [0.26.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.26.0...v0.26.1) (2026-10-09)


### Bug Fixes

* preserve planning restrictions and item accounting ([f8735b4](https://github.com/orwa-mahmoud/nightshift/commit/f8735b49189bf45f7166b7bc76d1b2d1829c188a))

## [0.26.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.25.4...v0.26.0) (2026-10-09)


### Features

* add soft and hard item budgets ([9990b89](https://github.com/orwa-mahmoud/nightshift/commit/9990b8947155a57ca7ca4d009f9fa549e2c644eb))
* add the plan room fence to hardhat ([7bee67b](https://github.com/orwa-mahmoud/nightshift/commit/7bee67bc29e022b9b33b34c50de4b5330bdd110e))
* add the plan room skill ([f2212d5](https://github.com/orwa-mahmoud/nightshift/commit/f2212d5bd58b82d5a03714905725fd18e7ad9227))
* check drafted items before promotion ([427120d](https://github.com/orwa-mahmoud/nightshift/commit/427120d2434a4dabe8a46eb1d22ff83bb0b2e6c5))
* estimate a shift from past receipts ([d5e8bc1](https://github.com/orwa-mahmoud/nightshift/commit/d5e8bc1768f06bf692fd65b361869d71731698b1))
* keep the plan room's decisions across sessions ([c237fa6](https://github.com/orwa-mahmoud/nightshift/commit/c237fa6feb4a54a440e70180d78af4c76e4fe5d1))
* leave the plan room only on an owner command ([cd445c8](https://github.com/orwa-mahmoud/nightshift/commit/cd445c8a2281ca1ca73d0dfe5c04f9f8d6bb991e))
* review the finished shift in the plan room ([4333587](https://github.com/orwa-mahmoud/nightshift/commit/43335879adf6456bd7bdd0e1f96965f604293654))


### Bug Fixes

* arm the native Windows watchman with the dispatcher's flag spelling ([41c9acf](https://github.com/orwa-mahmoud/nightshift/commit/41c9acfbadfab268a54780de817c8056c8d2f140))
* keep an open item's time and tokens across Reset ([a4ab424](https://github.com/orwa-mahmoud/nightshift/commit/a4ab424882527fbfce6ba2916d43df985a22d93d))
* show receipt and log times in the local time zone ([4a8e7dd](https://github.com/orwa-mahmoud/nightshift/commit/4a8e7ddf45274f694c89b9957fc68ddadb6eb3ae))
* total every session of an item in its receipt and the index ([e807a95](https://github.com/orwa-mahmoud/nightshift/commit/e807a95ced734bb1eecdf38b7b50d2a351d01203))

## [0.25.4](https://github.com/orwa-mahmoud/nightshift/compare/v0.25.3...v0.25.4) (2026-10-01)


### Bug Fixes

* leave host permission configuration to the owner ([b091c6a](https://github.com/orwa-mahmoud/nightshift/commit/b091c6ae09037c22cf743780e574088f399a791b))

## [0.25.3](https://github.com/orwa-mahmoud/nightshift/compare/v0.25.2...v0.25.3) (2026-09-29)


### Bug Fixes

* **archive:** file only closed records, once ([8386f64](https://github.com/orwa-mahmoud/nightshift/commit/8386f64fd9ec54c02b567ad221fe8f0eefe9ea11))

## [0.25.2](https://github.com/orwa-mahmoud/nightshift/compare/v0.25.1...v0.25.2) (2026-09-26)


### Bug Fixes

* arm the watchman for the right workspace and confirm it armed ([eb13766](https://github.com/orwa-mahmoud/nightshift/commit/eb13766993165fcf61351e5208e26fcc849a59f6))
* report Codex input without the cached tokens it already counts ([16646e7](https://github.com/orwa-mahmoud/nightshift/commit/16646e7ca03ab36eb21a140db69df3e7db4274bf))
* resolve Codex Windows hook paths inside PowerShell ([e354be1](https://github.com/orwa-mahmoud/nightshift/commit/e354be105682f0fb2153a608c8abf64938cbd606))
* revive a Codex turn that ended on an API error and keep an interrupted shift's accounting ([6ea1660](https://github.com/orwa-mahmoud/nightshift/commit/6ea1660f460f5d79e40a904fa0318c56c27d1f52))

## [0.25.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.25.0...v0.25.1) (2026-09-25)


### Bug Fixes

* claim a shift only through Start's binding probe ([440a840](https://github.com/orwa-mahmoud/nightshift/commit/440a840907ed4518daff6c3ddc86084d67e7068c))

## [0.25.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.24.1...v0.25.0) (2026-09-25)


### Features

* file each shift into its own archive folder laid out like the live site ([5851088](https://github.com/orwa-mahmoud/nightshift/commit/5851088c87499028bae82a4a50a99fcfc9b2970d))

## [0.24.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.24.0...v0.24.1) (2026-09-25)


### Bug Fixes

* give the archive history index one name ([12f341a](https://github.com/orwa-mahmoud/nightshift/commit/12f341a86e69bce098e7285dd3bc39ce6688aac0))
* keep a filed shift log when Start rotates the journal ([fc56693](https://github.com/orwa-mahmoud/nightshift/commit/fc56693a678728415f7c8818515b90ac59b73b5b))
* name receipts by number, title and id ([d215f76](https://github.com/orwa-mahmoud/nightshift/commit/d215f76c5ce1a2f8264f3c2e9dbbfc1d91a92d55))
* never let one shift take over another shift's archive folder ([74b2d15](https://github.com/orwa-mahmoud/nightshift/commit/74b2d15aa7ca3c94e7edcade50565ec99d6f93af))

## [0.24.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.23.0...v0.24.0) (2026-09-24)


### Features

* group the .nightshift folder by purpose ([08892b8](https://github.com/orwa-mahmoud/nightshift/commit/08892b83ac12f58f2a0d98efa0c889afadb681c7))


### Bug Fixes

* end an inbox entry where the morning receipt ends it ([e8bedd0](https://github.com/orwa-mahmoud/nightshift/commit/e8bedd06838e66b2a483d9486aa734d0c98b3585))
* file and retire usage folders on both runtimes ([83e06bc](https://github.com/orwa-mahmoud/nightshift/commit/83e06bc4d4dbdbe205c8a2120bfc6088d5cddfeb))
* find a UUID shift's archived policy in the morning receipt ([aa91bee](https://github.com/orwa-mahmoud/nightshift/commit/aa91bee7f8d0bb9a4e7c3688e7743178684607a9))
* keep .nightshift/ ignored when the Windows workspace is its own repository ([72dd478](https://github.com/orwa-mahmoud/nightshift/commit/72dd4783ceebca8a3b3e63e6e62bbadfa004b30e))
* keep the segment's model when a reading reports none ([57ed58b](https://github.com/orwa-mahmoud/nightshift/commit/57ed58b0815dabe49addc690c36b7fe95c7e54ab))
* keep the shipped PowerShell ASCII so Windows PowerShell 5.1 reads it as written ([1ba7363](https://github.com/orwa-mahmoud/nightshift/commit/1ba73632babc677aae9af8fd050fc1ff7b115254))
* read only the ended shift's archived policy in the morning receipt ([46dab64](https://github.com/orwa-mahmoud/nightshift/commit/46dab642778d4201f91df4eb562438e9cd2e1654))
* refuse to arm a shift policy that has already run ([e3941c5](https://github.com/orwa-mahmoud/nightshift/commit/e3941c526a0cc74211d580b0997e16f8bd2219a9))
* show how parking-lot and snag-log entries are closed ([b97d1aa](https://github.com/orwa-mahmoud/nightshift/commit/b97d1aaf1073a9c9da16f5261f3f38de262cf634))
* stage drafting-table work only on the owner's request ([61c4872](https://github.com/orwa-mahmoud/nightshift/commit/61c487230ce2f95c22e7b83493529f56405894b2))
* write park-needs entries as bullets Archive can file ([07bde30](https://github.com/orwa-mahmoud/nightshift/commit/07bde30b40cc7848ab7d4540ce1b500fd26a48cf))

## [0.23.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.22.4...v0.23.0) (2026-09-24)


### Features

* archive each shift's punch list with its contract ([8182c7b](https://github.com/orwa-mahmoud/nightshift/commit/8182c7b628719c6f879540a80b658741e1c75ee8))
* charge time and tokens to the item being worked ([6b002a0](https://github.com/orwa-mahmoud/nightshift/commit/6b002a0f53257207a780bb10dba10fe1ae30d597))
* control token usage, duration and progress updates separately ([dd6c01f](https://github.com/orwa-mahmoud/nightshift/commit/dd6c01f08697d7b5bc5c2b848d475582e697f7f6))
* give every punch-list item a permanent id ([db50487](https://github.com/orwa-mahmoud/nightshift/commit/db5048730fc81ae9c00a65f97f579b659603f8fd))
* make the morning receipt the end-of-shift verdict ([0834c3d](https://github.com/orwa-mahmoud/nightshift/commit/0834c3df5d6e4a2d19c7aa404cad5c083fdf47d3))


### Bug Fixes

* charge each ticked item to itself when ticks land out of order ([9137ba3](https://github.com/orwa-mahmoud/nightshift/commit/9137ba3ebe7730c2541c54a6668cb366ee6a71e6))
* check the approved list before clocking out a finished shift ([a509f2d](https://github.com/orwa-mahmoud/nightshift/commit/a509f2d6e6d24f029d265561334d512e5e8b2d5a))
* count a capital [X] as a tick when labelling usage ([04ecdc6](https://github.com/orwa-mahmoud/nightshift/commit/04ecdc62aab237c6afd816c82bae69f4ec771da7))
* file each same-day shift into its own archive folder ([dc8ab60](https://github.com/orwa-mahmoud/nightshift/commit/dc8ab60d723d6d2f1e81cf05a9f6f77b589d4608))
* group the receipt-path and pause-window conditions for shellcheck ([81685ac](https://github.com/orwa-mahmoud/nightshift/commit/81685ac7d3e7a79b6724e3d8418033a945eff274))
* match the em dash in item labels under Windows PowerShell ([a28d935](https://github.com/orwa-mahmoud/nightshift/commit/a28d9357c7f515b92cc5c63165e5c532c94a9c85))
* name the cited-report checker check-report ([442474a](https://github.com/orwa-mahmoud/nightshift/commit/442474a0f22248320026593badba6b53c7ff9290))
* read the work target's history from inside it in the morning receipt ([6b47ca7](https://github.com/orwa-mahmoud/nightshift/commit/6b47ca7e3a0f480790346f7c6d119bf1e1ab4ca3))
* record tonight's snapshot when Start arms an uncomposed shift ([a85c596](https://github.com/orwa-mahmoud/nightshift/commit/a85c5962a570e72510b2d2af5d71e223e41a1525))
* round usage numbers the same way on every runtime ([fb6c5be](https://github.com/orwa-mahmoud/nightshift/commit/fb6c5bedf4d9886b77db3f3e9f302dbb3de659a2))
* run the Windows schedule preflight under PowerShell off Windows ([4ceb2cb](https://github.com/orwa-mahmoud/nightshift/commit/4ceb2cb33884047282563e3b73b8d0ed1b08afc7))
* say where archived receipts land in the Archive skill ([77d8530](https://github.com/orwa-mahmoud/nightshift/commit/77d8530b2effb9b95ee78883b2a6d5aa69682345))
* state the receipt and fetched-text rules plainly in skill references ([739f785](https://github.com/orwa-mahmoud/nightshift/commit/739f785810efe0779439e7a8b6f1e6e0f834cf15))
* stop repeating a progress reminder once the receipt is refreshed ([389bb09](https://github.com/orwa-mahmoud/nightshift/commit/389bb094772c1837ff3a11cb4ebebb689e244f15))
* take the plain Start snapshot right before arming ([bce9980](https://github.com/orwa-mahmoud/nightshift/commit/bce998032aac5541e619005f5930fb171c74bcd7))

## [0.22.4](https://github.com/orwa-mahmoud/nightshift/compare/v0.22.3...v0.22.4) (2026-09-23)


### Bug Fixes

* list archived receipts in item order ([3001bf6](https://github.com/orwa-mahmoud/nightshift/commit/3001bf67218de8a6c264a1eeb3f27f108f9f4171))

## [0.22.3](https://github.com/orwa-mahmoud/nightshift/compare/v0.22.2...v0.22.3) (2026-09-16)


### Bug Fixes

* idle only from the host project env, not $PWD ([546f073](https://github.com/orwa-mahmoud/nightshift/commit/546f0730b59a0672c1249a32222ced3aa6db7177))
* stand hooks down before any work when no shift is armed ([3cf74a4](https://github.com/orwa-mahmoud/nightshift/commit/3cf74a4d8dbceb89374bb384bea736b554067cb5))

## [0.22.2](https://github.com/orwa-mahmoud/nightshift/compare/v0.22.1...v0.22.2) (2026-09-15)


### Bug Fixes

* file wrapped review entries and show usage as tables ([956aab2](https://github.com/orwa-mahmoud/nightshift/commit/956aab232231e6b9ee219c34e7cb243a0b4b00a3))

## [0.22.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.22.0...v0.22.1) (2026-09-14)


### Bug Fixes

* bound hook stdin and retire ticked receipts on archive ([01ed97a](https://github.com/orwa-mahmoud/nightshift/commit/01ed97ab422a4a260996d4ca87adaa3471126703))
* drop the leftover session on stop and link the work target at setup ([9ef17c5](https://github.com/orwa-mahmoud/nightshift/commit/9ef17c5006875dd6c88cc21da546fb4aef7cab97))
* keep usage across stop and show every dimension on receipts ([a4c2a42](https://github.com/orwa-mahmoud/nightshift/commit/a4c2a4210d5aa77f77f43db6ae55bbf4694884bc))
* recover start and watchman after stop, silence, and denied spawn ([735d407](https://github.com/orwa-mahmoud/nightshift/commit/735d4079c6623f87bb92bbca52b2743df1d7b60b))

## [0.22.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.21.0...v0.22.0) (2026-09-09)


### Features

* **archive:** link live review records to their filed history ([f0544dc](https://github.com/orwa-mahmoud/nightshift/commit/f0544dcb0b49f4fec955b443fe35963829f6d363))
* **evidence:** define baseline and checkpoint evidence guidance ([c94585d](https://github.com/orwa-mahmoud/nightshift/commit/c94585d3f7289f493179826c7b1b99d4d99f287b))
* **receipts:** inject the receipt duty at item start, cadence, tick, resume, and clock-out ([52bac79](https://github.com/orwa-mahmoud/nightshift/commit/52bac79d16ff5fce3512272e2047f15d815d2e7f))
* replace the shift report with per-item receipts and a runtime index ([11eb48e](https://github.com/orwa-mahmoud/nightshift/commit/11eb48e2ab9159e0e5bbc2db1b49a2d670418804))


### Bug Fixes

* **archive:** file receipts by their item's state and keep their links whole ([4e47489](https://github.com/orwa-mahmoud/nightshift/commit/4e474892a2d5f7946207b009fba841cfa3174d48))
* **archive:** report a broken Filed pointer and file leftover reports ([bb529e5](https://github.com/orwa-mahmoud/nightshift/commit/bb529e5ff20acdcc161b5d54887d60268e8020c9))
* **doctor:** count receipt files, not report sections, when judging artifact completion ([475268f](https://github.com/orwa-mahmoud/nightshift/commit/475268f088a642d19c6e843f0e20139a41ed16e2))
* **doctor:** point the unusable-path act at receipts ([d8890c7](https://github.com/orwa-mahmoud/nightshift/commit/d8890c70c7874b91c434090f2f5dd3457ba64c0e))
* **hardhat:** allow a parking-lot entry to name the rules file it is about ([62b1793](https://github.com/orwa-mahmoud/nightshift/commit/62b1793d2a2be9ef5dc9ac423961afb701a5458b))
* **hardhat:** quote a backslash without tripping shellcheck ([1039e7f](https://github.com/orwa-mahmoud/nightshift/commit/1039e7fc291be0aa2b19463392ba378acdf2982c))
* **hardhat:** refuse a parking-lot write that reaches the rules file ([b83c5b0](https://github.com/orwa-mahmoud/nightshift/commit/b83c5b01601558d13cd3cc9c6695af8222a20797))
* **labels:** keep hyphenated item titles whole ([394f990](https://github.com/orwa-mahmoud/nightshift/commit/394f990488fad8bb35a124fcdd53b93bdb40600e))
* **manifests:** describe the plugin as coding shifts ([b82f3b2](https://github.com/orwa-mahmoud/nightshift/commit/b82f3b27b78c160730f9ae60190fcf0a289dcf00))
* **preflight-needs:** print one report layout on every host ([cfeae3a](https://github.com/orwa-mahmoud/nightshift/commit/cfeae3ad93fd4093badadd350010cd64f1e4db2d))
* **receipts:** freeze tonight's receipts block and keep titles on the index ([30e3f9b](https://github.com/orwa-mahmoud/nightshift/commit/30e3f9b8348e963d9f704a3d89fce0c736ad2642))
* **receipts:** inject pulse notices only for the owning session ([2804790](https://github.com/orwa-mahmoud/nightshift/commit/28047901cfbfc5dc02d6b0c250413c8b3fed4115))
* **receipts:** keep empty Windows label lists empty ([e0f7585](https://github.com/orwa-mahmoud/nightshift/commit/e0f75859a597a6101e442963c82938a6a6dce3d5))
* **receipts:** print missing item numbers from the Windows list ([9dd2425](https://github.com/orwa-mahmoud/nightshift/commit/9dd24254bc22ced9864c673edc6cfa8733e150fd))
* **receipts:** render the morning receipt from an accepted policy and link the index ([c37c646](https://github.com/orwa-mahmoud/nightshift/commit/c37c646a50c753fedc69c67e2308309d3d263451))
* **runtime:** name the exact path in a purge confirmation refusal ([67f122f](https://github.com/orwa-mahmoud/nightshift/commit/67f122f5d8832bf9e88bba8fcf4d901e4526168c))
* **runtime:** refuse an unknown link-workspace flag with usage ([acdbcbb](https://github.com/orwa-mahmoud/nightshift/commit/acdbcbb52fb254df729c571f12f13c7254d07394))
* **runtime:** render the continuity fence as readable JSON ([361d474](https://github.com/orwa-mahmoud/nightshift/commit/361d474fea526e3db0a2f942d48bda11a36efd99))
* **runtime:** say watchman absent when nothing ran ([78acb95](https://github.com/orwa-mahmoud/nightshift/commit/78acb955577e65b0e0d35f703cc746c325811e08))

## [0.21.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.20.0...v0.21.0) (2026-09-07)


### Features

* **archive:** file every record through one configured destination ([2cceaed](https://github.com/orwa-mahmoud/nightshift/commit/2cceaedca3f602b114093d695481cc1caf907ee1))
* **archive:** give the model its turn to file before the session ends ([5704413](https://github.com/orwa-mahmoud/nightshift/commit/5704413a241ed691fc3521ce09b8478746743f02))
* **archive:** support configurable lossless shift filing ([fed1947](https://github.com/orwa-mahmoud/nightshift/commit/fed19477722abae1a418c2d0464b6d4405e753f1))
* **gate:** hold the punch-list contract and items by digest while a shift is armed ([1baa5c9](https://github.com/orwa-mahmoud/nightshift/commit/1baa5c930227666b15562c0829529c794d7e9009))
* **gate:** send the full clock-out message only when the shift state changed ([aaf9254](https://github.com/orwa-mahmoud/nightshift/commit/aaf92548c57a00fbdb4f78fbff239957eeb273e4))
* **policy:** define unified owner settings contract ([6f6560b](https://github.com/orwa-mahmoud/nightshift/commit/6f6560b07ba3e6c3f2af4b285a274a8b5271c6c7))
* **policy:** fix the owner's preferences for the shift that is running ([40bc092](https://github.com/orwa-mahmoud/nightshift/commit/40bc0924888f61c41035b1a2ab8ee346a2f66441))
* **policy:** migrate remembered choices into the owner rules file ([11e660b](https://github.com/orwa-mahmoud/nightshift/commit/11e660b6e276d1b5b8eac84eb23c4bd2f045a3bc))
* **policy:** resolve the owner's preference blocks into the one view ([753947b](https://github.com/orwa-mahmoud/nightshift/commit/753947bc1c3c6ace6ec8f109c253d04afb74182f))
* **receipts:** support owner-defined handoff presentation ([7f0107f](https://github.com/orwa-mahmoud/nightshift/commit/7f0107f9238a1bc98d8ed4703f52fe04ba583750))
* **report:** accumulate item results and rotate closed shift records ([ec41e02](https://github.com/orwa-mahmoud/nightshift/commit/ec41e025e12fe9ec47be6c91af022487940fbe07))
* **report:** evaluate the progress cadence and the shift clock in the runtime ([5cb22bb](https://github.com/orwa-mahmoud/nightshift/commit/5cb22bbd22e6ff48e1bb8e9a7e9b5dfc2fd0a76c))
* **report:** measure per-item usage from the host's own records at the tick ([61c459e](https://github.com/orwa-mahmoud/nightshift/commit/61c459e5cadb43fcc28425bf2183fe5360d514c6))
* **runtime:** add the ns dispatcher — one verb per helper, host and workspace resolved by the runtime ([1352562](https://github.com/orwa-mahmoud/nightshift/commit/1352562e7979b8f34c034fc34fdffc748b5f9c87))
* **runtime:** print the next punch-list item and the gates on request ([803bfb4](https://github.com/orwa-mahmoud/nightshift/commit/803bfb4ff4bb01a723adc1a6825004ae27e79ca2))
* **setup:** scaffold the state directory with a helper ([f3bd83e](https://github.com/orwa-mahmoud/nightshift/commit/f3bd83e4ee279dee80bb05b974c05b301669137d))
* **start:** print the explanation and repair for each preflight verdict ([7573143](https://github.com/orwa-mahmoud/nightshift/commit/7573143c4b74dcffd0fcd528e3e4a5da16a6b909))
* **status:** print every status fact from the helper ([5b1963f](https://github.com/orwa-mahmoud/nightshift/commit/5b1963f0347b4a1c226f3c87fb0c48f10292ae61))
* **usage:** account for a shift's cost on native Windows ([f9ddc8d](https://github.com/orwa-mahmoud/nightshift/commit/f9ddc8d613180a7e4668f990eb700bc1a6108680))


### Bug Fixes

* **archive:** contain the whole destination path, not just its last part ([d31db65](https://github.com/orwa-mahmoud/nightshift/commit/d31db658d943a0a9fa4e5398d6eccfe02f979dc3))
* **archive:** keep a finished shift's identity through its filing ([8fda33f](https://github.com/orwa-mahmoud/nightshift/commit/8fda33f356b2cf7f6226da46d01b74433ab4c9e0))
* **archive:** rebase every relative link when the report moves ([75b4a09](https://github.com/orwa-mahmoud/nightshift/commit/75b4a09d97027d1a0e4c9b10f0d226cef0d060c4))
* **archive:** retire only the records established as closed ([bb1664d](https://github.com/orwa-mahmoud/nightshift/commit/bb1664d3f32b558638d5c12e3808888bbfc5259b))
* **evidence:** reject unavailable sources without finding rows ([6258746](https://github.com/orwa-mahmoud/nightshift/commit/6258746f7a71c89750a8d70755238e36e9c2490f))
* **gate:** account for a stop only once the stopping session owns the shift ([a7734eb](https://github.com/orwa-mahmoud/nightshift/commit/a7734eb235d87e0afdcf0f6d9800352610a73ce2))
* **hardhat:** inspect here-documents that an interpreter runs ([4ed4c5c](https://github.com/orwa-mahmoud/nightshift/commit/4ed4c5c30f15cf586decf3fac02ae784957a8fe5))
* **hardhat:** read a quoted heredoc body as data, not as a command ([0599338](https://github.com/orwa-mahmoud/nightshift/commit/0599338e4ea36c6ae83dc21a6d72cc2e86596dc8))
* **hooks:** bound the read of a hook's stdin ([ca14662](https://github.com/orwa-mahmoud/nightshift/commit/ca1466206c3a6423d064a4dc3b1dcc5555f0a9c8))
* **hooks:** run the Claude pulse's block after the functions it calls ([a9e7adc](https://github.com/orwa-mahmoud/nightshift/commit/a9e7adcc29421f18f09d35366bd86cd236698d28))
* **hooks:** ship the Windows SessionStart hook the dispatch file calls ([27cef67](https://github.com/orwa-mahmoud/nightshift/commit/27cef672e6d22ffea5060585d8a9bdfb6b2ce660))
* **normalize:** reject incomplete JUnit reports ([3f9387b](https://github.com/orwa-mahmoud/nightshift/commit/3f9387b39ad389a95177718cfa6b15b429da57e1))
* **normalize:** retain TypeScript error counts or report unavailable ([6d4f46e](https://github.com/orwa-mahmoud/nightshift/commit/6d4f46e1f1ac0016f36729ea1f1ffde97072c7a5))
* **ns:** honour the bound workspace, and refuse a mismatch before writing ([c5a1912](https://github.com/orwa-mahmoud/nightshift/commit/c5a1912e96490c467459d336d051bf35d12e29ff))
* **profiles:** write remembered choices where they are read from ([5cc24ac](https://github.com/orwa-mahmoud/nightshift/commit/5cc24acb52476dde9f61358f8780f897b6b33dbe))
* **receipts:** preserve evidence in clock-out handoffs ([65518e7](https://github.com/orwa-mahmoud/nightshift/commit/65518e72ff8768962e5643962eef058a8ae3aaf3))
* **recovery:** preserve authorized host permissions ([b336057](https://github.com/orwa-mahmoud/nightshift/commit/b33605768b4d9825a80ddd8a6eae4431e8015bd1))
* **recovery:** refuse a revival that cannot be shown to inherit its scope ([67ad1e6](https://github.com/orwa-mahmoud/nightshift/commit/67ad1e6d8a9b6a8f4c4e7ba2c697cd52b1965d05))
* **recovery:** resolve the launch scope the same way on every host ([6f95ccc](https://github.com/orwa-mahmoud/nightshift/commit/6f95ccc1adc0fe2ae4e8471aeefcfc3900c89bb8))
* **recovery:** revive with the permissions the shift was started under ([16d2d56](https://github.com/orwa-mahmoud/nightshift/commit/16d2d564d9503e42788c2180f0dbca9b85a038a9))
* **references:** give the GitHub issue hunt one spelling per command ([dea9a6f](https://github.com/orwa-mahmoud/nightshift/commit/dea9a6f37bbb3d687f47cceced3ba85a62684a30))
* **references:** point the catalog recipe at the cited-research page ([5f1428e](https://github.com/orwa-mahmoud/nightshift/commit/5f1428e6de5ec6b2eb1f4c04798dc0b1c5f2d2e8))
* **references:** restore the names that are not commands to every receipt kind ([86b62dc](https://github.com/orwa-mahmoud/nightshift/commit/86b62dc06264b1c5a877e862dc67c5476a771ab9))
* **runtime:** let native Windows evidence-archive name the file it wrote ([3ac5b0a](https://github.com/orwa-mahmoud/nightshift/commit/3ac5b0a520de341c31331db6a267c7f0b09960d7))
* **runtime:** make the morning-receipt renderer executable ([de83900](https://github.com/orwa-mahmoud/nightshift/commit/de83900a5a15eb605a90014d6362d4d5f05e95ff))
* **runtime:** make the native Windows morning page match the POSIX one ([bf3f97e](https://github.com/orwa-mahmoud/nightshift/commit/bf3f97eefd5fcb1341535178aaa9f0cbc15bcda5))
* **runtime:** preserve owner policy without optional parsers ([93597b0](https://github.com/orwa-mahmoud/nightshift/commit/93597b0854a8450cdc9902e4531b44094db05ad7))
* **schema:** apply a numeric bound to numbers, and restore the one on hours ([118efcb](https://github.com/orwa-mahmoud/nightshift/commit/118efcb96dc35d602f250fc7098c16a48cf46e49))
* **skills:** honor resolved owner choices across the shift ([8c4fd25](https://github.com/orwa-mahmoud/nightshift/commit/8c4fd25f3c619e5897aa9a6c4be036be515cf6da))
* **skills:** repair three fragments left by the command-spelling pass ([543d001](https://github.com/orwa-mahmoud/nightshift/commit/543d001b7a400b97ab20227dad64f0b7742124b0))
* **skills:** route the model to every receipt kind ([5c7a2cf](https://github.com/orwa-mahmoud/nightshift/commit/5c7a2cf2e37ad02176b140e50e7b7f0e9da9d470))
* **skills:** state each rule once, and point at it ([16675af](https://github.com/orwa-mahmoud/nightshift/commit/16675af3da30a4f5d48b14f5ba5faa2fa70e71cb))
* **start:** keep the fence inspection and the control decision on their verdicts ([ad17252](https://github.com/orwa-mahmoud/nightshift/commit/ad1725259a422cd2d291230345c6a7b44675b397))
* **start:** offer linking as well as relaunching on a binding mismatch ([f7253bf](https://github.com/orwa-mahmoud/nightshift/commit/f7253bfd1587734d8f084254845482d5023e3a50))
* **usage:** bill only an armed shift its owner is working, and keep CI green on every host ([eb1784c](https://github.com/orwa-mahmoud/nightshift/commit/eb1784c8f7b1aae52130c5acbc7321287fcc2015))
* **usage:** count a response once when its lines straddle two reads ([0b71bce](https://github.com/orwa-mahmoud/nightshift/commit/0b71bce76a46b6c796d308232f3fd92836b1492a))
* **usage:** mark an item when it is ticked, not when the session stops ([540e8e1](https://github.com/orwa-mahmoud/nightshift/commit/540e8e167cfee8a369bd6251b139c25ded2a489d))
* **usage:** retire a finished shift's accounting when the next one arms ([ee6e31e](https://github.com/orwa-mahmoud/nightshift/commit/ee6e31e8a96e3cab580b24f2e6fc2f706cbed7db))
* **usage:** start each transcript where it stood when the shift armed ([96e849f](https://github.com/orwa-mahmoud/nightshift/commit/96e849f64e7eaedaa4aa9c29728312dcbc2751e8))
* **watchman:** keep a claim that has changed hands ([311f64c](https://github.com/orwa-mahmoud/nightshift/commit/311f64c1e04bd0e4c19cf79828db0f64d6dc5f2f))

## [0.20.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.19.0...v0.20.0) (2026-09-05)


### Features

* **start:** one native preflight prints a verdict per line (`ok` / `warn` / `refuse`) and arms without asking, so a scheduled run behaves like an interactive one; it needs neither jq nor python3
* **hunt, quality:** the owner's sentence is the objective — no keyword router. A time budget plus an actionable goal composes and runs directly. Feature, product, or UI work given to Quality continues as Hunt; quality tools do not hijack that night
* **policy:** hooks read Nightshift's own `rules.json` with a bundled reader (POSIX awk + bash, Windows `ConvertFrom-Json`). A malformed file fails closed and does not arm
* **rules:** five elevation categories — `sudo`, `containers`, `global-packages`, `daemons`, `external-services` — are denied by default. Elevation gates creating system state (`docker run`, `brew install`, path-prefixed or `sh -c` `sudo`); `docker ps` and `brew list` stay ordinary work. Built-in patterns match the shipped template whether or not the file carries an `elevation` object and whether or not jq is on PATH
* **receipts:** the model writes the morning receipt from a template under `.nightshift/receipts/`. Status and Doctor show one resolved policy block and the source of every effective setting
* **runtime:** the plugin ships no Python. Skills read helper verdicts instead of runbooks. Auto-add is the model plus a bash/PowerShell seatbelt (`baseline` / `diff` / `rollback`); there is no install engine and no pinned recipe catalog
* **catalog:** 30 stand-alone shifts that use the project's own tools or report `unavailable`. Tooling hints name common tools; they pin no version and run no install
* **hosts:** Claude Code, Codex, and Cursor share the same contract. Cursor's question tool is denied during a shift, same as the other two hosts


### Bug Fixes

* **hardhat:** control-file denies compare canonical absolute paths, so `.nightshift//`, `/./`, `/../`, and `\\` forms cannot write `shift-policy.json` or the other control files
* **hardhat:** STOP means stop work now; the hook stays armed until clock-out writes `.ended`. Reset is the explicit escape
* **runtime:** the worker fence reads the on-disk lease / session / pid. A model-authored "I am not a duplicate" cannot take over; a missing fence refuses to arm
* **evidence:** finding ids stay inside `.nightshift`; temps that hold tool output use mode `700`. An unreadable punch list fails closed — clock-out does not release as "0 open"
* **policy:** verification defaults to `none` on POSIX and Windows unless the owner or a profile set one
* **support:** the default bundle is an allowlisted subset (version, markers, policy summary, counts). Raw `scheduled.log` and unrestricted evidence are omitted. There is no secret scanner and no "redacted / sanitized" claim
* **hooks:** a punch list that exists but cannot be counted keeps hardhat armed on both engines
* **windows:** PowerShell 5.1 no longer uses unguarded `ProcessStartInfo.ArgumentList`
* **docs:** drop "optional Python / honest skip", "hardhat is a sandbox", and planner/redaction claims that the runtime does not keep

## [0.19.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.18.1...v0.19.0) (2026-09-01)


### Features

* **codex:** stand watchman down on SessionEnd and pulse the bound session ([8dc70eb](https://github.com/orwa-mahmoud/nightshift/commit/8dc70eb087eef3dccc15ef27c04f10141f26841d))


### Bug Fixes

* **claude:** pulse the bound session so a quiet live tab is not guessed dead ([38ba175](https://github.com/orwa-mahmoud/nightshift/commit/38ba175704f046cf5e0077289dbf08fae1728dfa))
* **cursor:** keep a quiet IDE shift alive until the owner closes it ([3a91882](https://github.com/orwa-mahmoud/nightshift/commit/3a91882b84b6d25793306831664ba5ae475075fe))
* **windows:** accept SessionEnd stdin and age Codex recovery fixtures ([431a200](https://github.com/orwa-mahmoud/nightshift/commit/431a200f388e2708dc3a3fe1d333d63bf63bfa8a))

## [0.18.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.18.0...v0.18.1) (2026-08-29)


### Bug Fixes

* **cursor:** keep Claude marketplace hooks off Cursor leases ([9991770](https://github.com/orwa-mahmoud/nightshift/commit/999177069386b804a3f85ef4e9a66cee3c4b8312))

## [0.18.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.17.0...v0.18.0) (2026-08-29)


### Features

* **cursor:** register the plugin in the repo-root marketplace file ([fe03d00](https://github.com/orwa-mahmoud/nightshift/commit/fe03d0092961bd15c101298d6f6c65c9c1f7dd86))


### Bug Fixes

* **cursor:** reuse the shipped Codex logo on the Cursor listing ([050747b](https://github.com/orwa-mahmoud/nightshift/commit/050747b6e5554dc480577ad3ebdc8faf47b863d0))

## [0.17.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.16.0...v0.17.0) (2026-08-29)


### Features

* **cursor:** ask before writing CLI file hooks ([51389c6](https://github.com/orwa-mahmoud/nightshift/commit/51389c6c4778c9a191d2d2bc91b0fb01c85274b0))
* **cursor:** revive dead shifts in a CLI worker ([3c1af44](https://github.com/orwa-mahmoud/nightshift/commit/3c1af448398e1183de7c39560510cd1e3df91a38))


### Bug Fixes

* **cursor:** tell the origin tab how to attach or stop ([d26a867](https://github.com/orwa-mahmoud/nightshift/commit/d26a8673ca489ef30c10982022759734f75956d1))

## [0.16.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.15.0...v0.16.0) (2026-08-28)


### Features

* **cursor:** first-class Cursor plugin ([a718ce6](https://github.com/orwa-mahmoud/nightshift/commit/a718ce6dc8aa4e90fd23ac1e19c490c0c0ffce79))
* expose remaining owner knobs in rules.json ([cac9368](https://github.com/orwa-mahmoud/nightshift/commit/cac936894788f92a5db8a8f8bc28cf301d771121))


### Bug Fixes

* **cursor:** pass hook argv through to cursor_read_input ([237f84f](https://github.com/orwa-mahmoud/nightshift/commit/237f84fccae9388dcfaf59ee8a717c4e26349486))
* **cursor:** pin Stop interrupt to the live aborted payload ([c4f3344](https://github.com/orwa-mahmoud/nightshift/commit/c4f33449bf10d67e6f942e5eaae934a72f7ce955))

## [0.15.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.14.5...v0.15.0) (2026-08-28)


### Features

* add a finite research-synthesis catalog shift ([c739695](https://github.com/orwa-mahmoud/nightshift/commit/c739695f2836d43bc0fc67ee9f7f126f15e743f6))
* add a finite SEO audit catalog shift ([ab17a81](https://github.com/orwa-mahmoud/nightshift/commit/ab17a81bc0ea495660a982f7bff2351adbaf5bb6))
* add a finite sourced documentation-writing shift ([b09850e](https://github.com/orwa-mahmoud/nightshift/commit/b09850e04be7f81f371c6da8a0ba8803586a38f3))
* add a reusable cited research-and-report contract ([53dfcd6](https://github.com/orwa-mahmoud/nightshift/commit/53dfcd65d9b98980667c1414162eeb80edc6445e))
* add an isolated-branch rule profile ([885f943](https://github.com/orwa-mahmoud/nightshift/commit/885f94380a9e681938742d5ebff1f0f34ae0126c))
* copy artifact receipts into the dated archive with a helper ([c34b9c8](https://github.com/orwa-mahmoud/nightshift/commit/c34b9c82ca55c3055ea3db5a1f855130663421ee))
* discover rule profiles from the shipped directory ([9bbebc4](https://github.com/orwa-mahmoud/nightshift/commit/9bbebc498f8c23f26bb6724a82507c9754327d2d))
* inspect the work target during automatic Hunt selection ([c1a0d47](https://github.com/orwa-mahmoud/nightshift/commit/c1a0d47c9374581c059763e21adbabb0a0185520))
* leave an Archive note when a campaign is fully filed ([5fa842f](https://github.com/orwa-mahmoud/nightshift/commit/5fa842fcc10863acb95ada02d2b907c07f6febca))
* name product-evolution branches for morning review ([d0dbb49](https://github.com/orwa-mahmoud/nightshift/commit/d0dbb49ce58fd7f5fa90fb3c516d3e72951e5a0e))
* name the latest artifact receipt in Doctor ([26fa7da](https://github.com/orwa-mahmoud/nightshift/commit/26fa7da9d9e0e6de0e9337152a97b21477e04b56))
* offer to restore a leftover punch-list contract in Setup ([cf6fb5b](https://github.com/orwa-mahmoud/nightshift/commit/cf6fb5b7595f23bceecd35f90762a2de9d41d824))
* persist repository and artifact work modes ([bb99a0b](https://github.com/orwa-mahmoud/nightshift/commit/bb99a0b9b54d61a147d2cea9b885e71dda6cc1ec))
* propose plugin and shell gates from Setup ([f901756](https://github.com/orwa-mahmoud/nightshift/commit/f90175642955c42eabc91d36c219ec46ae8388ba))
* surface leftover punch-list contracts after a finished shift ([e3bd09f](https://github.com/orwa-mahmoud/nightshift/commit/e3bd09f44cfd5d80efd8ea799b146eae018cbb8c))
* warn when artifact ticks have no receipts ([4fee9e9](https://github.com/orwa-mahmoud/nightshift/commit/4fee9e9f705d96dc836efeea11b06ce62aa6454f))
* write artifact completion receipts without a git commit ([19455ba](https://github.com/orwa-mahmoud/nightshift/commit/19455bad4318338fe6afe44bb0fe0e2beb4869c6))


### Bug Fixes

* bound terminal clock-out and restore the interactive lease ([f695e15](https://github.com/orwa-mahmoud/nightshift/commit/f695e1584b3d8562ad4ca6be1f517af91ad9218e))
* claim a real session record over a planted shift-session symlink ([20a0049](https://github.com/orwa-mahmoud/nightshift/commit/20a00496e42fed8eeddb206e070dfb6f293b1c49))
* close git -C and git -c holes in isolated-branch ([845e853](https://github.com/orwa-mahmoud/nightshift/commit/845e853269c31d49386cf989b53fd1ee2de5bf82))
* cut proposed imports through the promote helper on Schedule ([d0a75a2](https://github.com/orwa-mahmoud/nightshift/commit/d0a75a26598f5228872243cb50d87d5358e37bd0))
* cut proposed imports through the promote helper on Start ([ebcd07e](https://github.com/orwa-mahmoud/nightshift/commit/ebcd07e825e709d6e6485f1aa1cfea53e0acfe9b))
* cut the whole work-order section, not just the box ([b5fbc6a](https://github.com/orwa-mahmoud/nightshift/commit/b5fbc6a84d88981fb20ace4325956c908ac73780))
* detect plugin gates under plugins/&lt;name&gt; ([515d64c](https://github.com/orwa-mahmoud/nightshift/commit/515d64cf7cfbb9e0a3e3b7d5614a56889db93e13))
* diagnose empty watchman recovery keys in Doctor ([fbcd448](https://github.com/orwa-mahmoud/nightshift/commit/fbcd44853562084f5d256d905629f881c41f9e4d))
* disarm Stop immediately and add Reset and Purge helpers ([dd1b96a](https://github.com/orwa-mahmoud/nightshift/commit/dd1b96ab675da2d2edc82ed2fd48278d3eaf29c9))
* do not count the drafting-table example as staged work ([85da326](https://github.com/orwa-mahmoud/nightshift/commit/85da326940ce612be77fdc228c7d3140ef4b962b))
* do not follow dated archive symlinks when detecting known issues ([b203984](https://github.com/orwa-mahmoud/nightshift/commit/b203984eb5b067aa8b375b2ef3dbc0fdb551b7bb))
* Doctor offers Setup when unset mode would be artifact ([d1f7af7](https://github.com/orwa-mahmoud/nightshift/commit/d1f7af749399f029d6519562cdbafdbdc5393363))
* Doctor warns when unset mode would be artifact ([a8e77ed](https://github.com/orwa-mahmoud/nightshift/commit/a8e77ed17d23985a661505a165467a9ed9c43a56))
* export-support does not treat a symlink armed marker as armed ([fd191d6](https://github.com/orwa-mahmoud/nightshift/commit/fd191d6f503e52be07817ae4492cc2f030467454))
* export-support does not treat a symlink ended marker as clocked out ([962f2b6](https://github.com/orwa-mahmoud/nightshift/commit/962f2b637d29661f9cb6736eab105c7c5122ef2d))
* export-support does not treat a symlink session-end as a clean exit ([7935d4d](https://github.com/orwa-mahmoud/nightshift/commit/7935d4da30c90628ad32dab748e97975bb996f10))
* export-support does not treat a symlink shift-session as recorded ([ba922b6](https://github.com/orwa-mahmoud/nightshift/commit/ba922b6b8a4d843d3daa5bcddbc91a0b7256da02))
* export-support reads plugin name without jq ([b51c59d](https://github.com/orwa-mahmoud/nightshift/commit/b51c59db32cb86c35dab02369dfae6c28d33dbea))
* fail closed Windows protected-dir git-dir writes ([61da12b](https://github.com/orwa-mahmoud/nightshift/commit/61da12bc5bc6dcd9f3ca45f36b5eea7b12fd0d87))
* fail schedule preflight on empty watchman recovery keys ([baf03e2](https://github.com/orwa-mahmoud/nightshift/commit/baf03e2752ac6d24cb6ebfabe26b170566ffcb62))
* give Hunt and Quality the same four-file state map ([48f5c10](https://github.com/orwa-mahmoud/nightshift/commit/48f5c105437056e0ebcce057faa0b24d4bb512e2))
* give Status native Windows deadline and reason helpers ([4db762a](https://github.com/orwa-mahmoud/nightshift/commit/4db762a63f5561bf021b2f3880329da4312ffe53))
* Hunt refuses to compose on an unset notes folder ([81a8ac3](https://github.com/orwa-mahmoud/nightshift/commit/81a8ac3ad22a4b4841d13d4b4c8615d7d8623460))
* Hunt refuses to compose when the work target cannot be resolved ([9cc706e](https://github.com/orwa-mahmoud/nightshift/commit/9cc706e0db0eac5986127e92c371ccf95daadaa5))
* Hunt refuses to compose when work-mode is malformed ([410069b](https://github.com/orwa-mahmoud/nightshift/commit/410069b6d5c85b6a1541d4547148db71f50fc84c))
* ignore nested files under artifact receipts ([980c4f3](https://github.com/orwa-mahmoud/nightshift/commit/980c4f381af6d4f44bc5f9d3cf87717f57e9cd30))
* import the Windows module before Hunt identity check ([f47c5fb](https://github.com/orwa-mahmoud/nightshift/commit/f47c5fb945e4c544661289f155cd86e44bf257db))
* inspect artifact folders during automatic Hunt and Quality ([77730b3](https://github.com/orwa-mahmoud/nightshift/commit/77730b30cd834ceb7ecb73f08247d150cac26d8d))
* inspect the work target in open-ended catalog shifts ([60ed28b](https://github.com/orwa-mahmoud/nightshift/commit/60ed28b9be06f9c5626d29b33ecf9208681c8dfa))
* isolate open-ended catalog shifts without git-init ([d3890f3](https://github.com/orwa-mahmoud/nightshift/commit/d3890f361e4d9b2f7faab8b71a721736ab1ea52e))
* keep Hunt's one-shift contract mode-aware ([3fe25e9](https://github.com/orwa-mahmoud/nightshift/commit/3fe25e924421c7ab8b9dd64d90225134c82093d2))
* keep TrustedShiftControl array-safe under StrictMode ([8e5c4d3](https://github.com/orwa-mahmoud/nightshift/commit/8e5c4d37db77daad72d7ee9e7cb9a448e3a46534))
* let Quality detect nested plugin manifests ([1295dda](https://github.com/orwa-mahmoud/nightshift/commit/1295dda9de0f78fc0c7307d7bed0698f29b86c0b))
* match the Windows session-end marker to POSIX ([00eaf8e](https://github.com/orwa-mahmoud/nightshift/commit/00eaf8e4d5ea6c6cc9d4657bedaf5fe903ce2898))
* match Windows Doctor process start times ([a82a272](https://github.com/orwa-mahmoud/nightshift/commit/a82a272fe5509132065d1d3d054ee381e608c501))
* match Windows expected-email denials to POSIX ([bb7884c](https://github.com/orwa-mahmoud/nightshift/commit/bb7884c4eb4d1834a20af8d2e91e6e3f94a5ba99))
* match Windows forbidden-command denials to POSIX ([2b438cb](https://github.com/orwa-mahmoud/nightshift/commit/2b438cb8c6bcbb82853941a773818c6f76bc2650))
* match Windows never-commit denials to POSIX ([6dc0f40](https://github.com/orwa-mahmoud/nightshift/commit/6dc0f400e2d8cbbd7f5c3da4fa34a9217c7c6048))
* match Windows watchman pid to its start time ([218d7e1](https://github.com/orwa-mahmoud/nightshift/commit/218d7e115cbefdf236569dc363d33053a6560e80))
* match Windows watchman start before Start stand-down ([ed44002](https://github.com/orwa-mahmoud/nightshift/commit/ed440026108f756803bf5f07cb0d97ab406230ae))
* name artifact receipts in revival and Start work ([fe7a196](https://github.com/orwa-mahmoud/nightshift/commit/fe7a1965f3beb53d17d4e811291beac7389181d2))
* name Hunt and Quality watchman launchers ([c046d54](https://github.com/orwa-mahmoud/nightshift/commit/c046d549670e746b13878d5f99b3a9bef7bf2a17))
* name native flags in Windows helper errors ([14460b1](https://github.com/orwa-mahmoud/nightshift/commit/14460b1db882a659b60309e3bed8fbd228945877))
* name parked work when schedule preflight finds an empty list ([5605df6](https://github.com/orwa-mahmoud/nightshift/commit/5605df646aa0d3e5d82b39d165e486ff69dea8d4))
* name portable dates for archive folders ([daf6450](https://github.com/orwa-mahmoud/nightshift/commit/daf6450713ae87190ba4b70d9e3143818bf2355b))
* name Setup in the Windows unreadable-rules clock-out ([2be4ea3](https://github.com/orwa-mahmoud/nightshift/commit/2be4ea3c9af0baa22f430995bd14d50f59d6c882))
* name Setup in Windows toolDeny hardhat repairs ([6105c43](https://github.com/orwa-mahmoud/nightshift/commit/6105c433e274f13794ba9aa96831e04ebbd15645))
* name Setup when Windows schedule finds no state ([7586cbf](https://github.com/orwa-mahmoud/nightshift/commit/7586cbfce06f52eca75945e1ae8b3cdc54739bb9))
* name Setup when Windows watchman cannot read rules ([c962111](https://github.com/orwa-mahmoud/nightshift/commit/c96211100acd6ebcfc3d57a5b5ca3adbfb856b5e))
* name the env var when a Windows pattern is invalid ([64ff559](https://github.com/orwa-mahmoud/nightshift/commit/64ff559e52780c8c339880b805fb668e66a1ded1))
* name the headless receipts commit in Archive ([2615386](https://github.com/orwa-mahmoud/nightshift/commit/2615386341926d57f5dee3eec905d8769874b5e9))
* name Windows Codex agent flag in Schedule permissions ([4f1655b](https://github.com/orwa-mahmoud/nightshift/commit/4f1655b129ba08770cf6ff054d7366c754830875))
* name Windows JSON key listing in Setup and Start ([156e9a3](https://github.com/orwa-mahmoud/nightshift/commit/156e9a379dd46a7d61e545f98b252c40806d2046))
* name Windows lease helpers in Start preflight ([26a66a6](https://github.com/orwa-mahmoud/nightshift/commit/26a66a62b59fd605e3ecf1522e23e17cf9e7d3fe))
* name Windows schedule list and remove in the skill ([9353e95](https://github.com/orwa-mahmoud/nightshift/commit/9353e956d8557ce60f2a505579031c865b46eece))
* offer a replace action when receipts path is unusable ([2d732d8](https://github.com/orwa-mahmoud/nightshift/commit/2d732d8c9a1fa98afc6e81edb30bc0824ddb9fe6))
* pair Windows import-issues flags in the skill steps ([486b6c1](https://github.com/orwa-mahmoud/nightshift/commit/486b6c1b2509004866d4873b451d7da5aa7d130d))
* pick the latest artifact receipt by mtime ([8be7d04](https://github.com/orwa-mahmoud/nightshift/commit/8be7d0422041c3146341867a3e79345efe7457ab))
* rank Automatic Hunt by work-target evidence ([aa09eca](https://github.com/orwa-mahmoud/nightshift/commit/aa09eca04a4b90529fef04abfab0d75810816866))
* read Status process liveness from Doctor ([d2f4f7f](https://github.com/orwa-mahmoud/nightshift/commit/d2f4f7fe3662819ada54dc9b9515e44fa3d4c608))
* refuse a non-directory archive dest ([213970d](https://github.com/orwa-mahmoud/nightshift/commit/213970d6661d54e0260bd20bba9c0db469b7aad1))
* refuse a non-directory archive receipts source ([8251266](https://github.com/orwa-mahmoud/nightshift/commit/82512669c8991244bfb7149bf2cf0c7c44aa3af1))
* refuse a non-directory receipts path ([f20426f](https://github.com/orwa-mahmoud/nightshift/commit/f20426fe550b36b2ce32ed4ad82633d627ace134))
* refuse a symlink receipts directory ([71f1875](https://github.com/orwa-mahmoud/nightshift/commit/71f1875070548ddc89213c64fcb84eed6db284a1))
* refuse Hunt compose when artifact receipts path is unusable ([bc9bb04](https://github.com/orwa-mahmoud/nightshift/commit/bc9bb04ab7e223cd620c7be430a5c1937291a319))
* refuse symlink outputs in Windows check-report ([12b9ce0](https://github.com/orwa-mahmoud/nightshift/commit/12b9ce02434c9c2aef26c1fa6b7f7fade2cfb615))
* refuse symlink outputs in Windows write-receipt ([cbe941e](https://github.com/orwa-mahmoud/nightshift/commit/cbe941ea1fddab68c129075d98b7b8acf4f68e35))
* refuse to arm Start when watchman recovery keys are empty ([42a4f11](https://github.com/orwa-mahmoud/nightshift/commit/42a4f1160af6f7d13b5fef4a154f73688bfc0943))
* refuse to arm when artifact receipts path is unusable ([6673369](https://github.com/orwa-mahmoud/nightshift/commit/6673369d453b37208a389ae1ffaa9a85de503ef1))
* refuse to schedule when artifact receipts path is unusable ([e7df569](https://github.com/orwa-mahmoud/nightshift/commit/e7df569c9af7b37f0160d1aba102283e6fdc6405))
* refuse Windows profile apply while a shift is armed ([0a3abec](https://github.com/orwa-mahmoud/nightshift/commit/0a3abec5a9babc63521b78aa4a985a450108d284))
* report the deadline file from Doctor ([3429a13](https://github.com/orwa-mahmoud/nightshift/commit/3429a134516005a53d854404915fe9e7b9b038a9))
* restore punch-list history without git-init of notes folders ([f763f03](https://github.com/orwa-mahmoud/nightshift/commit/f763f0352d798e26b3af17d41a310235d41b0d7a))
* run Hunt Codex identity check before watchman ([2272694](https://github.com/orwa-mahmoud/nightshift/commit/2272694ed3a518fdf2538ada2d719aa4c55b0b3c))
* run the item gate before a commit or artifact receipt ([5f6e99c](https://github.com/orwa-mahmoud/nightshift/commit/5f6e99c4e2255e6247cd895f6d172a321694eefd))
* satisfy Ubuntu ShellCheck and Windows PowerShell parsing ([e754c6e](https://github.com/orwa-mahmoud/nightshift/commit/e754c6e77543a8d4386d908aa48620c043384042))
* Schedule refuses an unset notes folder ([fa3f6ed](https://github.com/orwa-mahmoud/nightshift/commit/fa3f6edd218ee0b3a4999645ebf9c56b9ecded48))
* Schedule refuses when the work target cannot be resolved ([5ff4971](https://github.com/orwa-mahmoud/nightshift/commit/5ff49712014248c7b842b1043cb6aad80fd173f2))
* send Quality cuts through the Hunt work-order file ([f267324](https://github.com/orwa-mahmoud/nightshift/commit/f267324564ae7c413d747f7360024147b409d1d4))
* skip a symlink child git repo when proposing work mode ([8035762](https://github.com/orwa-mahmoud/nightshift/commit/8035762399e0f4c34f18c0eff7e6b25ca9c55502))
* skip a symlink shift-session in watchmen and session-end ([f48af51](https://github.com/orwa-mahmoud/nightshift/commit/f48af511e8ce720e80140d029dc178f94c1c0125))
* skip Automatic Hunt entries the work target cannot support ([0d9445c](https://github.com/orwa-mahmoud/nightshift/commit/0d9445cced08d0a80a74ed6356b9df59185cc1b8))
* skip coverage hunt in artifact mode ([6f1d459](https://github.com/orwa-mahmoud/nightshift/commit/6f1d4595bde1502119cb930cbfd152159d199ac6))
* skip defect hunt in artifact mode ([238344c](https://github.com/orwa-mahmoud/nightshift/commit/238344c7fc578a00fa73264df074d36586871200))
* skip documentation drift in artifact mode ([a06a0ed](https://github.com/orwa-mahmoud/nightshift/commit/a06a0ed164f949dd87f14fc3552b37a3b0de8183))
* skip empty dated folders when nothing copies ([45cac1a](https://github.com/orwa-mahmoud/nightshift/commit/45cac1a3b37dc08a1c889fb41cf9e5602b3988e8))
* skip Quality entries the work target cannot support ([7b2d6eb](https://github.com/orwa-mahmoud/nightshift/commit/7b2d6eb1cff300058a066b00007dd1b54c283e2f))
* skip symlink dated archive dirs at retention listing ([b9adc46](https://github.com/orwa-mahmoud/nightshift/commit/b9adc4661f3252b5c46944a33abc8856cffe7a94))
* skip symlink files in Windows receipt count ([6781bdd](https://github.com/orwa-mahmoud/nightshift/commit/6781bdda90598993635fcdd1eca272c84e525da3))
* skip symlink punch-lists in Windows archive retention ([b21d577](https://github.com/orwa-mahmoud/nightshift/commit/b21d577a36b54d207b97f0e01e2f07c908b28ebd))
* skip the GitHub issue hunt in artifact mode ([5d6c085](https://github.com/orwa-mahmoud/nightshift/commit/5d6c0850bbc354fdc52d58a753a189fdd35cf211))
* skip TODO and FIXME debt in artifact mode ([09cbaff](https://github.com/orwa-mahmoud/nightshift/commit/09cbaff61b1fc8e29d6d34fbbf82a37214c0c4b1))
* skip tooling quality-debt catalog entries in artifact mode ([46fb925](https://github.com/orwa-mahmoud/nightshift/commit/46fb92539304b76e20dfca3db819cbce8c84c0fe))
* Start refuses to arm an unset notes folder ([2daff15](https://github.com/orwa-mahmoud/nightshift/commit/2daff1581e8424e6e4ab4461620d54b6dafadb5a))
* stop Windows import-issues from eating issue URLs as -Repo ([295689a](https://github.com/orwa-mahmoud/nightshift/commit/295689a9529739c715836d9304a4c3973fc228fa))
* treat a symlink deadline as not passed ([6851eeb](https://github.com/orwa-mahmoud/nightshift/commit/6851eebba0feba2842b790a473bf75751e656b39))
* treat a symlink ended marker as not a clock-out ([83cd676](https://github.com/orwa-mahmoud/nightshift/commit/83cd676045a8863657d394490e43c42eb3672e50))
* treat a symlink notified marker as not a prior whistle ([3ab26c2](https://github.com/orwa-mahmoud/nightshift/commit/3ab26c2a5da13a1834d040c0d63480913a08dcde))
* treat a symlink session-end as not a clean exit ([5bf1d79](https://github.com/orwa-mahmoud/nightshift/commit/5bf1d7966329ee8e0863e4423f6f1fc56baa1aa7))
* treat a symlink shift-session as not a recorded session ([5ab3e26](https://github.com/orwa-mahmoud/nightshift/commit/5ab3e26a0c1f11dfb59392019db753da7ac5f128))
* treat a symlink stall as not a stall count ([a613f8b](https://github.com/orwa-mahmoud/nightshift/commit/a613f8bdfb565b342446eebbb71b2b28a003e426))
* treat a symlink watchman pidfile as not a live owner ([66edf0d](https://github.com/orwa-mahmoud/nightshift/commit/66edf0d30e6be44803468640657c60ed4e7ee0d1))
* treat a symlink work-mode file as malformed ([5123fbb](https://github.com/orwa-mahmoud/nightshift/commit/5123fbbf87bbacc4b0f2e18d0acfa54f76bceb0b))
* treat a symlink work-target file as unreadable ([c43172e](https://github.com/orwa-mahmoud/nightshift/commit/c43172e7a16fdb15b27b441cd48f3759e8596143))
* unblock bats pins and Windows CI parse/bind failures ([aea6465](https://github.com/orwa-mahmoud/nightshift/commit/aea64656bc7b6d9320a21f988bc48861843a77d6))
* warn on empty punch list in Windows schedule generate ([3357fce](https://github.com/orwa-mahmoud/nightshift/commit/3357fce8e8d962a6efacc581ebe851195a4f3a76))
* warn when the artifact receipts path is unusable ([8d3b469](https://github.com/orwa-mahmoud/nightshift/commit/8d3b46943b10950131ccc42a2fa7c79dad387ba6))
* Windows setup refuses a notes folder before scaffolding ([bd7511f](https://github.com/orwa-mahmoud/nightshift/commit/bd7511f4d0850d02ca8e3a0164a0b93f3cf1171f))
* Windows setup refuses default repository on a notes folder ([519e0c3](https://github.com/orwa-mahmoud/nightshift/commit/519e0c3dbf7381d6da3dbd95076ee2539d7fefa3))
* write Hunt and Start deadlines as UNIX epochs ([f54643d](https://github.com/orwa-mahmoud/nightshift/commit/f54643d0371492e09ab928093eb0cdb9b06db4c9))

## [0.14.5](https://github.com/orwa-mahmoud/nightshift/compare/v0.14.4...v0.14.5) (2026-08-26)


### Bug Fixes

* **hooks:** classify the session host from its transcript path ([07f52e4](https://github.com/orwa-mahmoud/nightshift/commit/07f52e493a0c681952cc01511ac7653be655fe67))

## [0.14.4](https://github.com/orwa-mahmoud/nightshift/compare/v0.14.3...v0.14.4) (2026-08-23)


### Bug Fixes

* clarify persistent workspace guidance ([629e3b3](https://github.com/orwa-mahmoud/nightshift/commit/629e3b32d873322903de665079b5ee17d2eca0b9))

## [0.14.3](https://github.com/orwa-mahmoud/nightshift/compare/v0.14.2...v0.14.3) (2026-08-19)


### Bug Fixes

* stop treating the process-lease id as a secret ([6eb196d](https://github.com/orwa-mahmoud/nightshift/commit/6eb196df2d814ecff2da0b2333672158c5d68c15))

## [0.14.2](https://github.com/orwa-mahmoud/nightshift/compare/v0.14.1...v0.14.2) (2026-08-19)


### Bug Fixes

* qualify Nightshift paths and pair native Windows helpers ([7232b3d](https://github.com/orwa-mahmoud/nightshift/commit/7232b3db49987eef200bb40e4c1e9887c336ba66))

## [0.14.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.14.0...v0.14.1) (2026-08-18)


### Bug Fixes

* **hardhat:** check Git paths for protectedDirs ([f1f3d26](https://github.com/orwa-mahmoud/nightshift/commit/f1f3d2675104aa896ac19693cdc40dfc6898c5df))
* **hardhat:** inspect the commit Git would write ([a84c225](https://github.com/orwa-mahmoud/nightshift/commit/a84c2257afb5ae0b02f52564dbf5258ccfdb8636))
* **hardhat:** protect armed-shift control files ([bc2e047](https://github.com/orwa-mahmoud/nightshift/commit/bc2e04712c536625d0dc17b20027f9e159a402e9))

## [0.14.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.13.1...v0.14.0) (2026-08-18)


### Features

* **compatibility:** verify remote development environments ([4051f7c](https://github.com/orwa-mahmoud/nightshift/commit/4051f7cd579f0ab25a1e645b8ab4432b6ed9b7f6))
* **recovery:** fence concurrent shift processes ([3efbac8](https://github.com/orwa-mahmoud/nightshift/commit/3efbac87f0f25a3d66e8339f405fb39f9b0eab65))
* **windows:** add native runtime support ([7d80a66](https://github.com/orwa-mahmoud/nightshift/commit/7d80a664ece3592910699b28b233968d9c1f829e))


### Bug Fixes

* share shift ownership and close review gaps ([e3643e9](https://github.com/orwa-mahmoud/nightshift/commit/e3643e9730013dd4dfc026cd53adf1c1885c0290))
* **skills:** align host roots and shift lifecycle ([46287d1](https://github.com/orwa-mahmoud/nightshift/commit/46287d1ccc3b1ebfb337440c362d82ce5ab3978c))

## [0.13.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.13.0...v0.13.1) (2026-08-15)


### Bug Fixes

* preserve the directory subtitle in uploads ([c230e7d](https://github.com/orwa-mahmoud/nightshift/commit/c230e7d9c0eacb98041bca47ddd551363e158f7e))

## [0.13.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.12.0...v0.13.0) (2026-08-15)


### Features

* **shifts:** add custom timed owner walkthroughs ([4e484ed](https://github.com/orwa-mahmoud/nightshift/commit/4e484edc8ac5e4bdc88aaa7a04baa25cae1ffcf8))

## [0.12.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.11.0...v0.12.0) (2026-08-14)


### Features

* **archive:** add explicit history retention ([1e4cc4f](https://github.com/orwa-mahmoud/nightshift/commit/1e4cc4fa2c6647a1cc56935e49cef2fbb7b6f92b))
* **catalog:** add GitHub issue hunts ([c2257d7](https://github.com/orwa-mahmoud/nightshift/commit/c2257d72a94c330673cc8ab3472e1f5e3c35784a))
* **doctor:** export redacted support bundles ([f63deb8](https://github.com/orwa-mahmoud/nightshift/commit/f63deb84eb144a8fc5ea4378ef236f65bc4a3539))
* **github:** stage selected issues for shifts ([c182ef2](https://github.com/orwa-mahmoud/nightshift/commit/c182ef2cb8d9b2f07d12d6193e3266876c5d29b0))
* **rules:** add opt-in local profiles ([d2ddbe7](https://github.com/orwa-mahmoud/nightshift/commit/d2ddbe7ba9edd6cb57fec4e52c9777b9f1a222aa))
* **schedule:** generate systemd user timers ([7c6a010](https://github.com/orwa-mahmoud/nightshift/commit/7c6a010f74d2d522bad1e93006e4c24519c45def))
* **state:** version Nightshift workspaces ([45cfeb9](https://github.com/orwa-mahmoud/nightshift/commit/45cfeb98a4dab19ca0054e65c6ea7f55d1c8e316))


### Bug Fixes

* **ci:** align Linux portability checks ([9162265](https://github.com/orwa-mahmoud/nightshift/commit/9162265736f3117e0fa0381b433a33122fb4de22))
* **ci:** harden Linux runtime portability ([2c47003](https://github.com/orwa-mahmoud/nightshift/commit/2c470031c03c1c73a8039e802aefbc72d592db18))
* **github:** roll back partial queue promotion ([f090099](https://github.com/orwa-mahmoud/nightshift/commit/f090099425a10b87dbafe391a9c1f0fb60fc71b1))
* **recovery:** support minimal process environments ([4391c1f](https://github.com/orwa-mahmoud/nightshift/commit/4391c1f773ba35769ade9d89c131651aa5cda4e2))

## [0.11.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.10.0...v0.11.0) (2026-08-14)


### Features

* **catalog:** add accessibility repair shift ([aa1c0e4](https://github.com/orwa-mahmoud/nightshift/commit/aa1c0e454339cddf0e620e978087e4112a39900a))
* **catalog:** add API contract drift shift ([8c12b05](https://github.com/orwa-mahmoud/nightshift/commit/8c12b0545bbb3491b9e66ffc2965d62dda212fd4))
* **catalog:** add dead-code cleanup shift ([410bd66](https://github.com/orwa-mahmoud/nightshift/commit/410bd66e6dce250e93ff04012b9c37d9a9326c34))
* **catalog:** add flaky-test repair shift ([f289d53](https://github.com/orwa-mahmoud/nightshift/commit/f289d5332b0999e2c1b11a05dc1c08fd5735296e))
* **catalog:** add localization parity shift ([323d21f](https://github.com/orwa-mahmoud/nightshift/commit/323d21fff370902a838425e7c9ed8968bf6fc79c))
* **catalog:** add TODO debt shift ([593ea7b](https://github.com/orwa-mahmoud/nightshift/commit/593ea7bd380ffafeb5ef03b8a8f508147cf70049))
* **shifts:** add guided and automatic execution modes ([52946d1](https://github.com/orwa-mahmoud/nightshift/commit/52946d1d946774cf149294cca173c0ffea4584c5))

## [0.10.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.9.4...v0.10.0) (2026-08-14)


### Features

* **catalog:** add a CI warning cleanup shift ([c26b6b0](https://github.com/orwa-mahmoud/nightshift/commit/c26b6b0821fadaf8c4c1371d34a37cef389192b8))
* **catalog:** add a documentation drift shift ([3ae803b](https://github.com/orwa-mahmoud/nightshift/commit/3ae803b4e79ff95ff6b608ba15bd26268abbb4a6))
* **community:** add a catalog shift proposal form ([ce24c61](https://github.com/orwa-mahmoud/nightshift/commit/ce24c61e03491fc6459388a09da89601167ccc24))
* **community:** add a safe failed-shift report form ([20681e1](https://github.com/orwa-mahmoud/nightshift/commit/20681e12596355a78f524e70c8218a4018e3d529))
* **config:** add a schema for Nightshift rules ([0b22de5](https://github.com/orwa-mahmoud/nightshift/commit/0b22de58d636a54cd78c190a7289486f2e4cb81a))
* **diagnostics:** add a read-only Nightshift Doctor ([28c22eb](https://github.com/orwa-mahmoud/nightshift/commit/28c22eb075aea62e2dcc1b63fb4ea7f00ae1f66a))
* harden Nightshift diagnostics and cross-host reliability ([#92](https://github.com/orwa-mahmoud/nightshift/issues/92)) ([08e3263](https://github.com/orwa-mahmoud/nightshift/commit/08e32636f3843ee6116f37f668837ea4f20a2fa1))
* **recovery:** expose reason-coded watchman outcomes ([16bc18d](https://github.com/orwa-mahmoud/nightshift/commit/16bc18d5f36567aa2b47e4e4b79220df4505f71a))
* **schedule:** add a no-install preflight check ([e0f3b83](https://github.com/orwa-mahmoud/nightshift/commit/e0f3b8300d53f6500b53b5dc27b57e00171a1fb8))


### Bug Fixes

* **codex:** reject non-resumable session identities ([1227a01](https://github.com/orwa-mahmoud/nightshift/commit/1227a01b6f6275f8ef72dc1016637a296510ead3))
* **runtime:** close shift review gaps ([e530363](https://github.com/orwa-mahmoud/nightshift/commit/e530363e0d5e1bf39224ae4fb37288998190222b))

## [0.9.4](https://github.com/orwa-mahmoud/nightshift/compare/v0.9.3...v0.9.4) (2026-08-13)


### Bug Fixes

* **codex:** park native user questions during shifts ([a058e36](https://github.com/orwa-mahmoud/nightshift/commit/a058e369f849fef7f23223646ded38cdfdea0f1c))
* **codex:** park native user questions during shifts ([#58](https://github.com/orwa-mahmoud/nightshift/issues/58)) ([a39626e](https://github.com/orwa-mahmoud/nightshift/commit/a39626e1eee5433749492f9b7e64fa4c8086e32d))

## [0.9.3](https://github.com/orwa-mahmoud/nightshift/compare/v0.9.2...v0.9.3) (2026-08-12)


### Bug Fixes

* **state:** align remaining active-shift checks ([7108184](https://github.com/orwa-mahmoud/nightshift/commit/7108184233697097c4f70eabfbfc3999e0dcc593))
* **workspace:** link tasks to authoritative shift state ([a3a1992](https://github.com/orwa-mahmoud/nightshift/commit/a3a19927bd7fd53371a653df8594d670d31e5423))
* **workspace:** reject ambiguous link files ([13235d6](https://github.com/orwa-mahmoud/nightshift/commit/13235d6a219ea1b4d373f9b43277c02a070d0b04))

## [0.9.2](https://github.com/orwa-mahmoud/nightshift/compare/v0.9.1...v0.9.2) (2026-08-12)


### Bug Fixes

* harden Nightshift across Claude Code and Codex ([#53](https://github.com/orwa-mahmoud/nightshift/issues/53)) ([2ebfce5](https://github.com/orwa-mahmoud/nightshift/commit/2ebfce5ceaa2b3daf7f803e2c49a9887b4762ebb))
* **hardhat:** align active-shift detection across hosts ([0374ac8](https://github.com/orwa-mahmoud/nightshift/commit/0374ac876fb66706da67fa33cd1622ce76f9f67c))
* **schedule:** safely encode generated cron and launchd paths ([e713d3c](https://github.com/orwa-mahmoud/nightshift/commit/e713d3c1ee8a696d4a7b8ebfaba46410ec433e55))
* **session:** always record the Claude host in shift identity ([bdfb0aa](https://github.com/orwa-mahmoud/nightshift/commit/bdfb0aaad57369e9f2eceb9be17efef31da0f0af))
* **setup:** resolve a single repository inside parent workspaces ([20424b1](https://github.com/orwa-mahmoud/nightshift/commit/20424b1432bc55f2e06be75d2c4a4cfbedacb031))
* **skills:** clarify state-file roles across model workflows ([6ef7014](https://github.com/orwa-mahmoud/nightshift/commit/6ef701409774d2dc4eff5c3186fa6f785b875f55))
* **test:** measure coverage from current plugin paths ([0a3e6f7](https://github.com/orwa-mahmoud/nightshift/commit/0a3e6f7742ebf1a1342b75e47a1b9b5063a891e1))

## [0.9.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.9.0...v0.9.1) (2026-08-12)


### Bug Fixes

* redirect temporary ChatGPT workspaces ([809c906](https://github.com/orwa-mahmoud/nightshift/commit/809c9066288a5f2d5c397d05d88e27c3fce20970))

## [0.9.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.8.1...v0.9.0) (2026-08-12)


### Features

* add evidence-backed product evolution to the ready-made hunt catalog
* preserve active opportunity progress across compaction and resumed sessions
* integrate product research and opportunity tracking with setup, status, and archive
* make Codex a first-class host alongside Claude Code ([7f62a2d](https://github.com/orwa-mahmoud/nightshift/commit/7f62a2dd1e59f1653b363191c1d9d7d3afad3a12))

## [0.8.1](https://github.com/orwa-mahmoud/nightshift/compare/v0.8.0...v0.8.1) (2026-08-05)


### Bug Fixes

* Codex packaging and host wording catch up to the release ([a1ab3a1](https://github.com/orwa-mahmoud/nightshift/commit/a1ab3a1fb5063c86051f13641d2d5ac9ab1afa93))

## [0.8.0](https://github.com/orwa-mahmoud/nightshift/compare/v0.7.4...v0.8.0) (2026-08-05)

nightshift runs on OpenAI Codex. One package, a manifest per host, and the same night either
way — the gate, the guards, the skills, the scheduler, and the watchman.

### Features

* the Codex clock-out gate and hardhat enforce the same shift — Claude's decisions behind Codex's own hook wiring, verified in a live session ([2bac060](https://github.com/orwa-mahmoud/nightshift/commit/2bac06066a4a72b2a6ce13e7ab1e89935ab77450))
* the night watchman works Codex shifts — a killed session is revived into its own conversation and the list is finished with nobody attached, verified with a live SIGKILL mid-shift ([fc3510f](https://github.com/orwa-mahmoud/nightshift/commit/fc3510f2b0ae6437763bb70467f327237b9852cb))
* the shift record names its host, so each watchman minds only its own shifts ([19d619f](https://github.com/orwa-mahmoud/nightshift/commit/19d619f18f451cd57e90b39d2ef9c9ee637d7f47))
* the skills speak both hosts — permissions, liveness and the watchman step fork per host, and the schedule generator takes `--agent` so one entry serves either runner ([349bfed](https://github.com/orwa-mahmoud/nightshift/commit/349bfedc775aab94364f92136de75f357428f7e6))
* Codex install is advertised: the `.agents` marketplace entry and the README's `codex plugin` commands ([e52c18a](https://github.com/orwa-mahmoud/nightshift/commit/e52c18a29b1238f4562eda3ea121bd8cdc2ce598))

Unattended Codex runs that commit use the `danger-full-access` sandbox — `workspace-write`
blocks `git commit`. nightshift's guards hold in every mode. A Codex session alive at an API
error is stood by, not revived.

## v0.7.4 — the plugin is a subdirectory

The plugin ships from `plugin/`. Tests, CI workflows and the README's screenshots no longer
install with it: an install is 216 KB, down from 876 KB.

## v0.7.3 — a shift is a file

Catalog entries live one per file in `skills/nightshift/references/shifts/`, and
`/nightshift:hunt` lists that directory rather than reading a single page. Adding a shift is two
new files — the entry and its test — with no edit to anything shared, so two people can contribute
one the same week without meeting in a diff. The structural rules glob the directory, so a new
entry is checked the moment it lands: its title declares its ending, and it carries a pasteable
item, a Verify line and a stated ending condition.

Two entries join the catalog, both finite, both working from a list the project's own tooling
produces:

- **Dependency upgrade sweep** — direct dependencies brought current one at a time, patches before
  majors, each behind the item gate and its own commit. The release notes are the work: a version
  bump that compiles is not an upgrade. A major that sprawls past a bounded attempt is reverted
  clean and parked, because a half-migrated major leaves the tree worse than the old version did.
  Prereleases are refused, and the lockfile, the package manager and the runtime version are the
  owner's.
- **Vulnerability sweep** — advisories cleared critical-first, so an interrupted night cleared what
  mattered. It never downgrades to satisfy an advisory and never adds a suppression: where the only
  offered fix is an older version, or the advisory sits in a transitive dependency, it parks the
  decision with the link and the severity.

## v0.7.2 — a shift starts when you start it

`/nightshift:start` is what puts a session on shift. It writes `.nightshift/.shift-armed`, and
until that marker exists the punch list is an ordinary to-do file — the clock-out gate holds
nobody, hardhat's guards apply to no one, and a session that writes items while planning still
stops freely. Every way in already runs start: interactively, from the scheduler's
`claude -p '/nightshift:start'`, and through a revival that re-claims the record it left behind.

- **The gate binds the session start hands it.** The hooks read the shift record; they no longer
  create one, so the shift is never inherited by whichever session happens to trip a hook first.
  Ending a shift disarms the site, so the guards leave with the night that needed them.
- **Boxes count under the `## Items` heading only.** A checkbox anywhere above it is contract
  prose — an owner's note, an example — and holds nothing. The watchman counts the same range as
  the gate, so the two can't disagree about whether work remains.
- **The contract names the Items list without repeating its heading**, leaving one `## Items` in
  the file for anything that splits on it.
- **Every path that starts a shift arms it** — `/nightshift:hunt` answering *now* and
  `/nightshift:quality` answering *fix now* both begin the shift where they stand, so both write
  the marker. A stop-work order disarms the site whether or not a list survived to summarise.
- **`/nightshift:status` says whether a shift is running**, rather than leaving open boxes to imply
  it, and counts the same range the gate does.
- Fifteen tests cover the arming boundary from both sides.

## v0.7.1 — the site is where the owner put it

Every skill resolves `.nightshift/` and `.claude/` against `$CLAUDE_PROJECT_DIR`, so the site stays
the site no matter where a shell has wandered. The working directory persists between commands and
follows gates, builds, and stack detection into the code repo; on the recommended layout — the code
repo a level below the project root — anything written relative to it lands in the repo instead of
the site.

- **Permissions reach the project.** `/nightshift:setup` writes
  `$CLAUDE_PROJECT_DIR/.claude/settings.local.json`, the file a headless revival inherits. A copy
  anywhere else grants the project nothing, and the night finds out at its first prompt.
- **Scaffolding, rules, gates, and the receipts repo are placed by path, not by proximity.** The
  receipts repo is created with `git -C`, since `git init` follows the working directory too.
- Six tests hold the rule across every skill, including ones not written yet.

## v0.7.0 — one place composes work, one place starts it

`/nightshift:start` asks nothing. Everything it needs was decided when the work was composed, so
the same command serves an interactive start, a headless revival, and a scheduled one. That single
property is what makes an unattended night schedulable at all, and it is why the ready shifts
moved: a command that prompts cannot run while its owner sleeps.

- **`/nightshift:hunt` composes the shift.** It offers the whole catalog rather than three fixed
  presets, takes more than one entry per night, asks for hours only where the ending needs them,
  and takes one free-text answer for scope — *"only `packages/api/`"*, *"use the in-memory test
  harness"* — added as its own bullet beneath the entry's contract, never in place of it. The
  assembled shift is shown exactly as it will be written before anything is armed, and answering
  *now* starts it there — no second command to type.
- **`/nightshift:quality` closes the same way.** After the read-only scan it offers three answers:
  **fix now**, which writes the items and starts the shift; **draft for later**, which stages them
  on the drafting table and arms nothing; or **ignore**. The punch list is written on nothing but
  an explicit *fix now* — an open box arms the gate for the current session, so the box and the
  start belong together or neither happens.
- **`/nightshift:start` executes what it finds.** With open items in the punch list it asks
  nothing and promotes nothing — parked orders and drafts stay where the owner left them, and the
  list is the shift exactly as written. Only when the punch list is empty does it speak: it shows
  what is parked and asks which to work. A cut is a move, never a copy, so an item never exists in
  two files. The deadline is read rather than requested, a spent one is swept as a leftover while
  one still in the future survives as tonight's plan, and an open-ended walkthrough with no clock
  is refused rather than started.
- **The shift catalog is the contribution surface.** `shift-catalog.md` gains a finite entry,
  *clear quality debt*, beside the three open-ended hunts, and `catalog-recipe.md` states what a
  new entry must declare: its ending, how it discovers work, its definition of done, what it will
  never do, its verification, and the stacks it supports. Entries are markdown; they touch no
  hooks, so the catalog can grow without the product growing.
- **`/nightshift:schedule` — the scheduler nightshift will not become.** It checks what an owner
  would otherwise discover at 4am — that work is actually queued in the punch list, that headless
  permissions will not stall the run, that nothing is registered twice — then prints the launchd
  plist or crontab line for the project and the single command that installs it. It registers
  nothing itself, because waiting for a clock stays the operating system's job: a process that
  sleeps for hours dies to a closed lid.
  Underneath it, `adapters/schedule.sh` is plain shell that spends no model tokens and needs no
  session. That is not an implementation detail — the moment an owner most wants to schedule a run
  is the moment their quota is gone, and a slash command is read by the model. The README documents
  the script directly for exactly that day. It refuses a second entry where one exists (two
  scheduled starts on one punch list is two agents on one shift), identifies a project by path
  rather than folder name so two checkouts named `api` never collide, and says plainly that a
  sleeping machine runs nothing.
- **foreman is removed.** It existed because Claude Code was once the only agent with hooks; Cursor,
  Codex and Kimi now ship lifecycle hooks of their own, so a generic outer loop is the weakest
  possible way to serve any of them. nightshift extends Claude Code through Claude Code's own
  extension points, and the README and CONTRIBUTING now say so as a scope rule: no schedulers, no
  dashboards, no second install channel.

## v0.6.1 — one copy

The rules file is the config, and it lives with everything else nightshift owns:
`.nightshift/rules.json`, copied as-is from the shipped template by setup, read by the hooks
directly on every tool call — an owner's edit applies from the very next action, nothing is
synced into settings, nothing needs a restart, and deleting `.nightshift/` removes all of
nightshift, rules included. Env vars of the matching names remain session-start overrides —
the test suite's lever and the one-off exception, never a copy to maintain.

- **The night never touches its own leash.** During a shift, the working session is denied
  the rules file — file tools and shell commands alike, the same pattern-match honesty as
  every guard here. A rule that must change mid-shift changes by the owner's hand and reads
  from the next tool call.
- **Setup migrates and cleans.** A pre-0.6.1 `.claude/nightshift-rules.json` is moved into
  `.nightshift/` (the hooks read the old home as a fallback until then), and setup offers to
  strip the `NIGHTSHIFT_*` env keys an earlier version synced. The receipts-repo question is
  asked neutrally: its default is no, and it is never presented as recommended.
- **The watchman reads its own cadence** (`watchMinutes`, `watchRetrySeconds`,
  `notifyCommand`, both revival orders) from the rules file at arm time; start no longer
  passes an interval.
- **No hidden defaults.** Every shipped value — both revival orders, the clock-out
  reinjection, the park message, the cadences — lives visibly in the template setup copies;
  the hooks carry no fallback copies. A missing or unreadable rules file fails loudly and
  closed: the gate still blocks, questions stay parked, the watchman refuses to arm — each
  naming the repair.

## v0.6.0 — the 500 night, start to finish

Start a shift, watch the very first call come back `API Error: 500`, and go to sleep anyway:
the watchman now carries that night from the first error to the morning receipts, and the
whole story — the 500, the revival, the finished work — is one conversation you open with
one click.

- **The wedge is the transcript's last word, read structurally.** Claude Code records an API
  failure as its own synthetic event, flagged `isApiErrorMessage:true`; the watchman requires
  that flag on the last conversation event before calling a live-but-quiet session wedged. An
  owner pasting an error report as a prompt, or an error the session already retried past, no
  longer reads as a wedge — if anything followed the error, somebody was there, and that
  session is not the watchman's to touch. The owner's Esc is read by the same rule: an
  interrupt is a pause only as the last conversation event — one the owner already resumed
  past is history, and a real death after that resume reads as death.
- **A 500 before first work is still the wedge.** The shift records its identity at the first
  tool call — but an outage can land before any tool runs, leaving no record. A project whose
  newest conversation ends in the host's error event now revives via `--continue`, which
  resumes that very conversation, instead of standing by all night behind "a live claude
  session in the project".
- **Session-first, and only the session.** The verdict reads the session's own signals in
  order — the owner's Esc above all, the shift's transcript, the recorded process, then the
  host's registry: `claude agents --json` listing the recorded id is the host saying alive
  (it even rescues a stale pid), and a clean roster without it is death evidence no folder
  churn can drown out. Project files never vote — a detached loop, a build, or a sync can
  neither mute the owner's Esc nor mask a dead session as alive.
- **Revival orders match what the session knows.** A resumed conversation carries its own
  context, so its order is one line: cut off, continue — the contract already lives in the
  thread, and the gate enforces the ending. The fresh-session fallback starts empty and gets
  the full pointer at the punch list. Both texts are the owner's (`revivalPrompt`,
  `freshRevivalPrompt`).
- **The morning is one click away.** A successful revival leaves a notice in
  `parking-lot.md` — the file the owner reads — with the thread's handles: `claude --resume
  <id>` for the terminal, the `cursor://` and `vscode://` deep links for the IDE panel. The
  first thing you open is the exact conversation: the error, the revival, and everything it
  finished. The one night event that needs the owner — a dead session no attempt could bring
  back — rings the morning whistle instead, once per outage.
- **Tighter cadence.** The watch interval defaults to 10 minutes (`NIGHTSHIFT_WATCH=N` still
  sets it), and a dead API never stretches the rhythm: three tries per wake, every wake,
  until the API answers.
- **The night cannot click Allow.** Setup now asks to enable `bypassPermissions` in the
  project's settings (recommended; written to `.claude/settings.local.json` so revivals
  inherit it), start warns once when no frictionless grant exists, and the README says the
  trade plainly. nightshift's guards are hooks and stay armed in every permission mode.
- **One rules file, every decision the owner's.** Setup copies a ready template to
  `.claude/nightshift-rules.json` and syncs it into the env block — clean JSON to edit, the
  escaping machine-written. It carries the per-tool denial map (`toolDeny`: your message
  per tool, an empty message lifts a rule, absent keys keep the defaults), every guard
  pattern, the stall cap and warning cadence, the watch cadence, the morning whistle, the
  watchman's revival orders, and the gate's clock-out reinjection. The env stays the enforcement surface, fixed at session start — the file is the
  owner's editor, never the agent's lever — and start warns when the file drifts from the
  running session's rules. Re-running setup after an update offers what the new template added
  — missing keys, a changed contract — and never touches the owner's words.
- **The receipts repo is opt-in.** A git repo living inside the project is not everyone's
  taste: setup now asks before `git init`-ing `.nightshift/`, and the default is no — the
  receipts remain as plain files, and the gate's snapshot commit is a no-op without the repo.
- **`/nightshift:archive` — the finished part becomes a dated record.** Ticked items move into
  `archive/<date>/shipped.md`, the journal rotates whole, snags and parked questions move only
  once they carry the owner's answer. The live files stay lean; what shipped stays on disk as
  plain dated facts. Start auto-rotates a journal past ~500 KB into the same archive.
- **The shift binds one session.** The gate holds, and the site rules govern, the recorded
  shift session alone — a second conversation in the same project chats, stops, and asks
  freely; the night is not its business unless the owner brings it. A watchman revival stays
  bound under whatever id the fallback chain gave it and re-claims the record, so the watchman
  follows the living thread. Start refuses to start a second agent beside a living one — it
  hands the owner the running thread's `claude --resume` and IDE deep link instead.
- **One writer per site.** Two sessions stopping at once could tear the stall counter, double
  the morning whistle, or collide in the receipts repo. The gate's decision tail now runs
  under a per-site lock (mkdir-based — every platform has it; a dead holder's lock is broken
  on sight, a live one is waited on, bounded), and the whistle marker is claimed with an
  exclusive create. The wait can never hang a session: an unlockable site is decided unlocked.

## v0.5.2 — strong evidence of death

The one truly harmful watchman failure is spawning a second agent beside a living one: a resumed
id APPENDS to the same session, so two writers interleave into one conversation while sharing a
working tree. v0.5.0 read liveness from project files alone — long reasoning, research, or a
25-minute test run writes none and looked dead. Revival now requires strong positive evidence of
death, never "looks stuck".

- **Liveness is a ladder.** The shift's transcript is the primary pulse — a live session streams
  every turn into it, project files or not. Project activity stays as the second rung. Then the
  process witness: the hooks record the claude ancestor's pid and start time alongside the
  session id, and the watchman checks that exact process — `kill -0` plus the start time, a pair
  no pid reuse can counterfeit. Alive with a quiet, unerrored transcript is long silent work:
  stand by. Dead is dead even while other tabs live in the project: revive. No pid recorded
  degrades to the conservative reading — any claude process working in the project stands the
  watchman by.
- **The 500 wedge is recognized, not guessed.** Claude Code writes API failures verbatim into
  the transcript ("API Error: 500 …", "529 Overloaded"). A live shift process whose quiet
  transcript ends in one is a session sitting at an errored prompt with nobody there to press
  retry — the night the watchman exists for. That combination revives; prose merely mentioning
  API errors does not match.
- **Every retry re-checks the whole ladder first.** A site that comes back to life mid-wake — or
  an owner who acts — cancels the remaining attempts. Each failed attempt re-baselines the
  sentinel, so the watchman's own error events in the transcript never read as site life.
- **The revival chain is real and logged per rung**: the recorded conversation first, `claude
  --continue` next, a fresh `claude -p` last — the morning log says exactly which recovery level
  carried the night.
- **The identity claim is atomic.** `.shift-session` is taken with an exclusive create — two
  racing first sessions cannot interleave; one record lands whole.
- **A revival's own exit is not the owner's hand on the door.** Spawned sessions carry a mark,
  and the `SessionEnd` hook stays inert for them — without it, the worker finishing (or dying on
  the API again) would write the clean-end marker under the recorded id and stand the watchman
  down mid-outage after the first revival.

## v0.5.1 — the shift knows its own session

Live dogfooding with two tabs in one project exposed the guess in v0.5.0: the watchman read "the
newest transcript" for the Esc tell and revived with `--continue`, and with a second session in
the project both could point at the wrong conversation.

- **The shift records its own identity.** Every hook receives the session id and transcript path;
  the first session to work under an active shift writes them to `.nightshift/.shift-session`,
  once. A second tab never overwrites the record.
- **The Esc tell reads the shift's own transcript** — a helper tab's interrupt proves nothing and
  is ignored. No record yet falls back to the newest transcript in the project.
- **The revival is `claude --resume <that id> -p`** — the shift's exact conversation, with
  everything it knew before the crash: hours of context, decisions, where it stood mid-item. No
  record yet means `--continue`, and the last retry of a wake still falls back to a fresh
  session.
- **The clean-exit marker is the shift's alone** — `SessionEnd` writes it only when the ending
  session matches the record, so closing an unrelated tab in the same project no longer stands
  the watchman down.
- `start` and the hunt cut clear the record with the other markers; setup gitignores it in the
  receipts repo.

## v0.5.0 — the night watchman

A Stop hook can only act inside a living session. A session killed by an API outage, a crash, or
a closed terminal fires no hooks — the punch list survived on disk, but nothing re-invoked the
agent, and the night was lost. The watchman is the outside half.

### The watchman

- `adapters/watchman.sh`, armed in the background by `/nightshift:start` and the hunt cut. It
  wakes every 20 minutes (`NIGHTSHIFT_WATCH=N` minutes; `0` disarms) and, only when boxes are
  open **and** nothing in the project has changed since the last wake, sends the conversation
  back to work.
- It stands down at every honest ending: a stop-work order, an ended shift, every box ticked, a
  spent deadline, or a clean session exit. A crash at the finish line still gets its clock-out —
  all-ticked-but-never-released and dead-past-deadline each spawn one closing run, so receipts
  and the morning whistle happen even when the session died first.
- An API outage costs a handful of logged attempts, not one per tick: 2–3 spawn tries per wake
  spaced ~30s/2m, then the interval backs off, doubling per failed wake up to 8×.
- One watchman per site (a pid file; a stale one is taken over). **Esc still means stop**:
  Claude Code records a user interrupt in the session transcript and a 500 or a crash never
  does — that is the tell. At a quiet wake the watchman reads the transcript tail: interrupt
  there, it stands by; none, it revives. Unreadable defaults to reviving — waking a paused
  session costs an apology, a lost night costs the night.
- The revival is `claude --continue -p` by default — it chains onto the **same conversation**,
  so the morning transcript is one unbroken thread in the terminal and the IDE extension alike.
  On the default agent, the last retry of a wake falls back to a fresh `claude -p`: if the
  transcript itself is what broke, `--continue` would fail every wake forever, and the punch
  list on disk is enough for a fresh session to carry on. `NIGHTSHIFT_WATCH_AGENT` overrides
  the command entirely.

### Hooks

- A `SessionEnd` hook writes `.nightshift/.session-end` when a session ends **cleanly** during an
  active shift. Crashes and kills never reach the hook — which is the tell: marker means the
  owner's hand closed the session and the watchman stands down; no marker means it died and the
  watchman revives it. `start` and the hunt cut clear the marker, re-arming the night.

## v0.4.2 — overrides the guards can't read are denied

### Guards

- A commit that relocates itself with `--git-dir` or `--work-tree` is denied whenever a commit
  guard is configured. The guards resolve `git -C <dir>` and `cd <dir> &&`, but those two flags
  point the commit past that resolution — the guard would inspect one repository while the commit
  lands in another. Unverifiable means denied, exactly like the ambiguous-repo case.
- With an expected identity configured, a commit that overrides identity on the command line —
  `-c user.email=`, `--author`, or a `GIT_AUTHOR_EMAIL`/`GIT_COMMITTER_EMAIL` prefix — is denied.
  The guard reads the repository's configuration, and with an override present that read
  describes nothing.
- The no-push recipe is now `git .*push`, so config injection (`git -c k=v push`) cannot slip
  between the words. Commit messages remain scrubbed first: a message *mentioning* a flag is not
  a use of it.

### Docs

- The fine print states what the gate re-injects: the full working standard, at every stop
  attempt, so it never decays out of context — alongside what it cannot prove.

## v0.4.1 — a page of its own

- `homepage` in both manifests points at <https://orwamahmoud.com/nightshift/>, which explains what
  the plugin does and what it deliberately does not. `repository` still points at the source, so the
  two fields no longer say the same thing.

## v0.4.0 — guards look where the commit lands

### Guards

- Commit guards inspect the repository a command names — `git -C <dir>`, `cd <dir> &&` — instead
  of the session's working directory, so a commit aimed at a sibling repo is checked where it
  lands. Where the target is genuinely ambiguous they deny rather than guess.
- The never-commit sweep widens from the index to the working tree against `HEAD` whenever a
  command stages implicitly. `git commit -a` and pathspec commits stage as they run, so the index
  alone never described them.
- Guards resolve correctly for projects under a dotted path. The child-skipping rule matched any
  hidden component anywhere in the path, which denied every commit in such a project.
- A stop-work order keeps the site rules armed. The agent works on until its next stop attempt,
  and the gate now writes `.nightshift/.ended` when it truly releases — that alone stands the
  rules down.
- An unparseable `NIGHTSHIFT_FORBIDDEN_COMMANDS` or `NIGHTSHIFT_NEVER_COMMIT_PATTERNS` is refused
  with a message instead of reading as "no match".
- `NIGHTSHIFT_PROTECTED_DIRS` matches whole path components, so `ai_docs` no longer condemns
  `ai_docs_public`, and only a commit message is blanked before matching — a forbidden command
  inside quotes is still seen.

### Shifts

- `/nightshift:start` and `/nightshift:hunt` clear the same five stale markers before anything
  writes a new deadline. A spent deadline used to end the next shift at its first stop attempt
  with nothing done; a leftover stop-work order made a hunt a no-op.
- `/nightshift:quality` puts accepted proposals on the drafting table. Writing them straight into
  the punch list armed the clock-out gate for every session in the project, including the one
  that ran the command.
- A commit in the repo below the project dir counts as progress, in the clock-out gate and in
  foreman alike — the recommended layout puts it there.
- Receipts commit with signing disabled, so a global `commit.gpgsign` cannot silently discard the
  night's record, and a failed receipts commit is logged rather than swallowed.
- `foreman.sh` rejects an option with no value instead of spinning forever on a `shift` that
  cannot move.

### Packaging and docs

- Slash commands live in `skills/`, the layout the plugin docs recommend. Invocation names are
  unchanged.
- Every guard is documented as shift-scoped, the stop-work order as landing at the next stop
  attempt, and the deadline as a whistle rather than an axe.
- Releases are tagged from the manifest version by CI, and a pull request that changes shipped
  files without bumping it fails.

## v0.3.0 — a stalled shift is held, never sent home

- A stalled shift is held and red-flagged by default instead of being clocked out; `NIGHTSHIFT_STALL_MAX=N`
  restores auto-clock-out, in the gate and the foreman loop alike.
- `/nightshift:hunt` stages the ready-made overnight jobs as work orders — the item and its hours
  park together, and the cut starts the clock.
- Hook and foreman hardening from a review pass, each finding with a test.

## v0.2.0 — nothing is blocked out of the box

- Nothing is blocked out of the box. Every safety rule became the owner's opt-in, replacing the
  built-in denials.
- `/nightshift:quality` added; the spot-check hook retired.
- CI validates the plugin and marketplace manifests on every push.

## v0.1.0 — the clock-out gate

- First release: the clock-out gate (Stop hook), hardhat (PreToolUse guard), park-don't-ask, the
  morning whistle, the nightshift skill, the punch-list/parking-lot/snag-log templates,
  stack-aware gates, `/nightshift:setup|start|status|stop`, and `adapters/foreman.sh` for other
  agent CLIs.
