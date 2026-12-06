import type { ChatHost } from "../../../contracts/chat.js";
import type { AgentPorts } from "../../application/agents/agents-service.js";
import type { Logger, PluginLocator } from "../../application/ports.js";
import { parseHostsOutput } from "../../domain/agents/hosts-output.js";
import { nsRunner } from "../ns-runner.js";
import { keychain } from "./keychain.js";
import { pluginProbe } from "./plugins.js";

/** The agents' facts from `ns hosts`, their plugins, and the keychain, wired for the agents area. */
export const agentPorts = (options: {
  readonly home: string;
  readonly plugin: PluginLocator;
  readonly logger: Logger;
}): AgentPorts => {
  const keys = keychain(options.logger);
  const plugins = pluginProbe(options.home);
  return {
    async readHosts() {
      const located = await options.plugin.locate();
      // Without the plugin there is no `ns hosts`; the screen then offers to install the plugin.
      if (!located.installed) return [];
      const { stdout } = await nsRunner(located.root)(["hosts"], { cwd: options.home });
      return parseHostsOutput(stdout);
    },
    pluginOf: (host: ChatHost) => plugins.pluginOf(host),
    canInstallPlugin: (host: ChatHost) => plugins.canInstall(host),
    installPlugin: (host: ChatHost, update: boolean) => plugins.install(host, update),
    keychainAvailable: () => keys.available(),
    readKey: (host: ChatHost) => keys.read(host),
    saveKey: (host: ChatHost, key: string) => keys.save(host, key),
    removeKey: (host: ChatHost) => keys.remove(host),
  };
};
