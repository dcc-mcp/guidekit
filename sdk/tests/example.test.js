import test from 'node:test'
import assert from 'node:assert/strict'
import { JSDOM } from 'jsdom'
import { mountExample } from '../example.js'

test('example mounts and advances only on host event', (t) => {
  const { window: w } = new JSDOM('<main></main>', {
    url: 'https://local.invalid',
    pretendToBeVisual: true,
  })
  t.after(() => w.close())
  w.HTMLDialogElement.prototype.showModal = function () {
    this.open = true
  }
  w.HTMLDialogElement.prototype.close = function () {
    this.open = false
  }
  const root = w.document.querySelector('main')
  const cleanup = mountExample(root)
  const target = root.querySelector('button')
  target.getBoundingClientRect = () => ({
    left: 100,
    right: 160,
    top: 200,
    bottom: 240,
    width: 60,
    height: 40,
  })
  root.querySelector('.gk-primary').click()
  assert.ok(root.querySelector('.gk-ring'))
  target.click()
  assert.equal(root.querySelector('[role=status]').textContent, '演示完成。没有连接真实设备。')
  cleanup()
  assert.equal(root.childElementCount, 0)
})

import { localizedExample } from '../example.js'
test('localization demo accepts existing host translator or plain catalogs', (t) => {
  const { window: w } = new JSDOM('<main></main>')
  t.after(() => w.close())
  const root = w.document.querySelector('main')
  const kit = localizedExample(root, 'zh-HK')
  assert.equal(root.querySelector('.gk-title').textContent, '歡迎，Alex')
  kit.setLocale('ar')
  assert.equal(root.querySelector('.gk-primary').textContent, 'تم')
  kit.setLocale('en', {
    translate: (key, p) => (key === 'course.heading' ? 'Hello ' + p.name : undefined),
  })
  assert.equal(root.querySelector('.gk-title').textContent, 'Hello Alex')
  assert.equal(root.querySelector('.gk-badge').textContent, 'GuideKit')
  kit.destroy()
})
