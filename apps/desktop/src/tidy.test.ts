import { describe, expect, it } from "vitest";
import { getSchema } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import { EditorState, TextSelection } from "@tiptap/pm/state";
import type { Node as PMNode } from "@tiptap/pm/model";
import { tidyTransaction } from "./tidy";

// DOM-less: schema comes from the app's StarterKit, documents are built from nodes directly.
const schema = getSchema([StarterKit]);
const n = schema.nodes;

const t = (s: string, ...marks: string[]) => schema.text(s, marks.map((m) => schema.marks[m].create()));
const br = () => n.hardBreak.create();
const p = (...c: (PMNode | string)[]) =>
  n.paragraph.create(null, c.map((x) => (typeof x === "string" ? t(x) : x)));
const h = (s: string) => n.heading.create({ level: 1 }, t(s));
const li = (...c: PMNode[]) => n.listItem.create(null, c);
const ul = (...items: PMNode[]) => n.bulletList.create(null, items);
const code = (s: string) => n.codeBlock.create(null, t(s));
const quote = (...c: PMNode[]) => n.blockquote.create(null, c);
const doc = (...c: PMNode[]) => n.doc.create(null, c);

function run(d: PMNode): PMNode | null {
  const state = EditorState.create({ doc: d });
  const tr = tidyTransaction(state);
  if (!tr) return null;
  expect(tr.steps.length).toBe(1);
  expect(() => tr.doc.check()).not.toThrow();
  return tr.doc;
}

const tidy = (d: PMNode) => run(d) ?? d;
const texts = (d: PMNode) => d.children.map((c) => c.textContent);

describe("tidyTransaction", () => {
  it("returns null when nothing to do", () => {
    expect(run(doc(p("Hello world."), h("Title"), ul(li(p("item")))))).toBeNull();
  });

  it("joins hard breaks with a single space", () => {
    const out = tidy(doc(p("one", br(), "two", br(), br(), br(), "three")));
    expect(texts(out)).toEqual(["one two three"]);
    expect(out.textContent).not.toContain("\\");
    expect(out.textContent).not.toContain("  ");
  });

  it("keeps a mark spanning a hard break as one run", () => {
    const out = tidy(doc(p(t("click", "bold"), br(), t("here", "bold"), br(), "plain")));
    const parts: string[] = [];
    out.firstChild!.forEach((c) => parts.push(`${c.text}|${c.marks.map((m) => m.type.name)}`));
    expect(parts).toEqual(["click here|bold", " plain|"]);
  });

  it("drops leading and trailing hard breaks", () => {
    expect(texts(tidy(doc(p(br(), "a", br()))))).toEqual(["a"]);
  });

  it("collapses spaces, tabs and NBSP and trims, keeping marks", () => {
    const d = doc(p("  a    b\t\tc ", t("bold  x ", "bold"), t("  y  ", "italic")));
    const out = tidy(d);
    expect(texts(out)).toEqual(["a b c bold x y"]);
    const marked: string[] = [];
    out.firstChild!.forEach((c) => marked.push(`${c.text}|${c.marks.map((m) => m.type.name)}`));
    expect(marked).toEqual(["a b c |", "bold x |bold", "y|italic"]);
  });

  it("removes leading, middle and trailing empty paragraphs", () => {
    const out = tidy(doc(p(), p("a"), p(), p("   "), p("B"), p(), p()));
    expect(texts(out)).toEqual(["a", "B"]);
  });

  describe("TrailingNode interplay", () => {
    it("returns null for a tidy doc ending in a non-paragraph plus the trailing empty paragraph", () => {
      expect(run(doc(p("Done."), ul(li(p("item"))), p()))).toBeNull();
      expect(run(doc(p("a"), h("H"), p()))).toBeNull();
      expect(run(doc(p("a"), code("x"), p()))).toBeNull();
      expect(run(doc(p("a"), quote(p("q")), p()))).toBeNull();
    });

    it("keeps one trailing empty paragraph after a list and fixes spaces", () => {
      const out = tidy(doc(p("a  b"), ul(li(p("item"))), p(), p()));
      expect(out.childCount).toBe(3);
      expect(out.child(0).textContent).toBe("a b");
      expect(out.lastChild!.type.name).toBe("paragraph");
      expect(out.lastChild!.content.size).toBe(0);
      expect(run(out)).toBeNull();
    });

    it("still drops trailing empties after a paragraph", () => {
      expect(texts(tidy(doc(p("a"), p(), p())))).toEqual(["a"]);
      expect(tidy(doc(p("a"), p(), p())).childCount).toBe(1);
    });
  });

  it("keeps one empty paragraph when everything is empty", () => {
    const out = tidy(doc(p(), p(" "), p()));
    expect(out.childCount).toBe(1);
    expect(out.firstChild!.type.name).toBe("paragraph");
    expect(run(out)).toBeNull();
  });

  it("leaves a container whose only child is an empty paragraph valid", () => {
    const d = doc(p("a"), ul(li(p())), quote(p()));
    const out = tidy(d);
    out.check();
    expect(run(out)).toBeNull();
  });

  describe("paragraph-per-line unwrap", () => {
    it("merges a lowercase continuation (Latin)", () => {
      expect(texts(tidy(doc(p("the quick brown"), p("fox jumps"))))).toEqual(["the quick brown fox jumps"]);
    });

    it("merges a lowercase continuation (Cyrillic)", () => {
      expect(texts(tidy(doc(p("Это длинное"), p("предложение без точки"))))).toEqual([
        "Это длинное предложение без точки",
      ]);
    });

    it("merges a three-line chain", () => {
      expect(texts(tidy(doc(p("a b"), p("c d"), p("e f"))))).toEqual(["a b c d e f"]);
    });

    it("stops the chain at terminal punctuation", () => {
      expect(texts(tidy(doc(p("a b"), p("c d."), p("e f"))))).toEqual(["a b c d.", "e f"]);
    });

    it.each([".", "!", "?", ":", ";", "…", '."', ".»", ".)", ".”"])(
      "does not merge after terminal %s",
      (end) => {
        expect(texts(tidy(doc(p(`done${end}`), p("next"))))).toEqual([`done${end}`, "next"]);
      },
    );

    it("does not merge when next starts uppercase or with a digit or symbol", () => {
      expect(texts(tidy(doc(p("a b"), p("Next"))))).toEqual(["a b", "Next"]);
      expect(texts(tidy(doc(p("a b"), p("Привет"))))).toEqual(["a b", "Привет"]);
      expect(texts(tidy(doc(p("a b"), p("1 next"))))).toEqual(["a b", "1 next"]);
      expect(texts(tidy(doc(p("a b"), p("#tag"))))).toEqual(["a b", "#tag"]);
    });

    it("does not merge a paragraph starting with inline code", () => {
      expect(texts(tidy(doc(p("Run this"), p(t("npm install", "code")))))).toEqual(["Run this", "npm install"]);
    });

    it("a #tag-only paragraph is not merged into, but merges with a lowercase next", () => {
      expect(texts(tidy(doc(p("#tag"), p("next"))))).toEqual(["#tag next"]);
    });

    it("does not merge into or out of headings, lists, code, quotes", () => {
      const d = doc(h("Title"), p("lower"), p("lower two"), ul(li(p("x"))), p("lower three"), code("c"), p("lower four"));
      expect(texts(tidy(d))).toEqual(["Title", "lower lower two", "x", "lower three", "c", "lower four"]);
    });

    it("does not merge paragraphs across list items or blockquote boundaries", () => {
      const out = tidy(doc(ul(li(p("a b")), li(p("c d"))), quote(p("e f")), p("g h")));
      expect(out.child(0).childCount).toBe(2);
      expect(out.child(0).child(0).textContent).toBe("a b");
      expect(out.child(0).child(1).textContent).toBe("c d");
      expect(out.childCount).toBe(3);
    });

    it("merges inside the same list item", () => {
      const out = tidy(doc(ul(li(p("a b"), p("c d")))));
      expect(out.child(0).child(0).childCount).toBe(1);
      expect(out.textContent).toBe("a b c d");
    });

    it("preserves marks across a merge", () => {
      const out = tidy(doc(p("a ", t("bold", "bold")), p("next")));
      const parts: string[] = [];
      out.firstChild!.forEach((c) => parts.push(`${c.text}|${c.marks.map((m) => m.type.name)}`));
      expect(parts).toEqual(["a |", "bold|bold", " next|"]);
    });
  });

  it("leaves code blocks and inline code byte-identical", () => {
    const src = "fn  main() {  \n\n\n\t let  a = 1; \n}";
    const d = doc(code(src), p("x ", t("  a   b  ", "code"), " y"));
    const out = tidy(d);
    expect(out.child(0).textContent).toBe(src);
    expect(out.child(1).textContent).toBe("x   a   b   y");
  });

  it("is idempotent on a mixed document", () => {
    const d = doc(
      p(),
      p("  messy   text", br(), "wrapped  "),
      p("and continued"),
      p("Ends here."),
      p(),
      p("lowercase start"),
      h("Head  ing"),
      ul(li(p("a  b"), p(), p("c d"), p("e"))),
      quote(p("q  1"), p("q 2")),
      code("  keep   me\n\n"),
      p("Привет   мир"),
      p("продолжение"),
      p(),
    );
    const once = tidy(d);
    expect(run(once)).toBeNull();
  });

  it("keeps the cursor in a sane place", () => {
    const d = doc(p("a  b"), p("lower tail"));
    const state = EditorState.create({ doc: d, selection: TextSelection.create(d, d.content.size - 1) });
    const tr = tidyTransaction(state)!;
    const next = state.apply(tr);
    expect(next.selection.anchor).toBeLessThanOrEqual(next.doc.content.size);
    expect(next.selection.$anchor.parent.isTextblock).toBe(true);
  });
});
