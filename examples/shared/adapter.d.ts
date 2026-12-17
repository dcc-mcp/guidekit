/** Integration contract. Only reviewed host code supplies these methods. */
export interface Binding {
  readonly v: 1
  readonly session_id: string
  readonly guide_id: string
  readonly step_id: string
  readonly surface: string
  readonly checkpoint: number
  readonly seq: number
  readonly correlation_id: number
  readonly expires_at: number | null
}

export interface Step {
  readonly kind: 'fact' | 'handoff' | 'return' | 'private' | 'verify'
  readonly surface: string
  readonly id: string
  readonly anchor: string
  readonly target?: string
  readonly instruction: string | { key: string; defaultText: string }
}

export interface ObservationPort {
  readonly id: string
  resolveAnchor(step: Step): string | null
  activate(step: Step): void
  observe(step: Step): boolean
  openExternal(step: Step): string
  returnTo(step: Step): string
  verify(step: Step, request: Binding, signal?: AbortSignal): Promise<{ binding: Binding; ok: boolean }>
}

export interface PresentationPort<Anchor, Snapshot> {
  resolveAnchor(id: string): Anchor | undefined
  present(state: Snapshot): void
  focus(id: string): void
  destroy(): void
}

export interface SurfaceAdapter<Anchor, Snapshot> {
  readonly host: ObservationPort
  readonly view: PresentationPort<Anchor, Snapshot>
}
