// @vitest-environment jsdom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import WindowControls, { isMacPlatform } from './WindowControls';
import { LanguageProvider } from './LanguageControl';
import { languageStorageKey } from './i18n';

let host: HTMLDivElement;
let root: Root;

function setPlatform(platform: string, userAgent = '') {
  Object.defineProperty(window.navigator, 'platform', { value: platform, configurable: true });
  Object.defineProperty(window.navigator, 'userAgent', { value: userAgent, configurable: true });
}

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem(languageStorageKey, 'zh');
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
});

afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
  vi.restoreAllMocks();
});

it('hides custom window buttons on macOS so native traffic lights are used', async () => {
  setPlatform('MacIntel', 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)');
  expect(isMacPlatform()).toBe(true);
  await act(async () => root.render(<LanguageProvider><WindowControls onError={() => {}} /></LanguageProvider>));
  expect(host.querySelector('.window-controls')).toBeNull();
});

it('renders custom window buttons on non-macOS platforms', async () => {
  setPlatform('Win32', 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)');
  expect(isMacPlatform()).toBe(false);
  await act(async () => root.render(<LanguageProvider><WindowControls onError={() => {}} /></LanguageProvider>));
  expect(host.querySelectorAll('.window-controls button')).toHaveLength(3);
});
