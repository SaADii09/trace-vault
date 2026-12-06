/**
 * Highlight every occurrence of the given terms inside `text` with a
 * <mark> element. Used by the policy tester to emphasize matched rule
 * kinds (e.g. "denylist", "budget", "redaction") inside verdict reasons.
 * Empty terms are ignored and matches are case-insensitive.
 */
export interface HighlightedTextProps {
  text: string;
  terms: readonly string[];
}

export function HighlightedText({ text, terms }: HighlightedTextProps) {
  const cleaned = terms
    .map((term) => term.trim())
    .filter((term) => term.length > 0);

  if (cleaned.length === 0) {
    return <>{text}</>;
  }

  // Build one alternation regex, longest terms first so overlaps resolve
  // deterministically; escape regex metacharacters in the terms.
  // Note: no `g` flag — String.split with a capture group already returns
  // every matched separator verbatim, and a `g`-flagged regex would make
  // .test() stateful across iterations.
  const escaped = cleaned
    .sort((a, b) => b.length - a.length)
    .map((term) => term.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  const pattern = new RegExp(`(${escaped.join("|")})`, "i");

  const parts = text.split(pattern);
  // Matched terms get a subtle deny tint + colored ink + medium weight:
  // the "matched" affordance stays obvious even without the color channel.
  return (
    <>
      {parts.map((part, index) =>
        cleaned.some(
          (term) => term.toLowerCase() === part.toLowerCase(),
        ) ? (
          <mark
            key={index}
            className="rounded-control bg-verdict-deny/10 px-0.5 font-medium text-verdict-deny"
          >
            {part}
          </mark>
        ) : (
          <span key={index}>{part}</span>
        ),
      )}
    </>
  );
}