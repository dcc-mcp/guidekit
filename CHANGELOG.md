# Changelog

## [0.3.0](https://github.com/dcc-mcp/guidekit/compare/v0.2.0...v0.3.0) (2027-01-01)


### Features

* **overlay,ffi:** add in-process EmbeddedOverlay library and C ABI exports ([b0925bd](https://github.com/dcc-mcp/guidekit/commit/b0925bd034ff369bb6734de0bc7eb9276873f065))
* **overlay,ffi:** add in-process EmbeddedOverlay library and C ABI exports for DLL embedding ([2b52f9c](https://github.com/dcc-mcp/guidekit/commit/2b52f9cd723be9c1d74ea61671be219dec98a60d))
* **overlay:** align pointer trail fade timing and boost crisp CJK HUD contrast ([#22](https://github.com/dcc-mcp/guidekit/issues/22)) ([205cd87](https://github.com/dcc-mcp/guidekit/commit/205cd874cb50d44727dce40215e2c351b4e37356))
* **overlay:** Studio Skydive companion cursor with comet trail, hotspot ring, and CJK-aware role capsule ([#20](https://github.com/dcc-mcp/guidekit/issues/20)) ([be15335](https://github.com/dcc-mcp/guidekit/commit/be1533585e33c4a2071bce8e882aee2c3e7c55e8))


### Bug Fixes

* **overlay,ffi,client:** address review findings for embedded overlay ([313b0e2](https://github.com/dcc-mcp/guidekit/commit/313b0e2e53f2b210221cf7d9c5392af471f54c6d))
* **overlay:** address review findings for hidden policy, startup exit, board cleanup, and step errors ([d91edb2](https://github.com/dcc-mcp/guidekit/commit/d91edb2871fb1319f758766e2da90b6fd7f4e264))

## [0.2.0](https://github.com/dcc-mcp/guidekit/compare/v0.1.0...v0.2.0) (2026-12-30)


### Features

* 22-mark annotation engine, 60fps GPU overlay, DOM Web SDK & Agent Skills ([#14](https://github.com/dcc-mcp/guidekit/issues/14)) ([b593570](https://github.com/dcc-mcp/guidekit/commit/b5935702983f4da879c26f36c9880ab1567b3a8e))
* **ipc:** adopt ipckit transport across guidekit-client, guidekit-overlay & Python SDK ([#15](https://github.com/dcc-mcp/guidekit/issues/15)) ([b3aaf20](https://github.com/dcc-mcp/guidekit/commit/b3aaf2001cfd43ca4742fcd6b957aa261499f4eb))
* **linux:** harden native canvas overlay validation ([a59746b](https://github.com/dcc-mcp/guidekit/commit/a59746b16286275f622490f78e27232aae021e0a))
* **linux:** harden native canvas overlay validation ([43bbeb7](https://github.com/dcc-mcp/guidekit/commit/43bbeb71f7a8d7024b2e2bd397f93604b21b8899))


### Bug Fixes

* **linux:** address overlay validation review findings ([cb419cc](https://github.com/dcc-mcp/guidekit/commit/cb419cc118c94e7ddd5972ccae5125cb0178c9d9))


### Performance Improvements

* **ipc:** reuse persistent ipckit stream and contiguous buffer ([#16](https://github.com/dcc-mcp/guidekit/issues/16)) ([899f90a](https://github.com/dcc-mcp/guidekit/commit/899f90a09e2db51c77abe18d0789d13ef3aaad7c))

## 0.1.0 (2026-12-29)


### Features

* add agent marking and native overlay protocols ([#5](https://github.com/dcc-mcp/guidekit/issues/5)) ([64bab58](https://github.com/dcc-mcp/guidekit/commit/64bab58fa4499dbd7946780411f40d629444386e))
* add DCC Buddy first connection guide and CLI coverage ([0d5154e](https://github.com/dcc-mcp/guidekit/commit/0d5154e80c7da25b02fd89363478535771cf7fad))
* add headless guide engine and Blender voice lesson ([3ca947a](https://github.com/dcc-mcp/guidekit/commit/3ca947af0be29875b0b8dcf31c32df2d6c863ed5))
* **examples:** guide a Chrome download with adaptive Agent Mark overlays ([#6](https://github.com/dcc-mcp/guidekit/issues/6)) ([f9b8862](https://github.com/dcc-mcp/guidekit/commit/f9b88629a4b02b5eb667bbfb62061b3ac2bed1f5))
* **presentation:** add versioned guide annotations and gesture previews ([#3](https://github.com/dcc-mcp/guidekit/issues/3)) ([7ea65bb](https://github.com/dcc-mcp/guidekit/commit/7ea65bb31dc244a9d9e480f7c4ac930f7501eb5d)), refs [#2](https://github.com/dcc-mcp/guidekit/issues/2)
* **presentation:** make core defaults neutral and add optional surface profile ([#7](https://github.com/dcc-mcp/guidekit/issues/7)) ([9de58eb](https://github.com/dcc-mcp/guidekit/commit/9de58eb192a04bcfdc4ea2100335ccb589bcb40f))


### Bug Fixes

* bind Blender progress to object and mesh identity ([82aefad](https://github.com/dcc-mcp/guidekit/commit/82aefad99cc18cb326f0cab1546eca3ab41678c3))
* revalidate Blender steps and suspend help on engine failure ([924c487](https://github.com/dcc-mcp/guidekit/commit/924c4879bc13d823013e56e801368d31111bdca6))
