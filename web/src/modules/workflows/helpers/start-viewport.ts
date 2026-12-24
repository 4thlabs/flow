import { askedSize, labelSize, stateSize, type WorkflowLayout } from "#modules/workflows/helpers/workflow-layout.ts";

/** A box of the drawing, in its pixels: `x` and `y` are its top left corner. */
export type Box = { x: number; y: number; width: number; height: number };

/** Where the drawing is seen from: its point at the top left corner of the pane, times `zoom`, as React Flow takes it. */
export type Viewport = { x: number; y: number; zoom: number };

/** The zooms that the drawing starts between: at 0.9 and up, the small texts of a state are still read. */
export const startZoom = { min: 0.9, max: 1.25 };

/** The space kept between the drawing and the edges of the pane, in pixels of the screen. */
const margin = 24;

/** The box around all that `layout` draws: its states, its tasks asked, its lines and its labels. */
export function layoutBounds(layout: WorkflowLayout): Box {
  const boxes = [
    ...layout.states.map(placed => ({ x: placed.x, y: placed.y, ...stateSize })),
    ...layout.asked.map(placed => ({ x: placed.x, y: placed.y, ...askedSize })),
    ...layout.transitions.flatMap(placed => {
      const size = labelSize(placed.transition);
      const label = { x: placed.label.x - size.width / 2, y: placed.label.y - size.height / 2, ...size };

      return [label, ...placed.points.map(point => ({ ...point, width: 0, height: 0 }))];
    }),
    ...layout.questions.flatMap(placed => placed.points.map(point => ({ ...point, width: 0, height: 0 }))),
  ];

  if (boxes.length === 0) {
    return { x: 0, y: 0, width: 0, height: 0 };
  }

  const left = Math.min(...boxes.map(box => box.x));
  const top = Math.min(...boxes.map(box => box.y));
  const right = Math.max(...boxes.map(box => box.x + box.width));
  const bottom = Math.max(...boxes.map(box => box.y + box.height));

  return { x: left, y: top, width: right - left, height: bottom - top };
}

/**
 * Where the drawing starts, in a pane of `width` by `height`: all of `bounds`, centred, at the largest zoom of
 * `startZoom` where it fits. A drawing too large at the least zoom starts there, centred along the sides where it fits,
 * and with `first`, the box of its first state, at the left edge or in the middle along the others: the user goes on
 * from where a run starts.
 */
export function startViewport(bounds: Box, first: Box, pane: { width: number; height: number }): Viewport {
  const room = { width: Math.max(pane.width - 2 * margin, 0), height: Math.max(pane.height - 2 * margin, 0) };
  const fitsWidth = room.width / Math.max(bounds.width, 1);
  const fitsHeight = room.height / Math.max(bounds.height, 1);
  const zoom = Math.min(Math.max(Math.min(fitsWidth, fitsHeight), startZoom.min), startZoom.max);

  // By the zooms, not by `bounds.height * zoom <= room.height`: at the zoom that fits, that product may be a rounding
  // above the room, and the drawing would go half off the pane.
  const x = zoom <= fitsWidth ? (pane.width - bounds.width * zoom) / 2 - bounds.x * zoom : margin - first.x * zoom;

  const y =
    zoom <= fitsHeight
      ? (pane.height - bounds.height * zoom) / 2 - bounds.y * zoom
      : pane.height / 2 - (first.y + first.height / 2) * zoom;

  return { x, y, zoom };
}
