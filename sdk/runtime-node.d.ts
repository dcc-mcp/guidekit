import type { Runtime } from './runtime.js'
export function processRuntime(executable: string): Runtime & { close(): void }
