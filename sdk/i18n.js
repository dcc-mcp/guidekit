// Small synchronous text resolver. Host translators own pluralization and rich formatting.
const en = {
  guide: 'Guide',
  close: 'Close',
  later: 'Later',
  next: 'Next',
  back: 'Back',
  done: 'Done',
  expand: 'Show tip',
  progress: '{current} / {total}',
  step: 'Step {current} of {total}',
  checked: 'Completed: {label}',
  unchecked: 'Pending: {label}',
}
const hans = {
  guide: '引导',
  close: '关闭',
  later: '稍后',
  next: '下一步',
  back: '上一步',
  done: '完成',
  expand: '查看提示',
  progress: '{current} / {total}',
  step: '第 {current} 步，共 {total} 步',
  checked: '已完成，{label}',
  unchecked: '未完成，{label}',
}
const hant = {
  guide: '引導',
  close: '關閉',
  later: '稍後',
  next: '下一步',
  back: '上一步',
  done: '完成',
  expand: '查看提示',
  progress: '{current} / {total}',
  step: '第 {current} 步，共 {total} 步',
  checked: '已完成，{label}',
  unchecked: '未完成，{label}',
}
const builtins = new Map([
  ['en', en],
  ['zh-Hans', hans],
  ['zh-Hant', hant],
])
const nonblank = (value) => typeof value === 'string' && value.trim().length > 0
export const isMessage = (m) =>
  nonblank(m) ||
  (typeof m === 'object' &&
    !Array.isArray(m) &&
    nonblank(m?.key) &&
    (m.defaultText === undefined || typeof m.defaultText === 'string') &&
    (m.params === undefined ||
      (!!m.params &&
        typeof m.params === 'object' &&
        !Array.isArray(m.params) &&
        Object.values(m.params).every((v) => ['number', 'string', 'boolean'].includes(typeof v)))))

function parse(tag) {
  try {
    return nonblank(tag) ? new Intl.Locale(tag) : null
  } catch {
    return null
  }
}
function tags(locale) {
  const { language, baseName, script, region } = locale
  const result = [locale.toString(), baseName]
  if (language === 'zh') {
    const variant = locale.maximize().script
    if (region) {
      result.push('zh-' + variant + '-' + region)
      const regional = new Intl.Locale('zh-' + region)
      if (regional.maximize().script === variant) result.push(regional.baseName)
    }
    result.push('zh-' + variant)
    // Never silently use a mainland catalog for a Traditional Chinese locale.
    if (variant === 'Hans') result.push('zh')
  } else {
    if (script) result.push(language + '-' + script)
    result.push(language)
  }
  return result
}
function direction(locale) {
  const info = locale.getTextInfo?.() ?? locale.textInfo
  return (
    info?.direction ??
    (['Arab', 'Hebr', 'Thaa', 'Nkoo', 'Adlm', 'Syrc', 'Rohg'].includes(locale.maximize().script)
      ? 'rtl'
      : 'ltr')
  )
}
function interpolate(value, params) {
  return value.replace(/\{([\w.-]+)\}/g, (token, key) =>
    Object.hasOwn(params, key) ? String(params[key]) : token,
  )
}
export function createTranslator(options) {
  let settings = { ...options },
    locale,
    chain,
    catalogs,
    dir
  function set(tag, overrides = {}) {
    settings = { ...settings, ...overrides }
    const fallback = parse(settings.fallbackLocale) ?? new Intl.Locale('en')
    locale = parse(tag) ?? fallback
    const candidates = tags(locale)
    if (
      !(
        locale.language === 'zh' &&
        fallback.language === 'zh' &&
        locale.maximize().script !== fallback.maximize().script
      )
    ) {
      candidates.push(...tags(fallback))
    }
    chain = [...new Set(candidates)]
    catalogs = new Map()
    for (const [name, entries] of Object.entries(settings.messages ?? {})) {
      const valid = parse(name)
      if (valid) catalogs.set(valid.toString(), entries)
    }
    dir = ['rtl', 'ltr'].includes(settings.dir) ? settings.dir : direction(locale)
  }
  set(options.locale ?? 'zh-Hans')
  function lookup(key, params, system) {
    for (const tag of chain) {
      let value
      try {
        value = settings.translate?.(key, params, tag)
      } catch {
        /* missing message */
      }
      if (nonblank(value) && value !== key) return interpolate(value, params)
      const catalog = catalogs.get(tag)
      if (catalog && Object.hasOwn(catalog, key) && nonblank(catalog[key]))
        return interpolate(catalog[key], params)
      if (system && builtins.has(tag) && Object.hasOwn(en, system))
        return interpolate(builtins.get(tag)[system], params)
    }
    return ''
  }
  function t(message) {
    if (typeof message === 'string') return message
    if (!isMessage(message)) return ''
    const { key, params = {}, defaultText = '' } = message
    return lookup(key, params) || interpolate(defaultText, params)
  }
  function system(name, params = {}) {
    if (!Object.hasOwn(en, name)) return ''
    const override = options.labels?.[name]
    if (override) {
      const label =
        typeof override === 'string'
          ? interpolate(override, params)
          : t({ ...override, params: { ...override.params, ...params } })
      if (nonblank(label)) return label
    }
    return lookup('guidekit.' + name, params, name) || interpolate(en[name], params)
  }
  return {
    t,
    set,
    system,
    get locale() {
      return locale.toString()
    },
    get dir() {
      return dir
    },
  }
}
