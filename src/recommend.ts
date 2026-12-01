import { Channel, invoke } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { formatBytes } from "./format";

type Safety = "safe" | "likely-safe" | "review-first";

interface Recommendation {
  id: number; path: string; title: string; category: string; safety: Safety;
  reason: string; target: "item" | "contents"; size: number; files: number;
}
interface RecommendProgress { current: string; found: number }
interface TrashReport { moved: string[]; bytes_freed: number; failed: { path: string; error: string }[] }

const TIERS: { safety: Safety; label: string; blurb: string }[] = [
  { safety: "safe", label: "Safe", blurb: "Rebuilt automatically. Deleting these has no lasting effect." },
  { safety: "likely-safe", label: "Likely safe", blurb: "Can be re-downloaded or rebuilt, but that takes some time." },
  { safety: "review-first", label: "Review first", blurb: "May hold things you still want. Look inside before deleting." },
];

const $ = <T extends HTMLElement>(sel: string) => document.querySelector(sel) as T;
let recs: Recommendation[] = [];
const chosen = new Set<number>();

function el<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, cls?: string) {
  const e = document.createElement(tag);
  if (text !== undefined) e.textContent = text;
  if (cls) e.className = cls;
  return e;
}

function row(r: Recommendation): HTMLElement {
  const item = el("label", undefined, "rec" + (chosen.has(r.id) ? " selected" : ""));
  const box = el("input");
  box.type = "checkbox";
  box.checked = chosen.has(r.id);
  box.addEventListener("change", () => {
    box.checked ? chosen.add(r.id) : chosen.delete(r.id);
    render();
  });
  const body = el("div", undefined, "rec-body");
  const head = el("div", undefined, "rec-head");
  head.append(el("span", r.title, "rec-title"), el("span", r.category, "pill"), el("span", formatBytes(r.size), "rec-size"));
  const path = el("div", (r.target === "contents" ? "Contents of " : "") + r.path, "rec-path mono");
  path.title = r.path;
  body.append(head, path, el("div", r.reason, "rec-reason"));
  item.append(box, body);
  return item;
}

function render() {
  const list = $("#recs-list");
  list.replaceChildren();
  for (const tier of TIERS) {
    const items = recs.filter((r) => r.safety === tier.safety);
    if (!items.length) continue;
    const total = items.reduce((s, r) => s + r.size, 0);
    const section = el("section", undefined, `tier tier-${tier.safety}`);
    const h = el("h2");
    h.append(el("span", tier.label, `badge badge-${tier.safety}`), el("span", ` ${formatBytes(total)}`, "muted"));
    section.append(h, el("p", tier.blurb, "muted tier-blurb"), ...items.map(row));
    list.append(section);
  }
  const picked = recs.filter((r) => chosen.has(r.id));
  const bytes = picked.reduce((s, r) => s + r.size, 0);
  $("#recs-selection").textContent = picked.length ? `${picked.length} selected · ${formatBytes(bytes)}` : "Nothing selected";
  $<HTMLButtonElement>("#recs-trash").disabled = !picked.length;
  $("#recs-actions").hidden = !recs.length;
  $("#recs-select-safe").hidden = !recs.some((r) => r.safety === "safe");
}

async function find() {
  const btn = $<HTMLButtonElement>("#recs-find");
  btn.disabled = true;
  $("#recs-status").textContent = "Looking for things to clean up…";
  const progress = $("#recs-progress");
  progress.hidden = false;
  const onProgress = new Channel<RecommendProgress>();
  onProgress.onmessage = (p) => {
    progress.textContent = `‎${p.current}‎`;
    progress.title = p.current;
  };
  try {
    recs = await invoke<Recommendation[]>("find_recommendations", { onProgress });
    chosen.clear();
    const total = recs.reduce((s, r) => s + r.size, 0);
    $("#recs-status").textContent = recs.length
      ? `Found ${recs.length} suggestions, ${formatBytes(total)} in total.`
      : "Nothing worth cleaning up was found.";
  } catch (e) {
    $("#recs-status").textContent = `Search failed: ${e}`;
  } finally {
    progress.hidden = true;
    btn.disabled = false;
    render();
  }
}

async function trashChosen() {
  const picked = recs.filter((r) => chosen.has(r.id));
  if (!picked.length) return;
  const risky = picked.filter((r) => r.safety === "review-first");
  let message = `Move ${picked.length} selected items (${formatBytes(picked.reduce((s, r) => s + r.size, 0))}) to the Trash?`;
  if (risky.length) message += `\n\n${risky.length} of them are marked “Review first”: ${risky.map((r) => r.title).join(", ")}.`;
  const ok = await ask(message, { title: "Move to Trash", kind: risky.length ? "warning" : "info", okLabel: "Move to Trash" });
  if (!ok) return;
  const btn = $<HTMLButtonElement>("#recs-trash");
  btn.disabled = true;
  try {
    const report = await invoke<TrashReport>("trash_recommendations", { ids: picked.map((r) => r.id) });
    let status = `Moved ${report.moved.length} items to the Trash (${formatBytes(report.bytes_freed)}). Empty the Trash to free the space.`;
    if (report.failed.length) status += ` ${report.failed.length} items were skipped (in use or need admin rights).`;
    $("#recs-status").textContent = status;
    recs = recs.filter((r) => !chosen.has(r.id));
    chosen.clear();
  } catch (e) {
    $("#recs-status").textContent = `Move to Trash failed: ${e}`;
  }
  render();
}

export function initRecommendations() {
  $("#recs-find").addEventListener("click", find);
  $("#recs-trash").addEventListener("click", trashChosen);
  $("#recs-select-safe").addEventListener("click", () => {
    for (const r of recs) if (r.safety === "safe") chosen.add(r.id);
    render();
  });
}
