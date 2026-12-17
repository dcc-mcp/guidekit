// Build-time check only. Never echo matched input: it may contain a local name or secret.
export function checkArtifact(bytes) {
  const text = typeof bytes === 'string' ? bytes : new TextDecoder().decode(bytes)
  const privateLocation = /[A-Za-z]:\\|[A-Za-z]:\/(?!\/)|\/(?:home|Users|private\/tmp|root|tmp|var\/folders|mnt\/[a-z])\//
  const credential = /-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----|github_pat_[a-z0-9_]{15,}|gh[pousr]_[a-z0-9]{20,}|Bearer [A-Za-z0-9._-]{20,}/i
  if (privateLocation.test(text) || credential.test(text)) throw Error('nonportable_or_sensitive_artifact')
}
