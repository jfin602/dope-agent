# Animated desktop companions and community packs

**Status: approved product direction, December 12, 2026; design only.** No pet overlay, pack loader, creator kit or jfin.dev gallery exists in source yet. [PRINCIPLES.md](PRINCIPLES.md) governs the four core priorities; [ROADMAP.md](ROADMAP.md) specifies delivery; [VOICE.md](VOICE.md) remains authoritative for MVP 4. The MVP 4 prompt stack is unchanged.

## Product identity and independent windows

Dope Agent is a **voice-first, memory-rich, fast and accurate general computer assistant**. Its final primary presentation is an animated character that users can customize. A separate full **Slint settings and management window** remains available for model/audio configuration, text, history/memory controls, permissions, exact tool confirmations, diagnostics and complex responses. The CLI is another client. **The Rust daemon is the product's persistent intelligence, not the pet window.**

The approved, unimplemented [chat follow-up](CHATS.md) puts chat lists and export controls in that full window and CLI. The pet can show the active chat and offer New Chat without owning chat state or requiring a list interaction for every voice turn.

| Mode | Contract |
| --- | --- |
| `persistent` | Pet remains on-screen until hidden; position/monitor, scale, and Pin/Sticky are user-controlled. |
| `hotkey-only` | Summon/dismiss pet with a configured key command; the same daemon/history persists. |
| `background-only` | No overlay; daemon and full GUI remain accessible. |

Visibility is not microphone permission. A persistent companion is **not** always-listening, always-recording, environmental surveillance, or an extra inference process. A voice push-to-talk hotkey is independent of pet summon; both require real key-up/conflict testing. The final default mode, size, close/quit behavior and saved positions are decisions for native MVP 7 qualification.

## Runtime and truth of state

```text
            persistent Rust daemon (memory / tools / policy / LLM)
                                  |
                        authenticated bounded IPC
            +---------------------+-------------------+
            |                     |                   |
       full Slint GUI        pet overlay             CLI
       settings/approval     render only             text
            |
        MVP 4 voice coordinator
        mic capture + audio playback
            |
        verified turn-ID state -> animation controller
            |
                    selected companion pack
```

The present popup (`src/desktop/mod.rs`, `ui/assistant.slint`) is **implemented**, but a pet renderer is not. Reuse its Slint UI and native X11 expertise, not its inference/permission logic. The overlay is a presentation client: no separate conversation, tool executor, model connection, new microphone stream, raw audio persistence or implicit approval. Only the real voice coordinator controls capture/playback and only Rust's policy grants native actions.

| Animation state | Reliable source |
| --- | --- |
| `idle` | No current capture, active turn or playback, after verified settlement |
| `listening` | Actual active microphone capture |
| `transcribing` | Recorded speech undergoing STT processing |
| `thinking` | Accepted agent turn in progress |
| `awaiting-approval` | Trusted client displaying an exact-action confirmation; **not** success |
| `speaking` | TTS audio actually playing, stopped upon interruption |
| `cancelling` | Cancellation underway, awaiting true provider settlement |
| `error` | Actual model/device/IPC/renderer failure |

A decorative `sleeping` state can mean **visual inactivity only**, never a stopped daemon. State messages must carry correct turn/generation IDs, be bounded, reject late events and never invent outcomes based on model narration or elapsed time. Initial mouth animation can simply follow playback-active; precise phoneme lip-sync is optional future research.

## Slint/X11 overlay qualification

**Slint remains the locked toolkit**, but transparency and click-through are not yet established for this codebase. Verify on Linux Mint/Cinnamon/X11: alpha/compositor rendering, hit regions/click-through, drag/resize, focus, shortcut conflicts, layer/always-on-top, independent workspace Sticky, pointer/monitor positioning, multiple monitor/DPI behavior, and fullscreen interactions. Use narrow native X11 adapters if needed, not a new daemon or broad UI rewrite.

Allow user settings for size, opacity, monitor/position, animation rate, Pin/Sticky, and accessible reduced-motion. Avoid intrusive rendering and needless CPU/GPU use during idle; measure actual frame pacing, idle/active CPU/GPU/RAM and impact on local STT/TTS/LLM. Disabling or hiding a pet must not reset state, close required approval paths or block the settings GUI.

## Companion Pack v1 design (declarative assets, not plugins)

A pack supplies image files/sprite sheets, versioned animation definitions, preview/icon, optional local sounds, author/licensing metadata and state mapping. First-party starter choices may include a blob, robot and animal. The pack does not control personality, model prompt, memory or permissions.

Proposed folder layout:

```text
my-companion/
├── companion.json
├── icon.png
├── preview.png
├── sprites/
│   ├── idle.png
│   ├── listening.png
│   ├── transcribing.png
│   ├── thinking.png
│   ├── awaiting-approval.png
│   ├── speaking.png
│   ├── cancelling.png
│   └── error.png
└── sounds/              # optional
```

Illustrative manifest only (**not a supported parser or final schema**):

```json
{
  "schema_version": 1,
  "id": "example.tiny-blob",
  "version": "0.1.0",
  "name": "Tiny Blob",
  "author": "Example Artist",
  "license": "CC-BY-4.0",
  "icon": "icon.png",
  "preview": "preview.png",
  "animations": {
    "idle": { "asset": "sprites/idle.png", "frames": 6, "fps": 8, "loop": true },
    "listening": { "asset": "sprites/listening.png", "frames": 4, "fps": 8, "loop": true },
    "thinking": { "asset": "sprites/thinking.png", "frames": 4, "fps": 8, "loop": true },
    "speaking": { "asset": "sprites/speaking.png", "frames": 4, "fps": 12, "loop": true }
  }
}
```

Decide and document exact frame dimensions/layout, anchors, optional-state fallback, formats, maximum files/bytes/pixels/frames/fps and sound limits during MVP 8 before shipping an importer. The assets and animations are interchangeable, without recompiling Rust.

### Pack trust and privacy

All packs, including jfin.dev-hosted packs, are **untrusted data**. Require explicit user installation; reject path traversal, absolute paths, symlinks escaping the pack root, hostile archive expansion, unsupported MIME/media, malformed images, excessive decoding/memory budgets and embedded executable/script behavior. No arbitrary code, scripts, plugin registries, external resource fetches, hidden telemetry, model instructions, privileged IPC, private file reads, memory access or action grants. Sounds obey mute/playback controls and never impersonate live microphone/TTS status. A failed/uninstalled pack falls back to a bundled default. Use private per-user files and validate upgrades safely.

A future `~/.config/dope-agent/companions/` directory remains under the **locked single agent home**. A user-triggered pack import may create it without enabling persistence; must not create `memory.db` unless memory was separately opted in. Cosmetic metadata cannot become an authorization source.

## Creator experience and jfin.dev sharing

**MVP 8** will ship a few base character packs, local pack preview/validation/selection/removal and open **prompt kits** to generate consistent transparent poses and sprite states using the user's preferred image model. Outputs still need inspection/alignment/alpha and schema validation; no generator service is required to use the agent.

**MVP 9** adds an optional jfin.dev community gallery with upload, preview, tags, author/attribution, licensing, versions and validated downloads, plus moderation/reporting and takedown. Publishing requires explicit user action and content rights confirmation. Downloads are opt-in and pass the same local validator as offline packs. Design artifact integrity, updates/rollback, limits, consent and abuse review before building the service. Network/community availability must never be required to use a pet or local assistant.

## Delivery and acceptance

| Gate | Expected result |
| --- | --- |
| **MVP 7 — pet** | One animated first-party companion, three modes, real voice/turn state and cancellation, distinct shortcuts, trusted approvals, independent full settings GUI, functional daemon with pet hidden, native X11 transparency/input/window checks and measured idle/active overhead. |
| **MVP 8 — packs** | Safe versioned manifest, multiple bundled choices, offline preview/import/switch/remove and creator kit, malicious/oversized/path-escape cases rejected, no influence on model/tool/privacy state. |
| **MVP 9 — community** | jfin.dev opt-in gallery/download/upload, attribution/rights, validation/integrity, moderation/reporting, remove/uninstall and tested offline fallback. |

MVP 4 local voice, MVP 5 unified context engine and permissioned desktop grounding and MVP 6 assistant qualification **remain the immediate product priorities**; their checks cannot be passed by an animation mockup.

## Open implementation decisions

1. Feasible Slint/X11 transparent/click-through renderer and narrowed native adapter.
2. Default mode, hotkey interaction, positioning and pointer click behavior.
3. Final manifest v1, state fallbacks, animation timing, assets/audio budgets and reduced motion.
4. Validated settings live reload versus restart.
5. jfin.dev pack identity, integrity, upload review, consent and moderation infrastructure.

Do not implement these unanswered choices speculatively or claim any native acceptance without measurements.
