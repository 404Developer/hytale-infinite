// Wording for mods that aren't made for the installed Hytale.

import type { Misfit, ModFit } from "./types";

const outOfDate = ({ misfits }: ModFit) => misfits.some((m) => m.why === "older");

/** "3 mods are out of date" */
export function misfitTitle(fit: ModFit): string {
  const one = fit.misfits.length === 1;
  const who = one ? "1 mod" : `${fit.misfits.length} mods`;
  if (outOfDate(fit)) return `${who} ${one ? "is" : "are"} out of date`;
  return `${who} ${one ? "needs" : "need"} a newer Hytale`;
}

/** "3 out of date" */
export function misfitLabel(fit: ModFit): string {
  const n = fit.misfits.length;
  if (fit.play === "without") return `${n} left out`;
  if (outOfDate(fit)) return `${n} out of date`;
  return `${n} ${n === 1 ? "needs" : "need"} a newer Hytale`;
}

/** "Made for 0.7.7" */
export function misfitReason(m: Misfit): string {
  return m.why === "older" ? `Made for ${m.detail}` : `Needs ${m.detail}`;
}
