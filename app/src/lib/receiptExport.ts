// Saving a completed receipt or label (SPEC "Ações"): the PNG is drawn here
// and its bytes handed to `export_receipt`; the `.bin` (receipt), `.zpl` or
// `.prn` (label) comes from the backend, which
// keeps each receipt's own bytes (the command log keeps only 256 bytes per
// command). The backend opens the native save dialog. The outcome is
// reported with a toast: the file name on success, nothing when the user
// cancels the dialog, a clear message on failure.

import type { BackendSession, ExportFormat, Label, Receipt } from "./backend";
import { baseName, formatCount } from "./format";
import { i18n } from "./i18n";
import { labelPng, ReceiptTooTallError, receiptPng } from "./receipt/png";
import { toasts } from "./toast.svelte";

/** What the backend says when the id is gone (it has no error codes yet). */
const UNAVAILABLE = /no longer|not available|unavailable|not found|unknown receipt|no receipt/i;

export function saveReceipt(
  session: BackendSession | null,
  item: { id: number; receipt: Receipt },
  format: ExportFormat,
): Promise<void> {
  return save(session, item.id, format, () => receiptPng(item.receipt), "receipt");
}

export function saveLabel(
  session: BackendSession | null,
  item: { id: number; label: Label },
  format: ExportFormat,
): Promise<void> {
  return save(session, item.id, format, () => labelPng(item.label), "label");
}

function savedKind(format: ExportFormat): string {
  const t = i18n.t.receiptExport;
  const l = i18n.t.label;
  if (format === "png") return t.savedPng;
  if (format === "zpl") return l.savedZpl;
  if (format === "prn") return l.savedPrn;
  return t.savedBin;
}

async function save(
  session: BackendSession | null,
  id: number,
  format: ExportFormat,
  draw: () => Promise<Uint8Array>,
  kind: "receipt" | "label",
): Promise<void> {
  const t = i18n.t.receiptExport;
  const l = i18n.t.label;
  let png: Uint8Array | undefined;
  if (format === "png") {
    try {
      png = await draw();
    } catch (error) {
      toasts.show({
        tone: "neutral",
        title: error instanceof ReceiptTooTallError ? t.tooTall(formatCount(error.maxRows)) : t.renderFailed,
        detail: error instanceof ReceiptTooTallError ? undefined : errorText(error),
      });
      return;
    }
  }

  try {
    if (!session) throw new Error("No backend");
    const result = await session.exportReceipt(id, format, png);
    if (!result.saved) return; // Cancelled in the save dialog.
    const name = baseName(result.path);
    const folder = result.path.slice(0, Math.max(0, result.path.length - name.length - 1));
    toasts.show({
      tone: "success",
      title: t.saved(name),
      detail: [savedKind(format), folder]
        .filter(Boolean)
        .join(" · "),
      detailTitle: result.path,
    });
  } catch (error) {
    const message = errorText(error);
    const gone = UNAVAILABLE.test(message);
    toasts.show({
      tone: "neutral",
      title: kind === "label" ? (gone ? l.unavailable : l.failed) : gone ? t.unavailable : t.failed,
      detail: gone ? (kind === "label" ? l.unavailableDetail : t.unavailableDetail) : message,
    });
  }
}

/** Tauri rejects with the command's error string; anything else is stringified. */
export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}

