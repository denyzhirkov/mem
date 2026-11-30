export type LayoutEdge = { source: number; target: number; weight: number };
export type Point = { x: number; y: number };

const MAX_STEPS = 300;
// Each step is O(n²); keep the whole layout around this many pair interactions.
const WORK_BUDGET = 3e7;

/**
 * Deterministic node positions for a small graph, in abstract units.
 * Nodes start on a circle and are relaxed with repulsion between all pairs,
 * springs along edges and a pull towards the origin — computed up front, so
 * nothing moves on screen. Same input always gives the same output.
 */
export function layoutGraph(nodeCount: number, edges: LayoutEdge[]): Point[] {
  const pos: Point[] = Array.from({ length: nodeCount }, (_, i) => {
    const angle = (i / nodeCount) * Math.PI * 2;
    return { x: Math.cos(angle) * 200, y: Math.sin(angle) * 200 };
  });
  const vel: Point[] = pos.map(() => ({ x: 0, y: 0 }));
  const steps = Math.max(30, Math.min(MAX_STEPS, Math.floor(WORK_BUDGET / (nodeCount * nodeCount || 1))));

  for (let step = 0; step < steps; step++) {
    for (let i = 0; i < nodeCount; i++) {
      vel[i].x -= pos[i].x * 0.001;
      vel[i].y -= pos[i].y * 0.001;
      for (let j = 0; j < nodeCount; j++) {
        if (i === j) continue;
        const dx = pos[i].x - pos[j].x;
        const dy = pos[i].y - pos[j].y;
        const dist = Math.sqrt(dx * dx + dy * dy) || 1;
        const force = 800 / (dist * dist);
        vel[i].x += (dx / dist) * force;
        vel[i].y += (dy / dist) * force;
      }
    }
    for (const e of edges) {
      const a = pos[e.source];
      const b = pos[e.target];
      const dx = b.x - a.x;
      const dy = b.y - a.y;
      const dist = Math.sqrt(dx * dx + dy * dy) || 1;
      const force = (dist - 100) * 0.005 * e.weight;
      vel[e.source].x += (dx / dist) * force;
      vel[e.source].y += (dy / dist) * force;
      vel[e.target].x -= (dx / dist) * force;
      vel[e.target].y -= (dy / dist) * force;
    }
    for (let i = 0; i < nodeCount; i++) {
      vel[i].x *= 0.78;
      vel[i].y *= 0.78;
      pos[i].x += vel[i].x;
      pos[i].y += vel[i].y;
    }
  }
  return pos;
}

/** Scales and centres points into a `width` × `height` box, leaving `pad` free on each side. */
export function fitPoints(points: Point[], width: number, height: number, pad: number): Point[] {
  if (points.length === 0) return [];
  const xs = points.map(p => p.x);
  const ys = points.map(p => p.y);
  const minX = Math.min(...xs);
  const minY = Math.min(...ys);
  const spanX = Math.max(...xs) - minX;
  const spanY = Math.max(...ys) - minY;
  // One scale for both axes keeps the shape; never zoom in past 1:1.
  const scale = Math.min(
    1,
    spanX > 0 ? (width - pad * 2) / spanX : 1,
    spanY > 0 ? (height - pad * 2) / spanY : 1,
  );
  return points.map(p => ({
    x: width / 2 + (p.x - minX - spanX / 2) * scale,
    y: height / 2 + (p.y - minY - spanY / 2) * scale,
  }));
}
