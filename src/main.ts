import { Channel, invoke } from "@tauri-apps/api/core";
import { ask, open } from "@tauri-apps/plugin-dialog";
import {
  extrasInGroup, fullySelectedGroups, selectedBytes, withoutPaths,
  type DuplicateGroup, type FileEntry, type ScanResult,
} from "./selection";
import { formatBytes } from "./format";
import { initRecommendations } from "./recommend";

interface ScanProgress {
  phase: "walking" | "quick-hash" | "full-hash" | "done";
  current: string; files_found: number; bytes_found: number; done: number; total: number;
}

const PHASE_LABELS: Record<ScanProgress["phase"], string> = {
  "walking": "Step 1 of 3 · Listing files",
  "quick-hash": "Step 2 of 3 · Checking for possible duplicates",
  "full-hash": "Step 3 of 3 · Confirming duplicates",
  "done": "Finishing up",
};

interface TrashReport { moved: string[]; bytes_freed: number; failed: { path: string; error: string }[] }

const MAX_GROUPS_SHOWN = 500;
const $ = <T extends HTMLElement>(sel: string) => document.querySelector(sel) as T;

let result: ScanResult | null = null;
const selected = new Set<string>();


const formatDate = (secs: number) => (secs ? new Date(secs * 1000).toLocaleDateString() : "");

function el<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, cls?: string) {
  const e = document.createElement(tag);
  if (text !== undefined) e.textContent = text;
  if (cls) e.className = cls;
  return e;
}

function button(text: string, onClick: () => void): HTMLButtonElement {
  const b = el("button", text, "small");
  b.type = "button";
  b.addEventListener("click", onClick);
  return b;
}

function fileRow(f: FileEntry): HTMLTableRowElement {
  const tr = el("tr");
  const box = el("input");
  box.type = "checkbox";
  box.checked = selected.has(f.path);
  box.addEventListener("change", () => {
    box.checked ? selected.add(f.path) : selected.delete(f.path);
    render();
  });
  const check = el("td", undefined, "check");
  check.append(box);
  tr.append(check, el("td", formatBytes(f.size), "num"), el("td", formatDate(f.modified), "date"), el("td", f.path, "path"));
  if (selected.has(f.path)) tr.classList.add("selected");
  return tr;
}

function selectExtras(groups: DuplicateGroup[], keep: "newest" | "oldest") {
  for (const g of groups) {
    for (const f of g.files) selected.delete(f.path);
    for (const p of extrasInGroup(g, keep)) selected.add(p);
  }
  render();
}

function groupView(g: DuplicateGroup, open: boolean): HTMLDetailsElement {
  const details = el("details");
  details.open = open;
  details.dataset.hash = g.hash;
  const summary = el("summary");
  const picked = g.files.filter((f) => selected.has(f.path)).length;
  summary.append(
    el("span", `${g.files.length} copies × ${formatBytes(g.size)} (save ${formatBytes(g.reclaimable)})`),
    el("span", picked ? ` · ${picked} selected` : "", picked === g.files.length ? "warn" : "muted"),
  );
  const actions = el("div", undefined, "actions");
  actions.append(
    button("Keep newest", () => selectExtras([g], "newest")),
    button("Keep oldest", () => selectExtras([g], "oldest")),
  );
  const table = el("table");
  table.append(...g.files.map(fileRow));
  details.append(summary, actions, table);
  return details;
}

function render() {
  if (!result) return;
  const r = result;
  $("#summary").textContent =
    `${r.files_scanned.toLocaleString()} files, ${formatBytes(r.bytes_scanned)} scanned. ` +
    `${r.duplicates.length} duplicate groups, ${formatBytes(r.reclaimable)} reclaimable.` +
    (r.errors ? ` ${r.errors} items could not be read.` : "");

  // Keep open/closed state of groups across re-renders.
  const openGroups = new Set(
    [...document.querySelectorAll<HTMLDetailsElement>("#dupes details[open]")].map((d) => d.dataset.hash),
  );
  const dupes = $("#dupes");
  dupes.replaceChildren();
  if (!r.duplicates.length) dupes.textContent = "No duplicates found.";
  for (const g of r.duplicates.slice(0, MAX_GROUPS_SHOWN)) dupes.append(groupView(g, openGroups.has(g.hash)));
  if (r.duplicates.length > MAX_GROUPS_SHOWN) {
    dupes.append(el("p", `Showing the ${MAX_GROUPS_SHOWN} biggest groups of ${r.duplicates.length}.`, "muted"));
  }

  $("#largest").replaceChildren(...r.largest.map(fileRow));
  $("#results").hidden = false;

  const bytes = selectedBytes(r, selected);
  $("#selection").textContent = selected.size
    ? `${selected.size} files selected · ${formatBytes(bytes)}`
    : "Nothing selected";
  $<HTMLButtonElement>("#trash").disabled = selected.size === 0;
  $("#footer").hidden = false;
}

function showProgress(p: ScanProgress) {
  const box = $("#progress");
  if (p.phase === "done") { box.hidden = true; return; }
  box.hidden = false;
  const bar = $<HTMLProgressElement>("#progress-bar");
  let detail: string;
  if (p.phase === "walking" || p.total === 0) {
    bar.removeAttribute("value"); // indeterminate
    detail = `${p.files_found.toLocaleString()} files, ${formatBytes(p.bytes_found)} found`;
  } else {
    bar.max = p.total;
    bar.value = p.done;
    const pct = Math.floor((p.done / p.total) * 100);
    detail = `${p.done.toLocaleString()} of ${p.total.toLocaleString()} files (${pct}%)`;
  }
  $("#progress-phase").textContent = `${PHASE_LABELS[p.phase]} · ${detail}`;
  const current = $("#progress-current");
  // Wrap in LTR marks so the left-truncation (direction: rtl) keeps slashes in place.
  current.textContent = p.current ? `\u200E${p.current}\u200E` : "";
  current.title = p.current;
}

async function scan() {
  const path = $<HTMLInputElement>("#path").value.trim();
  if (!path) return;
  const scanBtn = $<HTMLButtonElement>("#scan");
  scanBtn.disabled = true;
  $("#status").textContent = "Scanning…";
  const started = performance.now();
  try {
    const onProgress = new Channel<ScanProgress>();
    onProgress.onmessage = showProgress;
    result = await invoke<ScanResult>("scan_folder", { path, onProgress });
    selected.clear();
    render();
    $("#status").textContent = `Done in ${((performance.now() - started) / 1000).toFixed(1)} s.`;
  } catch (e) {
    $("#status").textContent = `Scan failed: ${e}`;
  } finally {
    $("#progress").hidden = true;
    scanBtn.disabled = false;
  }
}

async function trashSelected() {
  if (!result || !selected.size) return;
  const all = fullySelectedGroups(result.duplicates, selected);
  let message = `Move ${selected.size} files (${formatBytes(selectedBytes(result, selected))}) to the Trash?`;
  if (all.length) {
    message += `\n\nWarning: in ${all.length} duplicate group(s) every copy is selected, so no copy would be left.`;
  }
  const ok = await ask(message, { title: "Move to Trash", kind: all.length ? "warning" : "info", okLabel: "Move to Trash" });
  if (!ok) return;

  const trashBtn = $<HTMLButtonElement>("#trash");
  trashBtn.disabled = true;
  try {
    const report = await invoke<TrashReport>("move_to_trash", { paths: [...selected] });
    const moved = new Set(report.moved);
    result = withoutPaths(result, moved);
    for (const p of moved) selected.delete(p);
    let status = `Moved ${report.moved.length} files to the Trash, freeing ${formatBytes(report.bytes_freed)}.`;
    if (report.failed.length) {
      status += ` ${report.failed.length} failed: ` + report.failed.slice(0, 3).map((f) => `${f.path} (${f.error})`).join("; ");
    }
    $("#status").textContent = status;
  } catch (e) {
    $("#status").textContent = `Move to Trash failed: ${e}`;
  }
  render();
}

window.addEventListener("DOMContentLoaded", () => {
  $("#browse").addEventListener("click", async () => {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") $<HTMLInputElement>("#path").value = picked;
  });
  $("#scan-form").addEventListener("submit", (e) => {
    e.preventDefault();
    scan();
  });
  $("#select-newest").addEventListener("click", () => result && selectExtras(result.duplicates, "newest"));
  $("#clear").addEventListener("click", () => { selected.clear(); render(); });
  $("#trash").addEventListener("click", trashSelected);
  for (const tab of document.querySelectorAll<HTMLButtonElement>(".tab")) {
    tab.addEventListener("click", () => {
      for (const t of document.querySelectorAll<HTMLButtonElement>(".tab")) t.setAttribute("aria-selected", String(t === tab));
      $("#tab-files").hidden = tab.dataset.tab !== "files";
      $("#tab-recs").hidden = tab.dataset.tab !== "recs";
      document.body.classList.toggle("on-recs", tab.dataset.tab === "recs");
    });
  }
  initRecommendations();
});
