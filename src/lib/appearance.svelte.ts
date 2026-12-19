export type LayoutDensity = 'compact' | 'normal' | 'relaxed';
export type FontScale = 'sm' | 'md' | 'lg';
export type SurfaceStyle = 'solid' | 'glass';

export interface UiAppearance {
  density: LayoutDensity;
  fontScale: FontScale;
  surfaceStyle: SurfaceStyle;
}

const STORAGE_KEY = 'veloce.ui.appearance.v1';

const DEFAULT_APPEARANCE: UiAppearance = {
  density: 'normal',
  fontScale: 'md',
  surfaceStyle: 'solid',
};

function loadInitial(): UiAppearance {
  if (typeof localStorage === 'undefined') return { ...DEFAULT_APPEARANCE };
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { ...DEFAULT_APPEARANCE };
    const parsed = JSON.parse(raw) as Partial<UiAppearance>;
    return {
      density:
        parsed.density === 'compact' || parsed.density === 'normal' || parsed.density === 'relaxed'
          ? parsed.density
          : 'normal',
      fontScale:
        parsed.fontScale === 'sm' || parsed.fontScale === 'md' || parsed.fontScale === 'lg'
          ? parsed.fontScale
          : 'md',
      surfaceStyle:
        parsed.surfaceStyle === 'solid' || parsed.surfaceStyle === 'glass'
          ? parsed.surfaceStyle
          : 'solid',
    };
  } catch {
    return { ...DEFAULT_APPEARANCE };
  }
}

export function applyAppearanceToDom(a: UiAppearance) {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  root.setAttribute('data-density', a.density);
  root.setAttribute('data-font-scale', a.fontScale);
  root.setAttribute('data-surface', a.surfaceStyle);
}

let state = $state<UiAppearance>(loadInitial());
applyAppearanceToDom(state);

export const uiAppearance = {
  get current(): UiAppearance {
    return state;
  },
  update(patch: Partial<UiAppearance>) {
    state = { ...state, ...patch };
    applyAppearanceToDom(state);
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    } catch {
      // ignore storage quota errors
    }
  },
};
