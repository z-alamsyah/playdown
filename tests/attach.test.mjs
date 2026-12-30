import assert from "node:assert/strict";
import { splitAttached, withFiles } from "../src/lib/claude-ui/tools.ts";

// Files of this computer go into the message by path, and come back as chips.
assert.equal(withFiles("look", []), "look");
assert.equal(withFiles("look", ["/a/b.pdf"]), "look\n\nAttached file: /a/b.pdf");
assert.equal(withFiles("", ["/a/b.pdf", "C:\\x\\c.zip"]), "Attached files: /a/b.pdf, C:\\x\\c.zip");

let s = splitAttached(withFiles("look", ["/a/b.pdf", "C:\\x\\c.zip"]));
assert.equal(s.body, "look");
assert.deepEqual(s.files.map((f) => f.name), ["b.pdf", "c.zip"]);

// Words that only look like the line stay as written.
for (const t of ["Attached file: see below", "x\n\nAttached files: /a, and more"]) {
  assert.deepEqual(splitAttached(t), { body: t, files: [] }, t);
}
