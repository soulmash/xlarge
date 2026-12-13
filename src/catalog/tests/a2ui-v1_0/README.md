# A2UI 1.0, as published

These files are copied verbatim from the A2UI specification
(`a2ui.org`, `specification/v1_0/`), taken on 2026-11-07. 1.0 is the current
specification. It was the draft formerly called v0.10. v0.9.1 is the previous
one. The wire version on every envelope is `1.0`, not `v1.0`. The media type
stays `application/a2ui+json`. A `surfaceId` is any string.

The message schemas were renamed from client/server to renderer/agent.
`conformance.rs` loads `agent_to_renderer.json` and `renderer_to_agent.json`
and the siblings those two reference. Nothing here is fetched at test time.

Wherever the schema points at `catalog.json`, the test hands it this product's
own catalog, `src/catalog/catalog.json` (ADR 0009, spec 208). Nothing is
loosened: every screen the product ships is validated with it.

These are the same schemas a2ui-nsh 0.1.0 carries as TypeScript
(`src/core/v1_0_schemas.ts`, compared on 2026-11-23): `component`, `children`
as `ChildList`, a binding as `{"@path": …}`.

What this move changes for our catalog and our renderers is spec 145, section H.
