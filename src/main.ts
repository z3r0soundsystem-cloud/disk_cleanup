import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

interface FileEntry { path: string; size: number; modified: number }
interface DuplicateGroup { size: number; hash: string; files: FileEntry[]; reclaimable: number }
interface ScanResult {
  root: string; files_scanned: number; bytes_scanned: number; errors: number;
  largest: FileEntry[]; duplicates: DuplicateGroup[]; reclaimable: number;
}

const $ = <T extends HTMLElement>(sel: string) => document.querySelector(sel) as T;

export function formatBytes(n: number): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (n >= 1024 && i < units.length - 1) { n /= 1024; i++; }
  return `${n.toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

const formatDate = (secs: number) => (secs ? new Date(secs * 1000).toLocaleDateString() : "");

function cell(text: string, cls?: string): HTMLTableCellElement {
  const td = document.createElement("td");
  td.textContent = text;
  if (cls) td.className = cls;
  return td;
}

function fileRow(f: FileEntry): HTMLTableRowElement {
  const tr = document.createElement("tr");
  tr.append(cell(formatBytes(f.size), "num"), cell(formatDate(f.modified)), cell(f.path, "path"));
  return tr;
}

function render(r: ScanResult) {
  $("#summary").textContent =
    `${r.files_scanned.toLocaleString()} files, ${formatBytes(r.bytes_scanned)} scanned. ` +
    `${r.duplicates.length} duplicate groups, ${formatBytes(r.reclaimable)} reclaimable.` +
    (r.errors ? ` ${r.errors} items could not be read.` : "");

  const dupes = $("#dupes");
  dupes.replaceChildren();
  if (!r.duplicates.length) dupes.textContent = "No duplicates found.";
  for (const g of r.duplicates) {
    const details = document.createElement("details");
    const summary = document.createElement("summary");
    summary.textContent = `${g.files.length} copies × ${formatBytes(g.size)} (save ${formatBytes(g.reclaimable)})`;
    const table = document.createElement("table");
    table.append(...g.files.map(fileRow));
    details.append(summary, table);
    dupes.append(details);
  }

  $("#largest").replaceChildren(...r.largest.map(fileRow));
  $("#results").hidden = false;
}

async function scan() {
  const path = $<HTMLInputElement>("#path").value.trim();
  if (!path) return;
  const button = $<HTMLButtonElement>("#scan");
  button.disabled = true;
  $("#status").textContent = "Scanning…";
  const started = performance.now();
  try {
    const result = await invoke<ScanResult>("scan_folder", { path });
    render(result);
    $("#status").textContent = `Done in ${((performance.now() - started) / 1000).toFixed(1)} s.`;
  } catch (e) {
    $("#status").textContent = `Scan failed: ${e}`;
  } finally {
    button.disabled = false;
  }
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
});
