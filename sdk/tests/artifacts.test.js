import test from 'node:test'
import assert from 'node:assert/strict'
import {checkArtifact} from '../check-artifact.mjs'

test('build rejects embedded local source locations without logging them',()=>{
  checkArtifact('guidekit/src/lib.rs\0cargo/registry/src/dependency.rs')
  for (const sample of ['Q:'+'\\'+'profiles\\sample\\src.rs','/home/'+'sample/src/lib.rs','Bearer '+'x'.repeat(30)]) {
    assert.throws(()=>checkArtifact(Buffer.from('panic\0'+sample)),{message:'nonportable_or_sensitive_artifact'})
  }
})
