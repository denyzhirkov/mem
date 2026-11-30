import { Fragment, type Node as PMNode } from "@tiptap/pm/model";
import type { EditorState, Transaction } from "@tiptap/pm/state";

// Last char of a paragraph is sentence-final: . ! ? : ; … plus closing quotes/brackets.
const TERMINAL_END = /[.!?:;…]["'»”’)\]]*$/u;
const LOWERCASE_START = /^\p{Ll}/u;
const WHITESPACE_RUN = /\s+/g;

const isCode = (n: PMNode) => n.marks.some((m) => m.type.spec.code);

function tidyInline(content: Fragment): Fragment {
  const out: PMNode[] = [];
  // Start of block counts as "after a space" so leading whitespace is dropped.
  let afterSpace = true;

  content.forEach((child, _, i) => {
    if (child.type.name === "hardBreak") {
      if (!afterSpace) {
        // The space keeps the marks shared by both neighbours, so a link spanning a break stays one link.
        let next: PMNode | null = null;
        for (let j = i + 1; j < content.childCount && !next; j++) {
          const c = content.child(j);
          if (c.type.name !== "hardBreak") next = c;
        }
        const prev = out[out.length - 1];
        const marks = next ? prev.marks.filter((m) => m.isInSet(next!.marks)) : [];
        out.push(child.type.schema.text(" ", marks));
      }
      afterSpace = true;
      return;
    }
    if (!child.isText || isCode(child)) {
      out.push(child);
      afterSpace = false;
      return;
    }
    let text = child.text!.replace(WHITESPACE_RUN, " ");
    if (afterSpace && text.startsWith(" ")) text = text.slice(1);
    if (text) {
      out.push(child.type.schema.text(text, child.marks));
      afterSpace = text.endsWith(" ");
    }
  });

  while (out.length) {
    const last = out[out.length - 1];
    if (!last.isText || isCode(last) || !last.text!.endsWith(" ")) break;
    out.pop();
    const trimmed = last.text!.slice(0, -1);
    if (trimmed) out.push(last.type.schema.text(trimmed, last.marks));
  }
  return Fragment.fromArray(out);
}

const isEmptyParagraph = (n: PMNode) => n.type.name === "paragraph" && n.content.size === 0;

function mergeable(a: PMNode, b: PMNode): boolean {
  if (a.type.name !== "paragraph" || b.type.name !== "paragraph") return false;
  if (!a.content.size || !b.content.size) return false;
  const first = b.firstChild!;
  return (
    !TERMINAL_END.test(a.textContent) &&
    first.isText &&
    !isCode(first) &&
    LOWERCASE_START.test(first.text!)
  );
}

function tidyChildren(parent: PMNode, children: PMNode[]): Fragment {
  const kept = children.filter((c) => !isEmptyParagraph(c));
  let result = kept;
  if (!parent.type.validContent(Fragment.fromArray(kept)) && kept.length < children.length) {
    // Dropping every empty paragraph would be invalid (e.g. an otherwise empty list
    // item or doc): keep the first one whose presence makes the parent valid.
    result = children;
    for (let i = 0; i < children.length; i++) {
      if (!isEmptyParagraph(children[i])) continue;
      const candidate = children.filter((c, j) => !isEmptyParagraph(c) || j === i);
      if (parent.type.validContent(Fragment.fromArray(candidate))) {
        result = candidate;
        break;
      }
    }
  }

  // TrailingNode (in StarterKit) re-adds an empty paragraph after a last non-paragraph block;
  // dropping it here would make every tidy a dirty no-op, so keep exactly one.
  const lastOriginal = children[children.length - 1];
  if (
    parent.type === parent.type.schema.topNodeType &&
    lastOriginal &&
    isEmptyParagraph(lastOriginal) &&
    result.length &&
    result[result.length - 1].type.name !== "paragraph"
  ) {
    result = [...result, lastOriginal];
  }

  const merged: PMNode[] = [];
  for (const node of result) {
    const prev = merged[merged.length - 1];
    if (prev && mergeable(prev, node)) {
      const joined = prev.content
        .append(Fragment.from(node.type.schema.text(" ")))
        .append(node.content);
      merged[merged.length - 1] = prev.copy(joined);
    } else {
      merged.push(node);
    }
  }
  return Fragment.fromArray(merged);
}

function tidyNode(node: PMNode): PMNode {
  if (node.isTextblock) {
    return node.type.spec.code ? node : node.copy(tidyInline(node.content));
  }
  if (node.isLeaf || node.childCount === 0) return node;
  const children: PMNode[] = [];
  node.forEach((c) => children.push(tidyNode(c)));
  return node.copy(tidyChildren(node, children));
}

/** One transaction that tidies the whole document, or null if nothing changes. */
export function tidyTransaction(state: EditorState): Transaction | null {
  const next = tidyNode(state.doc);
  if (next.eq(state.doc)) return null;

  // Replace only the differing range so ProseMirror maps the selection through one step.
  const start = state.doc.content.findDiffStart(next.content);
  const end = state.doc.content.findDiffEnd(next.content);
  if (start === null || !end) return null;
  let { a: endA, b: endB } = end;
  const overlap = start - Math.min(endA, endB);
  if (overlap > 0) {
    endA += overlap;
    endB += overlap;
  }
  return state.tr.replace(start, endA, next.slice(start, endB));
}
