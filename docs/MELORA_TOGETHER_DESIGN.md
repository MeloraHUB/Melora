# Melora Together — cross-platform UI and design specification

## Product rule

Melora Together is a capability inside Melora, not a second product embedded in it. It must look and behave like a natural extension of the existing player on every supported platform. Do not introduce a separate visual language, a standalone mini-app, or a parallel navigation system.

The feature is not complete until desktop and Android both use their existing platform UI foundations and the experience remains recognizably Melora.

## Existing design foundations to preserve

### Desktop (Windows, Linux, macOS)

- Build on the existing Rust Glass UI in `crates/rustify/src/ui_kit.rs`, `themes.rs`, `skin.rs`, `sidebar.rs`, and the player/navigation patterns.
- Reuse the active `Skin` (Glass or Spotify), `Look` sizing, active CSS/custom theme, accent/gradient, text/muted/faint colors, panel materials, corner radii, and spacing.
- Do not hardcode a new Together palette. Room status and role indicators must use existing semantic text/accent/muted colors and existing iconography.
- Prefer an integrated Now Playing/sidebar surface and compact player affordances over a new top-level destination. The room details can open as an existing-style panel or modal.
- Respect desktop keyboard focus, shortcuts, hover/pressed/disabled states, focus rings, and accessibility semantics.

### Android

- Build on the existing native Rust mobile UI in `crates/rustify-mobile/src/kit.rs` and `screens/player.rs`, not a WebView or a visually unrelated Android-only implementation.
- Reuse mobile typography, colors, spacing, touch targets, artwork treatment, bottom sheets, and navigation transitions.
- Room creation/joining and participant management must work on narrow screens without horizontal overflow. Use touch-sized controls and safe-area-aware layouts.
- Keep the same information hierarchy and wording as desktop, adapting the layout to touch and available width rather than inventing a second product flow.

## Shared interaction model

### Entry points

1. The primary entry point is in/near the existing Now Playing experience (desktop player/sidebar and Android player screen).
2. A compact, unobtrusive room/participants affordance indicates whether the user is not in a room, hosting, or listening.
3. Room details are opened contextually from that affordance. Do not add a permanent unrelated navigation tab just for Together.

### Room creation and joining

- Create room: a short, integrated flow that creates a room and exposes a shareable invite code/link and QR representation.
- Join room: accept an invite code/link and provide clear loading, invalid-code, expired-room, and connection-error states.
- Make the host/listener role explicit but visually quiet.
- Explain the key limitation before joining when a track cannot be played by a participant (catalog/market/availability or account restrictions). Never imply that audio is relayed by Melora.

### In-room surface

Show only information useful to the listening session:
- room name or host identity;
- participant avatars/initials and connected state;
- host/listener role;
- current track metadata and synchronized playback status;
- connection/reconnecting state;
- invite/share action;
- leave room action, and end room for the host.

Host playback controls remain the existing Melora controls. Listeners see the synchronized state and a clear indication that playback is controlled by the host. Do not duplicate the whole player or create a second queue.

### Playback synchronization

- The existing local player remains responsible for decoding and output on each device.
- The room protocol carries track identifiers/metadata, host-authoritative commands and timing state only; it must never transport or proxy copyrighted audio.
- On a listener device, resolve the track through that user's authorized local playback session. If unavailable, show an actionable unavailable-track state and recover cleanly when the host changes track.
- Reconnection restores the latest room snapshot. Show a restrained reconnecting indicator and avoid flashing/rebuilding the whole screen.
- Keep seek, pause/resume, next/previous and track-change semantics consistent with the existing player.

## Responsive behavior

| Context | Presentation |
|---|---|
| Desktop wide | Compact room status in Now Playing; details in the existing sidebar/panel system |
| Desktop narrow | Contextual popover/modal or expanded panel; no forced permanent third column |
| Android | Compact room status in player; details in a native bottom sheet or dedicated in-flow screen |
| Small Android | Stack participants and actions vertically; keep primary action reachable and prevent clipped controls |

The same labels, state model, icons, and action ordering should be used across platforms wherever the interaction permits.

## Visual and motion rules

- No new font, icon family, color palette, card language, or decorative brand treatment.
- Follow the selected Glass/Spotify skin and custom theme automatically.
- Match existing corner radii, panel materials, shadows, spacing, typography hierarchy, and artwork presentation.
- Use subtle transitions consistent with existing navigation. Honor reduced-motion settings and low-quality rendering modes.
- Presence indicators must not rely on color alone; pair state with text/icon/accessibility labels.
- Avoid excessive badges, gradients, glow, confetti, or persistent animation. Together should blend into the existing player.

## Localization and accessibility

- All user-facing strings must use the existing localization systems for desktop and Android.
- Support keyboard navigation and focus indication on desktop; touch targets and screen-reader labels on Android.
- Announce connection changes and unavailable-track errors accessibly without repeatedly interrupting playback.
- Provide meaningful empty, loading, error, offline, reconnecting, host-ended, and participant-left states.

## Implementation sequence

1. **Design integration primitives:** define shared room UI state/view models and platform-specific adapters using existing design systems.
2. **Desktop integration:** add the room affordance and contextual room surface to the existing Now Playing/sidebar flow.
3. **Android integration:** add equivalent affordance and room sheet/screen to the existing mobile player.
4. **Behavior parity:** align labels, role semantics, errors, invite flow, participant states and playback behavior.
5. **Verification:** run desktop and Android tests/builds; add UI/state tests for narrow layouts, theme/skin changes, reconnecting, unavailable tracks, and accessibility labels. Capture screenshots on Windows, Linux, macOS and Android and compare against existing Melora screens.

## Acceptance criteria

- Together is discoverable from the existing player without a separate product-like section.
- It visually follows both existing desktop skins, all custom themes, and Android's existing visual system.
- Windows, Linux and macOS desktop layouts are consistent with one another.
- Android is touch-native but shares the same design language, information hierarchy, terminology and room states.
- No hardcoded independent Together palette or duplicate player controls.
- No audio relay; each participant uses their own authorized local playback.
- Loading, error, reconnecting, empty-room and unavailable-track states are designed and tested.
- The feature is not considered finished until all supported platforms pass CI and receive visual verification.
