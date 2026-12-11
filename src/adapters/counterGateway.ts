import { CounterController, Format } from "milu-deer-native";

/**
 * UI-side port abstracting the native Rust bridge (`milu-deer-native`).
 * Presentation logic depends on this interface instead of direct native calls.
 */
export interface CounterGateway {
  getCount(): number;
  increment(): number;
  reset(): number;
  formatTimes(count: number): string;
}

/**
 * Creates the production gateway backed by the Rust `CounterController`.
 */
export function createNativeCounterGateway(): CounterGateway {
  const controller = new CounterController();

  return {
    getCount: () => controller.count,
    increment: () => controller.increment(),
    reset: () => controller.reset(),
    formatTimes: (count: number) => Format.times(count),
  };
}
