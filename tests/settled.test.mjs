import assert from "node:assert/strict";
import MarkdownIt from "markdown-it";
import { blocks } from "../src/lib/claude-ui/settled.ts";

const text = [
  "# Title", "", "First paragraph", "goes on.", "",
  "- one", "", "- two", "", "  still two", "",
  "After the list.", "",
  "```js", "const a = 1;", "", "not a new block", "```", "",
  "1. first", "", "2. second", "",
  "> quote", "", "> more", "",
  "| a | b |", "|---|---|", "| 1 | 2 |", "",
  "~~~~", "```", "", "inside", "~~~~", "", "The end.", "",
].join("\n");

// Nothing is lost, whatever the point the text has reached; blocks before the
// last never change once they are there.
let before = [];
for (let n = 0; n <= text.length; n++) {
  const b = blocks(text.slice(0, n));
  assert.equal(b.join(""), text.slice(0, n));
  assert.ok(b.length >= before.length, `at ${n}`);
  before.slice(0, -1).forEach((x, i) => assert.equal(b[i], x, `block ${i} changed at ${n}`));
  before = b;
}
// Rendered apart they give what the whole gives.
const md = new MarkdownIt();
assert.equal(blocks(text).map((b) => md.render(b)).join(""), md.render(text));
assert.ok(blocks(text).length >= 5);
console.log("settled: ok");
