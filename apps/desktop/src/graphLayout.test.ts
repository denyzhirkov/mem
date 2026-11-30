import { describe, expect, it } from "vitest";
import { fitPoints, layoutGraph, type LayoutEdge } from "./graphLayout";

const dist = (a: { x: number; y: number }, b: { x: number; y: number }) =>
  Math.hypot(a.x - b.x, a.y - b.y);

describe("layoutGraph", () => {
  const edges: LayoutEdge[] = [
    { source: 0, target: 1, weight: 3 },
    { source: 1, target: 2, weight: 1 },
  ];

  it("is deterministic", () => {
    expect(layoutGraph(6, edges)).toEqual(layoutGraph(6, edges));
  });

  it("handles empty and single-node graphs", () => {
    expect(layoutGraph(0, [])).toEqual([]);
    const [only] = layoutGraph(1, []);
    expect(Number.isFinite(only.x) && Number.isFinite(only.y)).toBe(true);
  });

  it("keeps nodes apart and linked nodes closer than unlinked ones", () => {
    const pos = layoutGraph(6, edges);
    for (let i = 0; i < pos.length; i++) {
      for (let j = i + 1; j < pos.length; j++) {
        expect(dist(pos[i], pos[j])).toBeGreaterThan(20);
      }
    }
    expect(dist(pos[0], pos[1])).toBeLessThan(dist(pos[0], pos[4]));
  });

  it("stays finite on a larger graph", () => {
    const many: LayoutEdge[] = Array.from({ length: 150 }, (_, i) => ({ source: i, target: (i * 7 + 1) % 150, weight: 1 }))
      .filter(e => e.source !== e.target);
    for (const p of layoutGraph(150, many)) {
      expect(Number.isFinite(p.x) && Number.isFinite(p.y)).toBe(true);
    }
  });
});

describe("fitPoints", () => {
  it("keeps every point inside the padded box", () => {
    const fitted = fitPoints(layoutGraph(40, []), 300, 200, 30);
    for (const p of fitted) {
      expect(p.x).toBeGreaterThanOrEqual(30 - 1e-6);
      expect(p.x).toBeLessThanOrEqual(270 + 1e-6);
      expect(p.y).toBeGreaterThanOrEqual(30 - 1e-6);
      expect(p.y).toBeLessThanOrEqual(170 + 1e-6);
    }
  });

  it("centres a single point and does not zoom in a small graph", () => {
    expect(fitPoints([{ x: 5, y: -7 }], 300, 200, 30)).toEqual([{ x: 150, y: 100 }]);
    const [a, b] = fitPoints([{ x: 0, y: 0 }, { x: 10, y: 0 }], 300, 200, 30);
    expect(b.x - a.x).toBeCloseTo(10);
  });
});
