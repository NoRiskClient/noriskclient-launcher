import { test } from "node:test";
import assert from "node:assert/strict";
import { splitLinks } from "../../src/lib/text-links.ts";

const links = (text: string) => splitLinks(text).filter((part) => part.isLink).map((part) => part.text);

test("web addresses are found without the punctuation around them", () => {
  assert.deepEqual(links("Schau https://norisk.gg/issues/303."), ["https://norisk.gg/issues/303"]);
  assert.deepEqual(links("(https://a.gg), http://b.gg/x?y=1&z=2#q!"), ["https://a.gg", "http://b.gg/x?y=1&z=2#q"]);
  assert.deepEqual(links("https://a.gg/wiki/Bow_(item)"), ["https://a.gg/wiki/Bow_(item)"]);
});

test("only complete web addresses become links", () => {
  for (const text of ["norisk.gg", "file:///C:/a.exe", "javascript:alert(1)", "xhttps://a.gg", "https://", "https://..."]) {
    assert.deepEqual(links(text), [], text);
  }
});

test("the parts together are the whole message", () => {
  for (const text of ["", "hallo", "a https://a.gg\nb https://... c https://b.gg.", "https://a.gg"]) {
    assert.equal(splitLinks(text).map((part) => part.text).join(""), text);
  }
});
