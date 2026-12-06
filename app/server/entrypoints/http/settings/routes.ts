import type { FastifyInstance } from "fastify";
import { ERROR_CODES, HTTP_STATUS } from "../../../../contracts/api.js";
import type { BackgroundImageType, ClientErrorReport } from "../../../../contracts/settings.js";
import { BACKGROUND_IMAGE_TYPES, BACKGROUND_MAX_BYTES, SETTINGS_PATHS } from "../../../../contracts/settings.js";
import { parseSettingsPatch } from "../../../domain/settings.js";
import type { HttpArea } from "../area.js";

const isImageType = (value: string): value is BackgroundImageType =>
  (BACKGROUND_IMAGE_TYPES as readonly string[]).includes(value);

const MAX_REPORT_FIELD = 20_000;

const parseClientError = (body: unknown): ClientErrorReport | undefined => {
  if (typeof body !== "object" || body === null) return undefined;
  const { message, stack, path } = body as Record<string, unknown>;
  if (typeof message !== "string" || typeof path !== "string" || (stack !== null && typeof stack !== "string")) return undefined;
  return { message: message.slice(0, MAX_REPORT_FIELD), stack: stack?.slice(0, MAX_REPORT_FIELD) ?? null, path: path.slice(0, 2_000) };
};

export const settingsArea: HttpArea = {
  id: "settings",
  register(app: FastifyInstance, services) {
    app.addContentTypeParser([...BACKGROUND_IMAGE_TYPES], { parseAs: "buffer", bodyLimit: BACKGROUND_MAX_BYTES }, (_request, body, done) => {
      done(null, body);
    });

    app.get(SETTINGS_PATHS.settings, async () => services.settings.read());

    app.put(SETTINGS_PATHS.settings, async (request) => services.settings.update(parseSettingsPatch(request.body)));

    app.get(SETTINGS_PATHS.background, async (_request, reply) => {
      const image = await services.settings.background();
      if (image === undefined) return reply.code(HTTP_STATUS.notFound).send({ error: ERROR_CODES.notFound });
      return reply.type(image.type).header("cache-control", "no-store").send(image.bytes);
    });

    app.put(SETTINGS_PATHS.background, async (request, reply) => {
      const type = (request.headers["content-type"] ?? "").split(";")[0]?.trim() ?? "";
      if (!isImageType(type) || !Buffer.isBuffer(request.body) || request.body.length === 0) {
        return reply.code(HTTP_STATUS.unsupportedMediaType).send({ error: ERROR_CODES.unsupportedImage });
      }
      return services.settings.setBackground({ bytes: request.body, type });
    });

    app.delete(SETTINGS_PATHS.background, async () => services.settings.removeBackground());

    // A screen that breaks reports here, so the full error lands in the terminal's log.
    app.post(SETTINGS_PATHS.clientErrors, async (request, reply) => {
      const report = parseClientError(request.body);
      if (report === undefined) return reply.code(HTTP_STATUS.badRequest).send({ error: ERROR_CODES.invalidSettings });
      request.log.error({ clientError: report }, "a screen failed in the browser");
      return reply.code(HTTP_STATUS.noContent).send();
    });
  },
};
