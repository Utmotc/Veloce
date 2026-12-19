import { animate, stagger } from 'animejs';

function prefersReducedMotion(): boolean {
  if (typeof window === 'undefined' || !window.matchMedia) return false;
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/** Pop-in entrance for modals & floating dialogs via anime.js */
export function springPop(node: HTMLElement) {
  if (prefersReducedMotion()) return {};
  const anim = animate(node, {
    opacity: [0, 1],
    scale: [0.955, 1],
    translateY: [14, 0],
    duration: 340,
    ease: 'outExpo',
  });
  return {
    destroy() {
      anim.cancel();
    },
  };
}

/** Smooth, slightly slower floating card slide-in from right for TaskDetailDrawer */
export function animateDrawerIn(node: HTMLElement) {
  if (prefersReducedMotion()) return null;
  return animate(node, {
    opacity: [0, 1],
    translateX: [420, 0],
    scale: [0.985, 1],
    duration: 460,
    ease: 'outExpo',
  });
}

/** Smooth exit slide to the right for TaskDetailDrawer */
export function animateDrawerOut(node: HTMLElement): Promise<void> {
  if (prefersReducedMotion()) return Promise.resolve();
  return new Promise((resolve) => {
    const anim = animate(node, {
      opacity: [1, 0],
      translateX: [0, 420],
      scale: [1, 0.985],
      duration: 320,
      ease: 'inCubic',
    });
    anim.then(() => resolve()).catch(() => resolve());
  });
}

/** Svelte action convenience wrapper for drawer entrance */
export function springSlideRight(node: HTMLElement) {
  const anim = animateDrawerIn(node);
  return {
    destroy() {
      anim?.cancel();
    },
  };
}

/** Subtle vertical stagger entrance for visible task cards */
export function animateCardList(container: HTMLElement | null | undefined) {
  if (!container || prefersReducedMotion()) return;
  const items = container.querySelectorAll(':scope > div, :scope > article');
  if (items.length === 0) return;
  animate(items, {
    opacity: [0, 1],
    translateY: [10, 0],
    delay: stagger(28, { start: 0 }),
    duration: 320,
    ease: 'outQuart',
  });
}

/** Soft fade-slide for settings tab panel swaps */
export function animateTabPanel(node: HTMLElement | null | undefined) {
  if (!node || prefersReducedMotion()) return;
  animate(node, {
    opacity: [0.35, 1],
    translateY: [8, 0],
    duration: 240,
    ease: 'outQuart',
  });
}

/** Gentle pop feedback when selecting a quick directory preset pill */
export function animatePillPop(node: HTMLElement | null | undefined) {
  if (!node || prefersReducedMotion()) return;
  animate(node, {
    scale: [0.92, 1.06, 1],
    duration: 320,
    ease: 'outBack(1.8)',
  });
}

const iconAnims = new WeakMap<HTMLElement, ReturnType<typeof animate>>();

function replaceIconAnim(el: HTMLElement, anim: ReturnType<typeof animate>) {
  iconAnims.get(el)?.cancel();
  iconAnims.set(el, anim);
}

/** Sidebar icon interactive hover animation tailored per icon semantics (anime.js v5 syntax) */
export function animateSidebarIconHover(el: HTMLElement | null | undefined, variant: string) {
  if (!el || prefersReducedMotion()) return;
  iconAnims.get(el)?.cancel();
  switch (variant) {
    case 'active':
      replaceIconAnim(
        el,
        animate(el, {
          translateY: [
            { to: 3.5, duration: 150, ease: 'outQuad' },
            { to: -1.5, duration: 140, ease: 'inOutQuad' },
            { to: 0, duration: 160, ease: 'outBack(1.8)' },
          ],
          scale: 1.12,
          duration: 450,
          ease: 'outBack(1.4)',
        })
      );
      break;
    case 'completed':
      replaceIconAnim(
        el,
        animate(el, {
          rotate: [
            { to: -14, duration: 140, ease: 'outQuad' },
            { to: 8, duration: 140, ease: 'inOutQuad' },
            { to: 0, duration: 160, ease: 'outBack(1.6)' },
          ],
          scale: 1.16,
          duration: 440,
          ease: 'outBack(1.5)',
        })
      );
      break;
    case 'stopped':
      replaceIconAnim(
        el,
        animate(el, {
          translateX: [
            { to: -3, duration: 85, ease: 'outQuad' },
            { to: 3, duration: 95, ease: 'inOutQuad' },
            { to: -2, duration: 85, ease: 'inOutQuad' },
            { to: 0, duration: 95, ease: 'outQuad' },
          ],
          scale: 1.1,
          duration: 360,
          ease: 'outQuart',
        })
      );
      break;
    case 'settings':
      replaceIconAnim(
        el,
        animate(el, {
          rotate: 180,
          scale: 1.08,
          duration: 420,
          ease: 'outBack(1.3)',
        })
      );
      break;
    case 'theme':
      replaceIconAnim(
        el,
        animate(el, {
          rotate: 35,
          scale: 1.14,
          duration: 320,
          ease: 'outBack(1.6)',
        })
      );
      break;
    case 'extensions':
      replaceIconAnim(
        el,
        animate(el, {
          rotate: [
            { to: 18, duration: 150, ease: 'outQuad' },
            { to: -10, duration: 140, ease: 'inOutQuad' },
            { to: 0, duration: 150, ease: 'outBack(1.5)' },
          ],
          scale: 1.14,
          duration: 440,
          ease: 'outBack(1.4)',
        })
      );
      break;
    default:
      replaceIconAnim(
        el,
        animate(el, {
          rotate: [
            { to: -10, duration: 130, ease: 'outQuad' },
            { to: 8, duration: 130, ease: 'inOutQuad' },
            { to: 0, duration: 150, ease: 'outBack(1.4)' },
          ],
          translateY: -2,
          scale: 1.13,
          duration: 410,
          ease: 'outBack(1.4)',
        })
      );
      break;
  }
}

export function animateSidebarIconLeave(el: HTMLElement | null | undefined, variant: string) {
  if (!el || prefersReducedMotion()) return;
  iconAnims.get(el)?.cancel();
  if (variant === 'settings') {
    replaceIconAnim(
      el,
      animate(el, {
        rotate: 0,
        scale: 1,
        duration: 380,
        ease: 'outQuart',
      })
    );
    return;
  }
  replaceIconAnim(
    el,
    animate(el, {
      translateX: 0,
      translateY: 0,
      rotate: 0,
      scale: 1,
      duration: 240,
      ease: 'outQuart',
    })
  );
}
