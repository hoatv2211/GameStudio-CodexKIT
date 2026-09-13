import '@testing-library/jest-dom/vitest';
import { cleanup } from '@testing-library/react';
import { disposeTabster, forceCleanup, getTabster } from 'tabster';
import { afterEach } from 'vitest';

class ResizeObserverStub implements ResizeObserver {
  readonly observations = new Set<Element>();

  observe(target: Element): void {
    this.observations.add(target);
  }

  unobserve(target: Element): void {
    this.observations.delete(target);
  }

  disconnect(): void {
    this.observations.clear();
  }
}

Object.defineProperty(window, 'ResizeObserver', {
  configurable: true,
  writable: true,
  value: ResizeObserverStub,
});

Object.defineProperty(globalThis, 'ResizeObserver', {
  configurable: true,
  writable: true,
  value: ResizeObserverStub,
});

afterEach(() => {
  cleanup();
  const tabster = getTabster(window);
  if (tabster) {
    forceCleanup(tabster);
    disposeTabster(tabster, true);
  }
  document.body.replaceChildren();
});
