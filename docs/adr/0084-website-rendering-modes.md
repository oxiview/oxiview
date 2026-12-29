---
status: accepted
---

# Keep the website readable by default and offer an oxiview WebGPU mode

Date 2026-12-29. Extends [ADR-0081](0081-opt-in-widget-gallery-webgpu.md)
and [ADR-0082](0082-luminous-precision-webgpu.md). The [W8–W13 plan](../plans/website-webgpu.md)
defines the experiments and acceptance checks.

## Context

The [website](../../website/README.md) at `06b0560` serves 90 routes in
each of two languages. Readers can open a deep link, search the document,
copy code or follow a link before any Rust application loads. Two independent
WebGPU applications already run on demand. The new goal is to demonstrate
the framework by letting visitors use the entire site drawn by oxiview.

## Decision

Serve the current Web route by default. Offer **Web / WebGPU** in the header
of both presentations. An explicit selection or a shared WebGPU URL requests
the Rust view of the same page. Keep Web functional until the real renderer
has submitted and validated the first usable frame. Retain the canonical
URL and HTML content as the recovery path. Any failed switch leaves a usable
site and an explicit retry.

In WebGPU mode oxiview owns the visible interface, including the switch,
navigation, search, product artwork, controls and content. A minimal browser
host owns the document, canvas, editing bridge, browser APIs and semantic
projection. Both modes consume the same content, tokens, routes and asset
manifest. Native-only examples keep their current capture and source links.

## Alternatives

| Entry and fallback | Benefit | Cost and decision |
| --- | --- | --- |
| Web first, explicit WebGPU switch | A cold visit needs no WASM and no device request. Everyone can read the docs. Demonstrations are deliberate and reversible. | Maintain visual parity between two views. Recommended. |
| WebGPU first, Web recovery | Puts the framework on screen for every supported visitor. | Every visitor pays detection, download and initialization costs. Showing Web first and then automatically replacing it can displace focus, selection and scroll. Reserve for explicit WebGPU links. |
| WebGPU with CPU fallback | The native CPU renderer provides a reference for static captures. | A browser presenter, WASM-compatible dependency graph and frame transfer path would be new work. It still requires WASM and a separate document bridge. Keep CPU for offline references. |
| WebGPU with WebGL fallback | Could cover a subset of devices lacking WebGPU. | The current renderer needs compute pipelines and writable storage textures. WebGL would require a different rendering path and a new parity test matrix. It cannot recover from missing WASM. Defer. |

## Consequences

Web mode must work independently of WebGPU, including during device loss
and recovery. Keep the two existing demo builds separate. A second full
application must never run behind the active one just to make switching fast.
Cache the data needed to restore the other presentation.

A pure canvas cannot provide browser-native document semantics on its own.
Keep real HTML links and content generated from the shared model. Test native
link actions, find, assistive technology and focus continuity individually.
Expose the Web route as an immediate escape when browser behavior cannot be
reproduced. The two modes have the same visual targets and explicit differences
in browser integration.

Register the website as the third opt-in browser application in
[AGENTS.md](../../AGENTS.md). Keep the native defaults,
the W0–W7 verification target and the prohibition on WebGL and CPU browser
presentation intact. No new desktop dependency follows from this proposal.
