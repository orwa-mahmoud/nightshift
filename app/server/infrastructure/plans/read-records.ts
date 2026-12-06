import { readdir, readFile } from "node:fs/promises";
import { join } from "node:path";
import type { Decision, ItemAssignment, Plan } from "../../../contracts/plans.js";
import type { PlanRecords } from "../../application/plans/ports.js";
import { linkReceipt, parseDecision, parsePlan, parseWorkers, receiptItemId, type ReceiptRef, withReceipt } from "../../domain/plans/records.js";

const SKIPPED = new Set(["run", "worktrees", "helpers", ".git"]);
const TEMPLATE = ["skills", "nightshift", "references", "templates", "punch-list.md"];

const missing = (error: unknown): boolean =>
  error instanceof Error && "code" in error && (error.code === "ENOENT" || error.code === "ENOTDIR" || error.code === "EACCES");

const readText = async (path: string): Promise<string | undefined> => {
  try {
    return await readFile(path, "utf8");
  } catch (error) {
    if (missing(error)) return undefined;
    throw error;
  }
};

/** Walks `.nightshift`, skipping links and the folders that hold other checkouts or a shift's process. */
const walk = async (directory: string, relative: string, visit: (absolute: string, relative: string) => Promise<void>): Promise<void> => {
  let entries;
  try {
    entries = await readdir(directory, { withFileTypes: true });
  } catch (error) {
    if (missing(error)) return;
    throw error;
  }
  for (const entry of entries) {
    if (entry.isSymbolicLink() || SKIPPED.has(entry.name)) continue;
    const absolute = join(directory, entry.name);
    const next = relative === "" ? entry.name : `${relative}/${entry.name}`;
    if (entry.isDirectory()) await walk(absolute, next, visit);
    else if (entry.isFile() && next.endsWith(".md")) await visit(absolute, next);
  }
};

const safeName = (name: string | undefined): boolean =>
  name !== undefined && name !== "" && !name.startsWith(".") && !name.includes("/") && !name.includes("\\");

const assignmentOf = (plan: Plan | undefined, itemId: string): ItemAssignment | undefined => {
  const item = plan?.items.find((entry) => entry.id === itemId);
  if (item === undefined) return undefined;
  return { worker: item.worker, review: item.review, fallback: item.fallback };
};

export const planRecords: PlanRecords = {
  async plans(projectPath) {
    const root = join(projectPath, ".nightshift");
    const plans: { key: string; markdown: string }[] = [];
    const records = new Map<string, string>();
    await walk(root, "", async (absolute, relative) => {
      const plan = /^staging\/plans\/([^/]+)\.md$/.exec(relative);
      if (plan?.[1] !== undefined) {
        const markdown = await readText(absolute);
        if (markdown !== undefined) plans.push({ key: plan[1], markdown });
        return;
      }
      const record = /^staging\/records\/([^/]+)\.md$/.exec(relative);
      if (record?.[1] !== undefined) {
        const markdown = await readText(absolute);
        if (markdown !== undefined) records.set(record[1], markdown);
      }
    });
    return plans
      .map((plan) => parsePlan(plan.key, plan.markdown, records.get(plan.key) ?? null))
      .sort((left, right) => left.key.localeCompare(right.key));
  },

  async decisions(projectPath) {
    const root = join(projectPath, ".nightshift");
    const decisions: Decision[] = [];
    const receipts: ReceiptRef[] = [];
    await walk(root, "", async (absolute, relative) => {
      if (/(^|\/)inbox\/decisions\/[^/]+\.md$/.test(relative)) {
        const markdown = await readText(absolute);
        if (markdown === undefined) return;
        const decision = parseDecision(relative, markdown);
        if (decision !== undefined) decisions.push(decision);
        return;
      }
      if (!/\/receipts\/[^/]+\.md$/.test(relative) || relative.endsWith("/README.md")) return;
      const id = receiptItemId(relative.slice(relative.lastIndexOf("/") + 1));
      if (id !== null) receipts.push({ itemId: id, path: relative });
    });
    return decisions
      .map((decision) => withReceipt(decision, linkReceipt(decision, receipts)))
      .sort((left, right) => left.id.localeCompare(right.id));
  },

  async workers(projectPath) {
    return parseWorkers(await readText(join(projectPath, ".nightshift", "rules.json")));
  },

  async template(pluginRoot) {
    return (await readText(join(pluginRoot, ...TEMPLATE))) ?? null;
  },

  async assignment(projectPath, target) {
    if (!safeName(target.itemId)) return undefined;
    if (target.planKey !== undefined) {
      if (!safeName(target.planKey)) return undefined;
      const plans = await this.plans(projectPath);
      return assignmentOf(plans.find((plan) => plan.key === target.planKey), target.itemId);
    }
    if (target.run !== undefined) {
      if (!safeName(target.run)) return undefined;
      const markdown = await readText(join(projectPath, ".nightshift", "runs", target.run, "punch-list.md"));
      if (markdown === undefined) return undefined;
      return assignmentOf(parsePlan(target.run, markdown, null), target.itemId);
    }
    return undefined;
  },
};
