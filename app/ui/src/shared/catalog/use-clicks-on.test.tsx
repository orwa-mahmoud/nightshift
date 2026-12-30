import { ACTION_KINDS } from "@contracts/catalog";
import { ApiError } from "@shared/api/client";
import { ERROR_CODES } from "@contracts/api";
import { act, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { ActionCatalog } from "./catalog";
import { useClicksOn } from "./use-clicks-on";

const KEY = "thing.move";

const Card = ({ id, line }: Readonly<{ id: string; line?: string }>) => {
  const { click, of } = useClicksOn("things", line);
  const { busy, waits, error, done } = of(id);
  const says = busy === null ? (error ?? (done === null ? "quiet" : "moved")) : waits ? "waits" : "moving";
  return <button type="button" onClick={() => { void click(id, KEY, { id }); }}>{`${id}: ${says}`}</button>;
};

/** A catalog whose one action ends when the test says so, thing by thing. */
const held = () => {
  const ends = new Map<string, { readonly pass: () => void; readonly fail: (why: string) => void }>();
  const catalog = new ActionCatalog();
  catalog.register({
    descriptor: { key: KEY, kind: ACTION_KINDS.write, description: "Moves a thing.", arguments: { type: "object", properties: { id: { type: "string", description: "The thing." } }, required: ["id"], additionalProperties: false } },
    run: ({ id }) => new Promise((resolve, reject) => {
      ends.set(String(id), { pass: () => { resolve({}); }, fail: (why) => { reject(new ApiError(ERROR_CODES.nsRefused, 409, "/x", undefined, why)); } });
    }),
  });
  const end = (id: string, how: "pass" | "fail" = "pass") => act(async () => { ends.get(id)?.[how]("the folder is open"); await Promise.resolve(); });
  return { catalog, end, started: () => [...ends.keys()] };
};

const press = (id: string) => userEvent.click(screen.getByRole("button", { name: new RegExp(`^${id}:`) }));

it("keeps the progress and the error of each thing apart, whichever ends first", async () => {
  const { catalog, end } = held();
  renderWithProviders(<><Card id="one" /><Card id="two" /></>, { catalog });
  await press("one");
  await press("two");
  await end("two", "fail");
  expect(await screen.findByRole("button", { name: /^two: .*the folder is open/ })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "one: moving" })).toBeInTheDocument();
  await end("one");
  expect(await screen.findByRole("button", { name: "one: moved" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^two: .*the folder is open/ })).toBeInTheDocument();
});

it("runs those of one line one after another, and says which waits", async () => {
  const { catalog, end, started } = held();
  renderWithProviders(<><Card id="one" line="p1" /><Card id="two" line="p1" /></>, { catalog });
  await press("one");
  await press("two");
  expect(await screen.findByRole("button", { name: "two: waits" })).toBeInTheDocument();
  expect(started()).toEqual(["one"]);
  await end("one", "fail");
  expect(await screen.findByRole("button", { name: "two: moving" })).toBeInTheDocument();
  await end("two");
  expect(await screen.findByRole("button", { name: "two: moved" })).toBeInTheDocument();
});
