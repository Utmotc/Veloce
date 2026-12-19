import { mount } from 'svelte';
import { Sarasa_UI_SC } from 'sarasa-gothic-webfont/vite';
import './app.css';
import App from './App.svelte';
import FloatingOrb from './lib/components/FloatingOrb.svelte';
import ContextMenuWindow from './lib/components/ContextMenuWindow.svelte';
import HandoffWindow from './lib/components/HandoffWindow.svelte';

if (typeof document !== 'undefined') {
  document.documentElement.classList.add(Sarasa_UI_SC().className);
}

const target = document.getElementById('app');
if (target) {
  const hash = typeof window !== 'undefined' ? window.location.hash : '';
  const isOrb = hash === '#floating-orb';
  const isContextMenu = hash === '#context-menu';
  const isHandoff = hash === '#handoff';
  if (isOrb && typeof document !== 'undefined') {
    document.documentElement.classList.add('floating-orb-window');
  } else if (isContextMenu && typeof document !== 'undefined') {
    document.documentElement.classList.add('context-menu-window');
  } else if (isHandoff && typeof document !== 'undefined') {
    document.documentElement.classList.add('handoff-window');
  }
  const Root = isOrb
    ? FloatingOrb
    : isContextMenu
      ? ContextMenuWindow
      : isHandoff
        ? HandoffWindow
        : App;
  mount(Root, { target });
}
