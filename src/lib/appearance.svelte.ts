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

export const initialAppearance = loadInitial();
export type AppearancePreview = {
  theme: string;
  accentColor: string;
  appearance: UiAppearance;
};

export const accents = [
  { id: 'zinc', label: '默认黑白', color: '#171717' },
  { id: 'blue', label: '晴空蓝', color: '#2563eb' },
  { id: 'indigo', label: '靛紫', color: '#5747d9' },
  { id: 'emerald', label: '松石绿', color: '#047857' },
  { id: 'cyan', label: '湖青', color: '#087990' },
  { id: 'amber', label: '琥珀橙', color: '#b45309' },
  { id: 'rose', label: '玫瑰红', color: '#cf2851' },
] as const;
