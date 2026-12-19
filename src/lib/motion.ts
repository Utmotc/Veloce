import { animate } from 'motion';

/** Spring pop-in entrance for modals & floating panels */
export function springPop(node: HTMLElement) {
  const controls = animate(
    node,
    { opacity: [0, 1], scale: [0.96, 1], y: [10, 0] },
    { type: 'spring', stiffness: 440, damping: 32, mass: 0.7 }
  );
  return {
    destroy() {
      controls.stop();
    },
  };
}

/** Smooth spring slide-in from right for the task detail drawer */
export function springSlideRight(node: HTMLElement) {
  const controls = animate(
    node,
    { opacity: [0, 1], x: [28, 0] },
    { type: 'spring', stiffness: 420, damping: 34, mass: 0.75 }
  );
  return {
    destroy() {
      controls.stop();
    },
  };
}
