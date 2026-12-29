// A reply that is still being written, cut into blocks: all but the last are
// final, so only the last one is rendered again as text arrives.

/** Split at blank lines, but only where Markdown is sure to start afresh: not
 *  inside a code block, and not before something that can belong to what is
 *  above it (a list item, a quote, an indented line). */
export function blocks(text: string): string[] {
  const out: string[] = [];
  let fence = "";
  let blank = false;
  let from = 0;
  let at = 0;
  while (at < text.length) {
    const nl = text.indexOf("\n", at);
    const end = nl < 0 ? text.length : nl;
    const line = text.slice(at, end);
    const mark = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(line);
    // A line still being written may turn out to be a list item ("1" of "1. x").
    if (!fence && blank && nl >= 0 && line.trim() && !/^(\s|[-*+>]|\d+[.)]|\[)/.test(line)) {
      out.push(text.slice(from, at));
      from = at;
    }
    if (mark) {
      if (!fence) fence = mark[1];
      else if (mark[1][0] === fence[0] && mark[1].length >= fence.length && !mark[2].trim()) fence = "";
    }
    blank = !line.trim();
    at = end + 1;
  }
  out.push(text.slice(from));
  return out;
}
