import type { ChatHost } from "../../../contracts/chat.js";
import type { AgentPorts } from "../../application/agents/agents-service.js";
import type { Logger, PluginLocator } from "../../application/ports.js";
import { type HostFacts, parseHostsOutput } from "../../domain/agents/hosts-output.js";
import { NsCommandError, nsRunner } from "../ns-runner.js";
import { keychain } from "./keychain.js";
import { pluginProbe } from "./plugins.js";

/** How a plugin whose `ns hosts` prints only the whole table refuses a host name. */
const REFUSED_ARGUMENT = "hosts: unknown argument";

const refusedHostArgument = (error: unknown) => error instanceof NsCommandError && error.stderr.includes(REFUSED_ARGUMENT);

/** The agents' facts from `ns hosts`, their plugins, and the keychain, wired for the agents area. */
export const agentPorts = (options: {
  readonly home: string;
  readonly plugin: PluginLocator;
  readonly logger: Logger;
}): AgentPorts => {
  const keys = keychain(options.logger);
  const plugins = pluginProbe(options.home);
  // A plugin that reads only the whole table is asked once for all the agents waiting on it.
  let wholeTable: Promise<HostFacts[]> | null = null;
  const readWholeTable = (run: ReturnType<typeof nsRunner>) => {
    wholeTable ??= run(["hosts"], { cwd: options.home })
      .then(({ stdout }) => parseHostsOutput(stdout))
      .finally(() => {
        wholeTable = null;
      });
    return wholeTable;
  };
  return {
    async readHost(host: ChatHost) {
      const located = await options.plugin.locate();
      // Without the plugin there is no `ns hosts`; the screen then offers to install the plugin.
      if (!located.installed) return null;
      const run = nsRunner(located.root);
      try {
        const { stdout } = await run(["hosts", host], { cwd: options.home });
        return parseHostsOutput(stdout).find((fact) => fact.host === host) ?? null;
      } catch (error) {
        if (!refusedHostArgument(error)) throw error;
        return (await readWholeTable(run)).find((fact) => fact.host === host) ?? null;
      }
    },
    pluginOf: (host: ChatHost) => plugins.pluginOf(host),
    canInstallPlugin: (host: ChatHost) => plugins.canInstall(host),
    installPlugin: (host: ChatHost, update: boolean) => plugins.install(host, update),
    keychainAvailable: () => keys.available(),
    readKey: (host: ChatHost) => keys.read(host),
    saveKey: (host: ChatHost, key: string) => { keys.save(host, key); },
    removeKey: (host: ChatHost) => { keys.remove(host); },
  };
};
