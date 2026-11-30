import { onMount, onCleanup, createEffect } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { TagGraphData } from "../types";
import { fitPoints, layoutGraph, type LayoutEdge, type Point } from "../graphLayout";

type GraphNode = {
  name: string;
  count: number;
  x: number;
  y: number;
  // Manual offset from the computed position, set by dragging the node.
  ox: number;
  oy: number;
};

type Props = {
  onTagClick: (tag: string) => void;
  version: () => number;
};

// Room for the node circle and the label drawn under it.
const PAD = 48;

export default function TagGraph(props: Props) {
  let canvas: HTMLCanvasElement | undefined;
  let nodes: GraphNode[] = [];
  let edges: LayoutEdge[] = [];
  let layout: Point[] = [];
  let hoveredNode: GraphNode | null = null;
  // Drag state: a node moves alone, empty space moves the whole graph.
  let pan = { x: 0, y: 0 };
  let drag: { node: GraphNode | null; x: number; y: number } | null = null;
  let didDrag = false;
  let dpr = 1;
  let lw = 0;
  let lh = 0;

  async function loadData() {
    try {
      const data = await invoke<TagGraphData>("tag_graph");
      const nameToIdx = new Map(data.nodes.map((n, i) => [n.name, i]));
      edges = data.edges
        .map(e => ({
          source: nameToIdx.get(e.source) ?? -1,
          target: nameToIdx.get(e.target) ?? -1,
          weight: e.weight,
        }))
        .filter(e => e.source >= 0 && e.target >= 0);
      nodes = data.nodes.map(n => ({ name: n.name, count: n.count, x: 0, y: 0, ox: 0, oy: 0 }));
      pan = { x: 0, y: 0 };
      layout = layoutGraph(nodes.length, edges);
      hoveredNode = null;
      place();
    } catch (e) {
      console.error("tag_graph:", e);
    }
  }

  /** Fit the precomputed layout to the current canvas size and repaint. */
  function place() {
    fitPoints(layout, lw, lh, PAD).forEach((p, i) => {
      nodes[i].x = p.x + pan.x + nodes[i].ox;
      nodes[i].y = p.y + pan.y + nodes[i].oy;
    });
    draw();
  }

  function nodeRadius(count: number): number {
    return Math.max(6, Math.min(24, 4 + count * 3));
  }

  function draw() {
    const ctx = canvas!.getContext("2d")!;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, lw, lh);

    const style = getComputedStyle(document.documentElement);
    const accent = style.getPropertyValue("--accent").trim();
    const textColor = style.getPropertyValue("--text").trim();
    const dimColor = style.getPropertyValue("--text-dim").trim();
    const tagBg = style.getPropertyValue("--bg-tag").trim();
    const tagColor = style.getPropertyValue("--text-tag").trim();

    ctx.lineWidth = 1;
    for (const edge of edges) {
      const a = nodes[edge.source];
      const b = nodes[edge.target];
      ctx.strokeStyle = dimColor;
      ctx.globalAlpha = Math.min(0.15 + edge.weight * 0.1, 0.5);
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
      ctx.stroke();
    }
    ctx.globalAlpha = 1;

    for (const node of nodes) {
      const r = nodeRadius(node.count);
      const isHovered = node === hoveredNode;
      ctx.beginPath();
      ctx.arc(node.x, node.y, r, 0, Math.PI * 2);
      ctx.fillStyle = isHovered ? accent : tagBg;
      ctx.fill();
      ctx.font = `${isHovered ? "600" : "500"} ${isHovered ? 13 : 11}px Inter, system-ui, sans-serif`;
      ctx.fillStyle = isHovered ? textColor : tagColor;
      ctx.textAlign = "center";
      ctx.fillText(`#${node.name}`, node.x, node.y + r + 14);
      if (node.count > 1) {
        ctx.font = "600 9px Inter, system-ui, sans-serif";
        ctx.fillStyle = isHovered ? textColor : tagColor;
        ctx.fillText(String(node.count), node.x, node.y + 3);
      }
    }
  }

  function findNode(x: number, y: number): GraphNode | null {
    for (const node of nodes) {
      const r = nodeRadius(node.count) + 4;
      const dx = x - node.x;
      const dy = y - node.y;
      if (dx * dx + dy * dy < r * r) return node;
    }
    return null;
  }

  function nodeAt(e: MouseEvent): GraphNode | null {
    const rect = canvas!.getBoundingClientRect();
    return findNode(e.clientX - rect.left, e.clientY - rect.top);
  }

  function handleMouseDown(e: MouseEvent) {
    drag = { node: nodeAt(e), x: e.clientX, y: e.clientY };
    didDrag = false;
  }

  function handleMouseMove(e: MouseEvent) {
    if (drag) {
      const dx = e.clientX - drag.x;
      const dy = e.clientY - drag.y;
      if (dx === 0 && dy === 0) return;
      drag.x = e.clientX;
      drag.y = e.clientY;
      didDrag = true;
      const moved = drag.node ? [drag.node] : nodes;
      if (drag.node) {
        drag.node.ox += dx;
        drag.node.oy += dy;
      } else {
        pan.x += dx;
        pan.y += dy;
      }
      for (const n of moved) {
        n.x += dx;
        n.y += dy;
      }
      canvas!.style.cursor = "grabbing";
      draw();
      return;
    }
    const prev = hoveredNode;
    hoveredNode = nodeAt(e);
    canvas!.style.cursor = hoveredNode ? "pointer" : "grab";
    if (prev !== hoveredNode) draw();
  }

  function endDrag() {
    drag = null;
  }

  function handleClick(e: MouseEvent) {
    if (didDrag) return;
    const node = nodeAt(e);
    if (node) props.onTagClick(node.name);
  }

  function resize() {
    if (!canvas) return;
    dpr = window.devicePixelRatio || 1;
    lw = canvas.parentElement!.clientWidth;
    lh = canvas.parentElement!.clientHeight;
    canvas.width = lw * dpr;
    canvas.height = lh * dpr;
    canvas.style.width = `${lw}px`;
    canvas.style.height = `${lh}px`;
    place();
  }

  createEffect(() => {
    if (props.version() > 0) loadData();
  });

  // Colours come from CSS variables, so repaint when the theme attribute flips.
  const themeObserver = new MutationObserver(() => draw());

  onMount(() => {
    resize();
    window.addEventListener("resize", resize);
    themeObserver.observe(document.documentElement, { attributeFilter: ["data-theme"] });
    loadData();
  });

  onCleanup(() => {
    window.removeEventListener("resize", resize);
    themeObserver.disconnect();
  });

  return (
    <div class="tag-graph">
      <canvas
        ref={canvas!}
        onMouseDown={handleMouseDown}
        onMouseMove={handleMouseMove}
        onMouseUp={endDrag}
        onMouseLeave={endDrag}
        onClick={handleClick}
      />
    </div>
  );
}
