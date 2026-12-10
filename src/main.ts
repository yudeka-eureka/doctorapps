import '@fontsource-variable/plus-jakarta-sans';
import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';

// Platform classes let the stylesheet blend the window into macOS (overlay title bar,
// translucent sidebar) only inside the desktop app, never in a plain browser.
const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
const isMac = /Mac/i.test(navigator.platform || navigator.userAgent);
if (isTauri) {
  document.documentElement.classList.add('tauri-app');
  if (isMac) document.documentElement.classList.add('tauri-macos');

  // The webview's own menu (Reload, Inspect…) gives the window away as a web page.
  // Keep it only where it is useful: text fields and selected text.
  document.addEventListener('contextmenu', (event) => {
    const target = event.target as HTMLElement | null;
    const editable = target?.closest('input, textarea, [contenteditable="true"]');
    const hasSelection = (window.getSelection()?.toString() ?? '').trim().length > 0;
    if (!editable && !hasSelection) event.preventDefault();
  });
}

const target = document.getElementById('app');
if (!target) {
  throw new Error('Root #app element not found');
}

const app = mount(App, { target });

export default app;
