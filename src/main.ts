import { mount } from 'svelte';
import { Sarasa_UI_SC } from 'sarasa-gothic-webfont/vite';
import './app.css';
import App from './App.svelte';
import FloatingOrb from './lib/components/FloatingOrb.svelte';

if (typeof document !== 'undefined') {
  document.documentElement.classList.add(Sarasa_UI_SC().className);
}

const target = document.getElementById('app');
if (target) {
  const isOrb = typeof window !== 'undefined' && window.location.hash === '#floating-orb';
  mount(isOrb ? FloatingOrb : App, { target });
}
