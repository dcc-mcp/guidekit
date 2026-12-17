function matches(a, b) {
  if (!a || typeof a !== 'object' || Array.isArray(a)) return false
  const expected = Object.keys(b)
  return (
    Object.keys(a).length === expected.length &&
    expected.every((key) => Object.hasOwn(a, key) && a[key] === b[key])
  )
}

// One serialized writer. Never hold that writer while awaiting a provider.
function serialQueue() {
  let tail = Promise.resolve()
  return (task) => {
    const result = tail.then(task)
    tail = result.catch(() => {})
    return result
  }
}

function challenge(adapter, step, binding, timeoutMs) {
  const controller = new AbortController()
  let release, timer
  const stopped = new Promise((resolve) => {
    release = () => resolve(null)
  })
  const cancel = () => {
    clearTimeout(timer)
    controller.abort()
    release()
  }
  const deadline = performance.now() + timeoutMs
  timer = setTimeout(cancel, timeoutMs)
  const answer = Promise.resolve()
    .then(() => adapter.verify(step, structuredClone(binding), controller.signal))
    .catch(() => null)
  return {
    binding,
    cancel,
    deadline,
    signal: controller.signal,
    receipt: Promise.race([answer, stopped]),
  }
}

export async function session(runtime, guide, host, now = Date.now, { timeoutMs = 10000 } = {}) {
  if (!Number.isSafeInteger(timeoutMs) || timeoutMs < 1 || timeoutMs > 300000)
    throw Error('invalid_timeout')
  let last = now()
  let state = await runtime.send({
    op: 'start',
    session_id: globalThis.crypto.randomUUID(),
    guide,
    now: last,
  })
  let pending
  const enqueue = serialQueue()

  function readClock() {
    const value = now()
    if (!Number.isSafeInteger(value) || value < last || value > Number.MAX_SAFE_INTEGER - 300000)
      return false
    last = value
    return true
  }
  async function event(input) {
    state = await runtime.send({ op: 'event', now: last, event: { binding: state.binding, input } })
  }
  function stop() {
    pending?.cancel()
    pending = undefined
  }
  function snapshot() {
    const { step, status } = state
    let label = null,
      summary = []
    // Access no provider at all on the private boundary or during lifecycle actions.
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
      binding: { ...state.binding },
      title: host.title,
      subtitle: host.subtitle,
      surfaces: host.surfaces,
      summary,
      label,
    }
  }
  async function interrupt() {
    stop()
    if (state.status === 'verifying') await event({ kind: 'verification.failure' })
  }
  // No provider operation survives a reload. Never convert a bookmark into proof.
  if (state.status === 'verifying') await interrupt()

  async function sync() {
    const valid = readClock()
    state = await runtime.send({ op: 'state', now: last })
    if (pending && !matches(state.binding, pending.binding)) stop()
    if (state.status === 'verifying' && (!valid || !pending)) await interrupt()
    return valid
  }

  async function execute(request) {
    const valid = await sync()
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
    const verb = request.action
    // Last trusted instant is safe only for reading, cancelling or failing closed.
    if (!valid && verb !== 'cancel') throw Error('invalid_time')
    if (['pause', 'resume', 'cancel', 'retry', 'replay'].includes(verb)) {
      if (status === 'verifying' && ['retry', 'pause'].includes(verb)) await interrupt()
      await event({ kind: 'session.' + verb })
      stop()
      if (state.status === 'verifying') await interrupt()
      if (verb === 'replay') host.reset()
    } else if (verb === 'enter' && ['waiting', 'returning'].includes(status)) {
      await event({ kind: 'surface.enter' })
    } else if (verb === 'ack' && step.kind === 'private' && status === 'active') {
      await event({ kind: 'checkpoint' })
    } else if (
      status === 'active' &&
      step.kind !== 'private' &&
      (verb === 'use' || (verb === 'test-failure' && step.kind === 'verify'))
    ) {
      const adapter = host.resolve(binding.surface)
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
        case 'verify':
          await event({ kind: 'verification.request' })
          pending = challenge(adapter, step, state.binding, timeoutMs)
          return { attempt: pending }
        default:
          throw Error('unsupported_action')
      }
    } else throw Error('unsupported_action')
    return snapshot()
  }

  return async (request) => {
    const result = await enqueue(() => execute(request))
    if (!result.attempt) return result
    const attempt = result.attempt
    const receipt = await attempt.receipt
    return enqueue(async () => {
      if (pending !== attempt) throw Error('stale_receipt')
      const valid = await sync()
      if (!valid || pending !== attempt) return snapshot()
      const ok =
        request.action === 'use' &&
        !attempt.signal.aborted &&
        performance.now() < attempt.deadline &&
        receipt?.ok === true &&
        matches(receipt.binding, attempt.binding)
      stop()
      await event({ kind: ok ? 'verification.success' : 'verification.failure' })
      return snapshot()
    })
  }
}
