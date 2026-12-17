import { createGuideKit } from './index.js'

// Supply an isolated, connected container. A React effect can return this disposer.
export function mountExample(root) {
  const doc = root.ownerDocument
  const button = (text, fn) => {
    const b = doc.createElement('button')
    b.type = 'button'
    b.textContent = text
    b.addEventListener('click', fn)
    root.append(b)
    return b
  }
  const target = button('检查连接', () => kit.emit('checked'))
  const slot = doc.createElement('div')
  root.append(slot)
  const guides = [
    {
      id: 'tour',
      trigger: 'first',
      steps: [
        { kind: 'modal', title: '欢迎', body: '接下来会标出检查连接的入口。', nextLabel: '开始' },
        {
          kind: 'spotlight',
          anchor: 'check',
          title: '检查连接',
          body: '点击高亮按钮模拟一次检查。',
          advanceOn: 'checked',
        },
        { kind: 'toast', body: '演示完成。没有连接真实设备。' },
      ],
    },
    ...[
      'tooltip',
      'popover',
      'hotspot',
      'spotlight',
      'modal',
      'banner',
      'toast',
      'inline',
      'checklist',
      'sidebar',
      'survey',
    ].map((kind) => ({
      id: kind,
      trigger: 'manual',
      steps: [
        {
          kind,
          anchor: kind === 'inline' ? 'slot' : 'check',
          title: '连接助手',
          badge: '演示',
          body: '检查连接后即可进入练习。',
          items:
            kind === 'checklist'
              ? [
                  { id: 'select', label: '选择软件', done: true },
                  { id: 'check', label: '检查连接' },
                ]
              : [],
          options: kind === 'survey' ? ['有帮助', '希望了解更多'] : undefined,
          actions: kind === 'sidebar' ? [{ id: 'tour', label: '重新练习' }] : [],
        },
      ],
    })),
  ]
  const kit = createGuideKit({
    product: 'guidekit-example',
    user: 'local',
    version: '1',
    guides,
    root,
    resolveAnchor: (id) => (id === 'check' ? target : slot),
    onAction(id, { value }) {
      if (id === 'tour') kit.replay('tour')
      else {
        kit.complete()
        slot.textContent = value || '已选择检查连接'
      }
    },
  })
  for (const g of guides) button(g.id, () => kit.replay(g.id))
  kit.start()
  return () => {
    kit.destroy()
    root.replaceChildren()
  }
}

// Plain JS dictionaries and a host translator can coexist. The caller owns locale subscriptions.
export function localizedExample(root, locale, translate) {
  const kit = createGuideKit({
    product: 'guidekit-example',
    user: 'local',
    version: '1',
    root,
    locale,
    translate,
    messages: {
      en: { 'course.heading': 'Welcome, {name}', 'course.body': 'Choose a tool.' },
      'zh-Hans': { 'course.heading': '欢迎，{name}', 'course.body': '选择一个工具。' },
      'zh-Hant': { 'course.heading': '歡迎，{name}', 'course.body': '選取一個工具。' },
      ar: { 'course.heading': 'مرحبًا، {name}', 'course.body': 'اختر أداة.', 'guidekit.done': 'تم' },
    },
    guides: [
      {
        id: 'localized',
        trigger: 'manual',
        steps: [
          {
            kind: 'banner',
            title: { key: 'course.heading', params: { name: 'Alex' }, defaultText: 'Welcome' },
            body: { key: 'course.body' },
            badge: 'GuideKit',
          },
        ],
      },
    ],
  })
  kit.replay('localized')
  return kit
}
