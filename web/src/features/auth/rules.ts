/** The rules of a new admin password that the page checks as it is typed. */

/** The fewest characters, as the gateway counts them. */
export const MIN_PASSWORD_CHARS = 12;

/** The most characters. */
export const MAX_PASSWORD_CHARS = 256;

/** The number of characters of `password`, counting each letter once. */
export function charCount(password: string): number {
  return [...password].length;
}
