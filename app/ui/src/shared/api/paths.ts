/** Fills a route template such as `/api/projects/:projectId/shifts` with its values, each encoded. */
export const fillPath = (template: string, params: Readonly<Record<string, string>>): string =>
  template.replace(/:([A-Za-z]+)/g, (_match, name: string) => {
    const value = params[name];
    if (value === undefined) throw new Error(`the path ${template} needs ${name}`);
    return encodeURIComponent(value);
  });
