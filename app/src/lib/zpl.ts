// Display helpers for ZPL command bytes (label printers).

const CR = 0x0d;
const LF = 0x0a;

/**
 * Mnemonic of a ZPL item from its bytes: the prefix and the two-character
 * name, e.g. `^FO50,50` → "^FO", `~HS` → "~HS". `^A` keeps its font
 * (`^ADN,36,20` → "^AD"), as the guide writes it. Line breaks before the
 * command are skipped; null for stray data and line breaks alone.
 */
export function zplMnemonic(bytes: ArrayLike<number>): string | null {
  let i = 0;
  while (i < bytes.length && (bytes[i] === CR || bytes[i] === LF)) i++;
  const prefix = bytes[i];
  if (prefix !== 0x5e && prefix !== 0x7e) return null; // ^ ~
  let name = "";
  for (let j = i + 1; j < bytes.length && name.length < 2; j++) {
    const b = bytes[j];
    if (b === CR || b === LF) continue;
    if (b < 0x21 || b > 0x7e) break;
    name += String.fromCharCode(b).toUpperCase();
  }
  return name ? String.fromCharCode(prefix) + name : String.fromCharCode(prefix);
}
