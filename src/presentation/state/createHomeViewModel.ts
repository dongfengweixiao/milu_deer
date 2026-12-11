import { signal, type Accessor } from "nsh";
import type { CounterGateway } from "../../adapters/counterGateway";

export interface HomeViewModel {
  readonly count: Accessor<number>;
  readonly statusText: Accessor<string>;
  increment(): void;
  reset(): void;
}

/**
 * Presentation state and actions for the home screen.
 */
export function createHomeViewModel(gateway: CounterGateway): HomeViewModel {
  const count = signal(gateway.getCount());

  const statusText: Accessor<string> = () => {
    const current = count();
    return current > 0
      ? `Pressed ${gateway.formatTimes(current)}`
      : "Not pressed yet";
  };

  return {
    count,
    statusText,
    increment: () => {
      count.set(gateway.increment());
    },
    reset: () => {
      count.set(gateway.reset());
    },
  };
}
