function matches(a, b) {
  if (!a || typeof a !== 'object' || Array.isArray(a)) return false
  const expected = Object.keys(b)
  return (
    Object.keys(a).length === expected.length &&
    expected.every((key) => Object.hasOwn(a, key) && a[key] === b[key])
  )
}
export async function session(runtime, guide, host, now = Date.now) {
  let state = await runtime.send({
    op: 'start',
    session_id: globalThis.crypto.randomUUID(),
    guide,
    now: now(),
  })
  function snapshot() {
    const { step, status } = state
    const surface = host.resolve(state.binding.surface)
    const privateStep = step.kind === 'private'
    return {
      ...state,
      title: host.title,
      subtitle: host.subtitle,
      surfaces: host.surfaces,
      summary: privateStep ? [] : host.summary(),
      label: status === 'active' && !privateStep ? surface.resolveAnchor(step) : null,
    }
  }
  const event = async (input, binding = state.binding) => {
    state = await runtime.send({ op: 'event', now: now(), event: { binding, input } })
  }
  async function execute(request) {
    state = await runtime.send({ op: 'state', now: now() })
    if (request === undefined) return snapshot()
    if (
      !request ||
      typeof request !== 'object' ||
      Object.keys(request).length !== 2 ||
      !Object.hasOwn(request, 'action') ||
      !Object.hasOwn(request, 'binding') ||
      !matches(request.binding, state.binding)
    )
      throw Error('invalid_binding')
    const { step, status, binding } = state
    const adapter = host.resolve(binding.surface)
    const verb = request.action
    if (['pause', 'resume', 'cancel', 'retry', 'replay'].includes(verb)) {
      await event({ kind: 'session.' + verb })
      if (verb === 'replay') host.reset()
    } else if (verb === 'enter' && ['waiting', 'returning'].includes(status)) {
      await event({ kind: 'surface.enter' })
    } else if (verb === 'ack' && step.kind === 'private' && status === 'active') {
      await event({ kind: 'checkpoint' })
    } else if (
      (verb === 'use' || (verb === 'test-failure' && step.kind === 'verify')) &&
      status === 'active'
    ) {
      switch (step.kind) {
        case 'fact':
          adapter.activate(step)
          await event({ kind: 'fact', name: step.id, value: adapter.observe(step) })
          break
        case 'handoff':
          await event({ kind: 'handoff.start', target: adapter.openExternal(step) })
          break
        case 'return':
          await event({ kind: 'handoff.return', target: adapter.returnTo(step) })
          break
        case 'verify': {
          // Only an adapter can issue a verdict. Never forward browser-supplied facts.
          await event({ kind: 'verification.request' })
          const expected = state.binding
          let ok = false
          try {
            const receipt = await adapter.verify(step, structuredClone(expected))
            ok = verb === 'use' && receipt.ok === true && matches(receipt.binding, expected)
          } catch {
            /* fail closed */
          }
          await event({ kind: ok ? 'verification.success' : 'verification.failure' }, expected)
          break
        }
        default:
          throw Error('unsupported_action')
      }
    } else throw Error('unsupported_action')
    return snapshot()
  }
  // Serialize even simultaneous POSTs; a stale click must not trigger a host effect.
  let tail = Promise.resolve()
  return (request) => {
    const result = tail.then(() => execute(request))
    tail = result.catch(() => {})
    return result
  }
}
