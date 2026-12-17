// Browser-only presentation. The SDK owns display lifetimes, never lesson progress.
export function createView(doc, createGuideKit, request) {
  const byId = (id) => doc.getElementById(id)
  const stage = byId('stage'),
    guide = byId('guide'),
    controls = byId('session'),
    tools = byId('tools')
  let generation = 0
  let kit,
    busy = false
  function append(parent, tag, text) {
    const node = doc.createElement(tag)
    node.textContent = text
    parent.append(node)
    return node
  }
  function resolveAnchor(id) {
    return [...stage.querySelectorAll('button')].find((node) => node.dataset.anchor === id)
  }
  function focus(id) {
    resolveAnchor(id)?.focus({ preventScroll: true })
  }
  function present(state) {
    kit?.destroy()
    kit = null
    for (const el of [stage, guide, controls, tools]) el.replaceChildren()
    const { status, binding, step, total, surfaces } = state
    const privateStep = step.kind === 'private'
    function button(parent, label, action, primary = false) {
      const node = append(parent, 'button', label)
      node.type = 'button'
      node.dataset.intent = action
      if (primary) node.className = 'primary'
      node.onclick = async () => {
        if (busy || !node.isConnected) return
        busy = true
        const ticket = ++generation
        let pendingTimer
        const buttons = doc.querySelectorAll('button')
        for (const b of buttons) b.disabled = true
        try {
          const response = action === 'refresh' ? request() : request({ binding, action })
          if (
            step.kind === 'verify' &&
            status === 'active' &&
            ['use', 'test-failure'].includes(action)
          ) {
            pendingTimer = setTimeout(async () => {
              if (ticket !== generation || !node.isConnected) return
              try {
                const pending = await request()
                if (
                  ticket === generation &&
                  node.isConnected &&
                  pending.status === 'verifying' &&
                  pending.binding.session_id === binding.session_id &&
                  pending.binding.seq === binding.seq + 1
                ) {
                  present(pending)
                  busy = false
                }
              } catch {
                /* original request is bounded */
              }
            }, 200)
          }
          const result = await response
          if (ticket !== generation) return
          present(result)
          if (result.status === 'active' && result.step.kind !== 'private') focus(result.step.anchor)
        } catch {
          if (ticket !== generation) return
          try {
            const latest = await request()
            if (ticket !== generation) return
            present(latest)
          } catch {
            /* leave manual reload available */
          }
          byId('notice').textContent = '本次操作未确认。请检查当前步骤，必要时刷新页面。'
        } finally {
          clearTimeout(pendingTimer)
          for (const b of buttons) b.disabled = false
          if (ticket === generation) busy = false
        }
      }
      return node
    }
    doc.title = 'DCC Buddy · ' + state.title
    byId('title').textContent = state.title
    byId('subtitle').textContent = state.subtitle
    byId('surface').textContent = surfaces[binding.surface]
    byId('mode').textContent = privateStep ? '人工处理' : '模拟环境'
    byId('notice').textContent = ''
    const completed = status === 'completed'
    const progress = doc.querySelector('progress')
    progress.max = total
    progress.value = completed ? total : binding.checkpoint
    byId('progress').textContent = completed
      ? '练习完成'
      : '步骤 ' + (binding.checkpoint + 1) + ' / ' + total
    if (completed || status === 'cancelled') {
      append(stage, 'h2', completed ? '验证通过' : '练习已结束')
      append(stage, 'p', completed ? '已通过本轮独立状态校验。' : '没有继续执行后续步骤。')
      button(stage, '重新练习', 'replay', true)
      return
    }
    if (status === 'paused') {
      append(stage, 'h2', '练习已暂停')
      append(stage, 'p', '暂停不会延长跨应用请求的有效期。')
      button(stage, '继续练习', 'resume', true)
      button(controls, '结束', 'cancel')
      return
    }
    if (privateStep) {
      // No observation, target lookup, focus, keyboard listener, SDK overlay or credential field.
      append(stage, 'h2', '引导已停止观察')
      append(stage, 'p', step.instruction.defaultText ?? step.instruction)
      append(guide, 'p', '只在模拟边界外确认已离开。此操作不会证明连接成功。')
      button(tools, '我已离开人工环节', 'ack', true)
      button(controls, '结束', 'cancel')
      return
    }
    if (status === 'verifying') {
      append(stage, 'h2', '正在等待验证回执')
      append(stage, 'p', '可中断本次验证再重试。旧回执不会用于新请求。')
      button(stage, '中断并重试', 'retry', true)
      button(tools, '刷新状态', 'refresh')
      button(controls, '结束', 'cancel')
      return
    }
    button(controls, '暂停', 'pause')
    button(controls, '结束', 'cancel')
    if (status === 'expired' || status === 'failed') {
      append(stage, 'h2', status === 'expired' ? '请求已过期' : '验证未通过')
      append(
        stage,
        'p',
        status === 'expired'
          ? '已退回最近的安全检查点。原请求不能再使用。'
          : '保留已完成步骤。请重试，再发起一次独立验证。',
      )
      button(stage, '重试', 'retry', true)
      return
    }
    if (status === 'waiting' || status === 'returning') {
      append(stage, 'h2', status === 'waiting' ? '等待进入目标应用' : '等待确认返回')
      append(stage, 'p', '仅当前请求可以继续。请核对目标名称。')
      button(stage, '进入 ' + surfaces[binding.surface], 'enter', true)
      return
    }
    if (status !== 'active') return
    append(stage, 'h2', state.label ?? '找不到当前目标')
    for (const line of state.summary) append(stage, 'p', line)
    if (!state.label) {
      button(tools, '重新检测目标', 'refresh', true)
      byId('notice').textContent = '请恢复目标控件，刷新后重试。未跳过当前步骤。'
      return
    }
    const primary = button(stage, state.label, 'use', true)
    primary.dataset.anchor = step.anchor
    if (step.kind === 'verify') button(tools, '模拟一次验证失败', 'test-failure')
    kit = createGuideKit({
      root: doc.body,
      product: 'guidekit-practice',
      user: 'local',
      version: '1',
      storage: null,
      resolveAnchor: (id) => (id === 'instruction' ? guide : resolveAnchor(id)),
      hostControls: true,
      guides: [
        {
          id: 'lesson',
          trigger: 'manual',
          steps: [
            { kind: 'inline', anchor: 'instruction', body: step.instruction, advanceOn: 'accepted' },
          ],
        },
      ],
    })
    kit.replay('lesson')
    guide.id = 'guide'
    primary.setAttribute('aria-describedby', 'guide')
  }
  return {
    present,
    focus,
    resolveAnchor,
    destroy() {
      generation++
      kit?.destroy()
      for (const el of [stage, guide, controls, tools]) el.replaceChildren()
    },
  }
}
