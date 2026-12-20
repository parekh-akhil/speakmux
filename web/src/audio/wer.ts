/**
 * Word error rate: how many words of a transcript differ from what was
 * really said, as a share of the words really said. Both texts are first
 * put in one form: Unicode NFC, lower case, punctuation (the danda included)
 * removed and spaces joined, so that two services are compared the same way.
 */

/** Splits text into the words that are compared. */
export function words(text: string): string[] {
  return text
    .normalize('NFC')
    .toLocaleLowerCase()
    .replace(/[\p{P}\p{S}]/gu, ' ')
    .split(/\s+/u)
    .filter(Boolean);
}

/** The result of comparing a transcript with the reference. */
export interface ErrorRate {
  /** Substitutions, deletions and insertions, together. */
  errors: number;
  /** Words in the reference. */
  total: number;
  /** errors / total, or null when the reference has no word. */
  rate: number | null;
}

/** Compares `hypothesis` with `reference` word by word (Levenshtein). */
export function wordErrorRate(reference: string, hypothesis: string): ErrorRate {
  const ref = words(reference);
  const hyp = words(hypothesis);
  let previous = Array.from({ length: hyp.length + 1 }, (_, index) => index);
  for (let row = 1; row <= ref.length; row += 1) {
    const current = [row];
    for (let column = 1; column <= hyp.length; column += 1) {
      const same = ref[row - 1] === hyp[column - 1];
      current.push(
        Math.min(
          (previous[column] ?? 0) + 1,
          (current[column - 1] ?? 0) + 1,
          (previous[column - 1] ?? 0) + (same ? 0 : 1),
        ),
      );
    }
    previous = current;
  }
  const errors = previous[hyp.length] ?? 0;
  return { errors, total: ref.length, rate: ref.length === 0 ? null : errors / ref.length };
}
