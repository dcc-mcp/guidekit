import { createSession } from '../../sdk/runtime.js'

// All practice-specific presentation and fault injection stay outside the package.
export async function session(runtime, guide, host, now = Date.now, { timeoutMs = 10000 } = {}) {
  const dispatch = await createSession(runtime, guide, (id) => host.resolve(id), {
    now,
    timeoutMs,
    onReplay: () => host.reset(),
  })
  return async (request) => {
    const simulate = request?.action === 'test-failure'
    if (simulate && !guide.steps.some((s) => s.id === request.binding?.step_id && s.kind === 'verify'))
      throw Error('unsupported_action')
    const state = simulate
      ? await dispatch({ ...request, action: 'use' }, () => false)
      : await dispatch(request)
    const { step, status } = state
    let label = null,
      summary = []
    if (status === 'active' && step.kind !== 'private') {
      try {
        label = host.resolve(state.binding.surface).resolveAnchor(step)
        if (label) summary = host.summary()
      } catch {
        label = null
      }
    }
    return {
      ...state,
      title: host.title,
      subtitle: host.subtitle,
      surfaces: host.surfaces,
      summary,
      label,
    }
  }
}
