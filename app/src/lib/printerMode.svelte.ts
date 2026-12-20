// The language the virtual printer speaks, as set in the settings, and the
// names the UI gives the simulated states in it. A receipt printer has "paper
// out", "cover open" and "offline"; a label printer the same three switches
// as "no labels", "head open" and "paused", and no cash drawer. Their hints
// differ by language: ZPL answers ~HS, PPLB has no status query.

import type { PrinterLanguage } from "./backend";
import { i18n } from "./i18n";

class PrinterMode {
  /** Follows `settings.language` (set by App). */
  language = $state<PrinterLanguage>("escpos");

  /** True for a label printer. */
  get labels(): boolean {
    return this.language !== "escpos";
  }
}

export const printerMode = new PrinterMode();

function vocabulary(language: PrinterLanguage) {
  const p = i18n.t.printer;
  if (language === "escpos") return { names: p.faults, hints: p.faultHints, lower: p.faultsLower };
  const hints = language === "pplb" ? p.pplbFaultHints : p.labelFaultHints;
  return { names: p.labelFaults, hints, lower: p.labelFaultsLower };
}

/** Switch name of a state ("Paper out" / "No labels"). */
export function faultName(fault: string, language: PrinterLanguage = printerMode.language): string {
  return vocabulary(language).names[fault] ?? fault;
}

/** What the switch does ("Roll empty: reports paper end"). */
export function faultHint(fault: string, language: PrinterLanguage = printerMode.language): string {
  return vocabulary(language).hints[fault] ?? "";
}

/** Lower-case form for running text ("248 bytes not printed · no labels"). */
export function faultLower(fault: string, language: PrinterLanguage = printerMode.language): string {
  return vocabulary(language).lower[fault] ?? fault;
}
