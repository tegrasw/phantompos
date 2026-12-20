// Display helpers for PPLB command bytes (Argox label printers).

const CR = 0x0d;
const LF = 0x0a;

/** Two-letter command names (core `src/pplb/parser.rs`); others are one letter. */
const TWO_LETTER = new Set([
  "LO", "LW", "LE", "LS", "JF", "JB", "PA", "GW", "GG", "GM", "GK", "GI",
  "FS", "FE", "FR", "FK", "FI", "EI", "EK", "ES", "UQ", "UN", "UE", "UI",
]);

/**
 * Mnemonic of a PPLB line from its bytes: the command name, e.g.
 * `A50,50,0,3,...` → "A", `LO10,20,300,4` → "LO", `; note` → ";". Blank
 * lines before the command are skipped; null for unknown lines and blank
 * lines alone (`type` is the decoded command's type).
 */
export function pplbMnemonic(bytes: ArrayLike<number>, type: string): string | null {
  if (type === "unknown" || type === "blankLines") return null;
  let i = 0;
  while (i < bytes.length && (bytes[i] === CR || bytes[i] === LF)) i++;
  const first = bytes[i];
  if (first === undefined || first < 0x21 || first > 0x7e) return null;
  const second = bytes[i + 1];
  const two = second === undefined ? "" : String.fromCharCode(first, second);
  if (TWO_LETTER.has(two)) return two;
  if (first === 0x5e && type === "unsupported") return "^ee";
  return String.fromCharCode(first);
}
