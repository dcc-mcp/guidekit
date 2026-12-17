import { createGuideKit } from '/sdk/index.js'
import { createView } from './view.mjs'

async function request(intent) {
  const response = await fetch(
    '/runtime',
    intent
      ? {
          method: 'POST',
          headers: { 'Content-Type': 'application/json', 'X-GuideKit': '1' },
          body: JSON.stringify(intent),
        }
      : { cache: 'no-store' },
  )
  if (!response.ok) throw Error('request_rejected')
  return response.json()
}

const view = createView(document, createGuideKit, request)
try {
  view.present(await request())
} catch {
  document.getElementById('notice').textContent = '本地练习已停止，请重新启动。'
}
