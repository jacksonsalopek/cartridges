# Cartridges for Linux

**RFC 001 · Draft for review · 30 December 2026**

Source management, recovery, per-field edits and controller navigation below incorporate [Draft 2](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=407-5955).

## Decision requested

Build a standalone Rust and GPUI successor to Cartridges. Let people bring an existing library forward, find and launch a game from any supported source, and arrange games into playlists. Distribute it independently of Steam. Core launcher features work without a Cartridges account, a Steamworks App ID, or a hosted service.

**A launch from the grid.** Hades is selected. Collapse the sidebar to fit another game in the row. Hover over Firewatch and click its Play button. Firewatch launches once, while Hades stays selected. Add Hades to Quick Sessions without leaving the grid.

| **Proposed decision** | **Consequence** |
| --- | --- |
| Keep the library on the device. | Browsing, editing, playlists and history survive a network outage. A source may still require sign-in to run a game. |
| Treat each source entry as a distinct game. | Two copies with the same title keep separate commands, artwork, playtime and playlist membership. |
| Ship the launcher independently of social features. | Reserve the friends UI for a verified provider. A build with no provider has no empty status slot. |
| Migrate by copying into a new database. | The old installation remains usable. Migration can be previewed and retried. |

**Review scope.** The [Figma page](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=377-17899) defines visual intent. The sections below propose production behavior, including cases the prototype does not exercise. The sample libraries, people and activity are fixtures. This document records a proposal, with no benchmark or compatibility results implied.

### Alternatives considered

Continuing the GTK implementation would preserve more existing UI code but require a separate component system from the other GPUI apps. A clean Rust implementation gives the apps a common toolkit at the cost of rebuilding import adapters and validating migration. A single canonical game record across stores would simplify browsing, but a title match is too weak to choose which copy to run. Start with distinct entries and defer explicit linking.

### What carries forward

The [archived project](https://github.com/kra-mo/cartridges) combined a Python and GTK interface with manual game entries and multiple importers. Its maintainer describes the rewrite branch as incomplete. Use the [v2.12.1 release](https://github.com/kra-mo/cartridges/releases/tag/v2.12.1) as the first migration fixture. Check real released data before committing to a reader.

| **Release boundary** | **Commitment** |
| --- | --- |
| First Linux release | Manual entries, automatic local discovery for Steam, Heroic, Lutris and itch.io, optional review, controller navigation, custom covers, search, sorting, grid and list, favorites, hidden games, playlists, launch and trustworthy history. |
| Follow-up candidates | Bottles, Legendary, RetroArch, Flatpak game discovery, desktop entries, GNOME search, external metadata, remote and animated covers. Preserve recoverable legacy entries even when their adapter is deferred. |
| Outside this proposal | Installing, patching or uninstalling games, cloud saves, achievements, chat, automatic playlist playback and multiplayer session joining. |

## Library and navigation

[Expanded grid](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=383-573) · [Collapsed grid](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=393-1564) · [Hover and Play](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=393-1875) · [List and details](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=384-482)

### Layout contract

The expanded and collapsed sidebar references use a 1280 × 760 window. Game Details expands upward from the bottom bar without changing the number of columns. Measurements are logical pixels. Scale through the toolkit, preserving the artwork ratio and keeping source icons beside titles in either sidebar state.

| **At reference size** | **Expanded** | **Collapsed** |
| --- | ---: | ---: |
| Navigation width | 256 | 64 |
| Grid or list width | 1024 | 1216 |
| Grid inset on each side | 22 | 23 |
| Columns | 6 | 7 |
| Cover size | 150 × 225 | 150 × 225 |
| Horizontal gap | 16 | 20 |
| Toolbar / action row | 94 / 64 | 94 / 64 |

For a grid width `W` after navigation, fit `max(1, floor((W - 44 + 16) / 166))` columns. Keep a minimum 22 px inset on each side. Share remaining space between gaps up to 20 px, center the row, and give a partial final row the same starting edge. The last cover must never clip. Keep the selected game in view when the window reflows. Persist explicit sidebar and view preferences. A temporary collapse at narrow widths must not overwrite the user's preference.

Choosing Playlists on the collapsed rail expands the sidebar or opens the drawer at narrow widths. When system filters are available, choosing RetroArch from the rail or drawer opens the RetroArch systems dialog. The expanded desktop sidebar shows the filters under RetroArch when the source or one of its systems is selected. Keep the current scope and game selected until the user chooses a row.

Each 251 px tile holds the cover, an 8 px gap and an 18 px title line. Reserve space for the source mark and favorite indicator before ellipsizing the title. On a narrow window, collapse navigation, move secondary actions to overflow and present details on demand. Keep Play, search and the selected title available. The minimum window is 360 × 480.

**Visual language.** Use the same compact controls and restrained red accents as the Routing and Mixer references. Use Noto Sans, a black canvas, #0B0B0B navigation, #3E3E3E dividers, #EEEEEE primary text and #A7A7A7 secondary text. The heading is 26/34 bold, title labels 13/18 semibold and metadata 12/18 regular. Use #D6131C for Play, #351718 for active rows and #E48182 for focus and favorite accents. Pair color with an outline, icon or label.

### Selection and input

- **Single click** selects by stable game ID. The 64 px bar shows title, last played, known playtime, optional activity, favorite, playlist, edit, overflow and Play. Omit unknown metrics and their separators. There is no update indicator.
- **Hover** dims only that cover and reveals a centered Play button. Pointer movement never changes selection. The button consumes the click and dispatches its own game ID. Clicking the rest of the tile selects it.
- **Keyboard** uses Ctrl+K for search, arrows for selection and Enter to play the focused game when the library has focus. Text inputs and dialogs own their keys. Escape closes the topmost layer before clearing search. Restore focus to the invoker after dismissal.
- **Grid and List** share an expandable bottom bar for the selected game’s artwork, developer, release year, description and launch settings. At every width, center a horizontal handle on the bar’s top edge. Move launch settings below the game summary when the Gallery is narrower than 760 px. On a Grid selection change, ease the border from 8 px outside the new cover to 4 px over 160 ms. Keep the cover still. List uses 48 px rows. Keep selection, search, sort and scope across view changes.
- **Bottom bar** starts collapsed. Click the handle to reveal the cover with 20 px of padding above and below. The default height above the fixed action row is 208 px for a 112 × 168 cover and 160 px for an 80 × 120 cover when the Gallery is narrower than 540 px. Ease the height and fade the cover gradient across the details and action row together over 200 ms. Keep the controls in place and draw a single border at the top. Drag to resize between 144 and 480 px, leaving at least 160 px to browse or 128 px in the mobile layout. Drag below the minimum to collapse. Remember visibility and manual height independently of the navigation sidebar.
- **Game Details** opens temporarily when the bar is collapsed. In Grid and List, controller X and the controller’s More menu focus the same expandable bar at every width. Keep the Gallery visible and place Back, Favorite and More in the action row. The left stick and D-pad continue to browse the Gallery. Each newly selected game opens at the top of its details. The right stick scrolls the details. B returns to the same game and restores the prior bar visibility. Ctrl+D and the pointer’s More menu open the reading view, which uses a dialog below 1020 px. Playlists use the dialog for all inputs.
- **Accessibility** requires a visible focus ring, named icon buttons, spoken source and selection state, and keyboard alternatives for every drag or hover action. Test with Orca and reduced motion.

### Controller navigation

In the [controller layout](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=412-6156), the D-pad and left stick use the current number of columns. The right stick scrolls the active view continuously at a speed set by its vertical deflection. Scrolling preserves the selection. Left from the first column or B focuses the sidebar. X toggles its width while keeping sidebar focus wherever a rail is available. On mobile, X closes the drawer. Return to the game by ID. A plays once, X opens Details and Y opens playlist membership. In dialogs, A activates the focused control and B closes the innermost layer. Keep input inactive while the launcher is unfocused and require neutral input on return.

### Filtering and counts

All Games excludes hidden titles. Favorites, playlists, source scopes, artwork mosaics and search also omit them. Hidden is the only place to browse and restore them. Hiding preserves favorite state and playlist position. Counts reflect eligible items in each scope before search. The results heading reflects the active query.

Match case-insensitively on normalized title and developer. Sort by last played, date added or title, breaking ties by title and then ID. Unknown dates sort last. If selection disappears, select the next visible item at the same index, then the previous item. With zero results, clear selection and show Clear Search or, for a new library, Add Game and Import Games.

## Import and editing

[Manage Sources](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=412-5979) · [Reconnected](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=413-6468) · [Restore a field](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=412-6076) · [Scan preview](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=386-813) · [After import](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=388-1144) · [Collapsed result](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=396-2503) · [Manual entry](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=388-1082) · [Edit Game](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=388-1023)

### Discover, review, commit

Use the Sources plus in both layouts to open Manage Sources. Default to automatic additions for enabled stores. Keep sort, selection and scroll position during startup, return and file-change scans. With automatic additions off, refresh known entries and hold new games for review. Done saves settings. Cancel discards draft changes.

1. **Discover.** Let users enable sources and choose roots independently. Check conventional native and sandbox locations, respecting permissions and explicit overrides. Scan local metadata in background tasks. Never run a discovered command during a scan. Cancel outstanding work when the user leaves.
2. **Review.** Freeze candidates when Review Games opens. Separate new, known, unavailable and invalid entries. Default valid new items to selected unless previously declined or undone. Offer Select All, Deselect All and per-game toggles. Show errors beside their source with Choose Folder and Retry. A failed source must not block the others or mark its games missing.
3. **Commit.** Revalidate the preview against the current library. Insert the selected new records, batch membership and exclusions for declined keys in one transaction. A duplicate discovered since preview is skipped and reported. Cancel writes nothing. Repeated or overlapping scans cannot create a second copy of the same source entry.
4. **Confirm.** Return to All Games, sorted by Date added, with the first new game selected. Preserve sidebar state. Show the imported count and Undo in the bottom bar. The reference goes from 12 to 18 visible games, with Balatro selected. If nothing was added, retain the prior view.
5. **Undo.** Keep the last committed batch reversible until another import commits or the session ends. Remove only rows that batch created and their playlist references. If any were edited, played or added to playlists, preview the impact and allow keeping those entries. Restore the previous view when still valid. Suppress undone games until explicitly selected in Review Games. Never delete a game installation or modify a source database.

### Source contracts

| **Adapter** | **Candidate identity inside a stable source profile** | **Launch responsibility** |
| --- | --- | --- |
| Steam | Steam game App ID found in an installed manifest | Pass the numeric ID to the registered Steam handler. Cartridges needs no App ID of its own for this handoff. |
| Heroic | Store namespace and store game ID | Ask Heroic to use its configured runner and prefix. |
| Lutris | Persistent game record ID | Launch that record through Lutris. |
| itch.io | Local installation ID | Resolve the installed target through a tested itch integration. |
| Manual | Locally assigned UUID | Start the chosen executable with explicit arguments and working directory. |

These identifiers and launch paths are adapter proposals. Verify their stability with two scans, a moved root and an actual launch on each supported package. If identity is ambiguous, require review. A matching title or install path alone cannot establish identity.

**Rescan.** Refresh only source-owned fields. Keep user overrides, history and playlist membership. A complete scan that loses an installation marks it unavailable and offers Locate or Rescan. Reappearance under the same identity reconnects it. Keep games in place during an outage and offer Reconnect. Retry only the affected profile and report how many games are available again. Revoking access leaves the library intact.

**Add and edit.** Require a nonblank title and a valid launch target. Support developer, working directory, cover, hide and a dedicated GPU preference where the runner supports it. Keep errors inline and preserve edits on failure. Saving an override never changes source identity. Show the provider value beside each local edit. Restoring a field removes only that override on save. Allow an explicitly empty developer. Refresh inherited fields without overwriting draft edits.

**Artwork.** Prefer a chosen cover, then local source art, then a generated title placeholder. A bad image affects one tile. Remote artwork and animation controls in the import mockup are future options. Hide them until a provider, permission model, cache policy and reduced-motion behavior are ready.

## Launch and history

Every Play control dispatches `Launch(game_id)`. Resolve the latest target, validate it, and allow one pending request per game. Associate results with a unique attempt ID. Late callbacks cannot update the wrong selection or finish a newer attempt.

| **Evidence** | **User feedback** | **History rule** |
| --- | --- | --- |
| Launch requested | Disable duplicate launches for that game and show Starting. | No history change. |
| Source accepts handoff | Briefly show Opened in Steam, or the equivalent source. Re-enable Play when the handoff completes. | Record dispatch separately. Acceptance alone proves neither gameplay nor duration. |
| Game process or provider session confirmed | Show Running where supported. | Set last played at session start. Count duration once on confirmed end. |
| Missing target, denial or timeout | Explain what failed and offer Retry, Edit or Locate as appropriate. A timeout means status unknown. | Keep previous playtime. Ignore late duplicates and never invent an end time. |

Use a monotonic clock for local session duration and UTC for stored timestamps. Prefer authoritative source totals when available. Never add measured sessions to an overlapping source total. Show **Never played** only for known unplayed games. Omit unknown history. Closing Cartridges must leave running games alone.

Launch typed targets only. Parse manual arguments into a previewable argument vector, without implicit shell evaluation. Reject unsupported shell syntax with an explanation. Allow only approved URI schemes and provider-specific identifiers. Imported custom commands require review before first execution. Keep paths, launch arguments and credentials out of diagnostic logs by default.

## Playlists

[Up Next](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=402-7302) · [New Playlist](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=401-3484) · [Add to Playlist](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=401-3707) · [Edit Games](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=401-2833)

A playlist is an ordered set of library IDs spanning any supported sources. Playing an entry launches one game. The order stays put after launch.

- **Create.** Use the sidebar plus, New Playlist or Add to Playlist. Preselect the originating game when applicable. Require a trimmed name unique under case folding. Allow empty playlists. The picker shows a live selected count. Cancel discards the draft.
- **Manage membership.** Check several playlists for one game, or edit several games for one playlist. Done commits the whole change. Preserve the order of retained games and append new ones in selection order. Refresh the sidebar, picker, mosaic and active list together.
- **Reorder.** Drag a grip to an insertion point or use Alt+Up and Alt+Down on a focused row. Keep focus on the moved game and announce its position. Escape cancels a drag. Reordering visible games preserves hidden entries in their original slots.
- **Remove.** The minus control removes membership only. Offer Undo. Rename preserves the playlist ID. Deleting a playlist requires confirmation and leaves every game, favorite and installation intact. If the current playlist disappears, return to All Games.
- **Navigate.** The expanded sidebar shows names, eligible counts and mosaics from the first four visible covers. When opening Playlists from the rail, focus the current playlist if available, otherwise the first playlist or New Playlist. An empty playlist offers Edit Games. If every member is hidden, use a neutral placeholder and reveal no hidden titles.

**Worked example.** Hades belongs to Up Next (7). Add it to Quick Sessions (4) and press Done. The counts become 7 and 5. Move Hades to the top, then remove it from Up Next. The counts become 6 and 5. Hades stays in the library and retains its favorite flag and history.

The Figma prototype uses a prefilled Weekend Picks name and demonstrates swapping the first two rows. Production must support arbitrary names, any number of playlists and movement between any two positions.

## Friends and privacy

[Steam friends popover](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=401-3889) · [Selected game in a playlist](https://www.figma.com/design/9O6ypUHXfnxBnPz59TR8JM/Jackson-s-Random-Stuff?node-id=402-7302)

**Proposed release decision.** Keep presence optional and off by default. Ship the first build without live Steam presence unless a supported integration passes the checks below. Both library imports and launches remain independent of this decision.

| **Route** | **What it provides** | **Decision** |
| --- | --- | --- |
| Steamworks client API | [GetFriendGamePlayed](https://partner.steamgames.com/doc/api/ISteamFriends#GetFriendGamePlayed) can report a friend's current game. [Initialization](https://partner.steamgames.com/doc/sdk/api) depends on a configured App ID and a licensed account. | Exclude from the independent build. |
| Steam Web API | [Standard keys](https://partner.steamgames.com/doc/webapi_overview/auth) can be issued without a publisher App ID. [GetFriendList and GetPlayerSummaries](https://partner.steamgames.com/doc/webapi/ISteamUser) give a privacy-limited snapshot. A private list can return 401. Valve documents summaries for website display. | Investigate only after confirming permitted use for this desktop experience. A proxy alone does not establish permission. |
| Unofficial client session | A separate authenticated session adds account handling, compatibility and support risks. | Exclude. Never scrape a running client, read its cookies or request its password. |

[Steam OpenID](https://partner.steamgames.com/doc/features/auth) proves identity. It grants no general access to friends-only activity. Respect the [Web API terms](https://steamcommunity.com/dev/apiterms), including key confidentiality. Never bundle a shared key or ask users to send one to a service.

### Provider contract

A future provider must demonstrate authorized access, stable game IDs, user consent, revocation, bounded refresh costs and privacy behavior with two test accounts. Confirm the terms for the exact distribution model before enabling it. Use fixtures for development.

- Request one snapshot per connected account, independent of grid size. Return provider, account scope, observation time, expiry, and visible friends with provider game IDs. Index by provider and game ID. Never join by display title.
- With fresh matching data, show up to two avatars and the count of **visible friends playing the selected game**. The popover lists those people first, then visible friends in other games. Never imply a joinable session.
- With zero matches, no mapping, stale data, denied access, a disconnected account or a network failure, remove the indicator and divider. Never substitute a zero for inaccessible data. Keep provider diagnostics in Settings.
- Discard stale selections and account generations. On disconnect, clear snapshots and avatars from memory immediately. Store no friend activity history. Keep provider traffic opt-in and off the launch path.

## Implementation design

### Rust and GPUI boundaries

Use [GPUI](https://gpui.rs/) for rendering, focus and input. A window owns its navigation scope, query, selection, focus and scroll anchor. A shared library service owns durable changes. Views send typed actions and observe committed results. They never parse manifests or write files during rendering.

| **Boundary** | **Responsibility** |
| --- | --- |
| App and views | Route actions, render visible rows, restore focus and display recoverable errors. Share the game tile, title line and action bar between states. |
| Library | Apply identity, overrides, filtering, ordering and count rules. Publish a new revision only after commit. |
| Source adapters | Discover roots, return cancellable scan results and build validated launch plans. Advertise supported capabilities per installation. |
| Launch coordinator | Deduplicate requests, perform handoffs, reconcile session evidence and report failures. |
| Persistence and artwork | Serialize writes, run migrations, decode bounded thumbnails off the UI thread and evict disposable cache entries. |
| Optional presence | Supply expiring snapshots. An unavailable implementation makes no requests. |

Tag scans and searches with monotonically increasing generations. A superseded result may populate a safe cache but cannot replace current results. Virtualize by row with one overscan row on each side. Cancel obsolete artwork jobs and bound decoded image memory. Keep the last valid view while a background operation is in flight.

### A launch through the stack

The Firewatch overlay sends `Launch(firewatch_id)` to the same handler as the bottom bar. The coordinator reads that ID once, resolves its Steam target and marks that ID pending. A GPUI background task returns `LaunchResult(attempt_id, game_id, outcome)`. The handler updates only the matching attempt. A later selection change cannot redirect the result to Hades.

### Durable state and invariants

Use [SQLite transactions](https://sqlite.org/lang_transaction.html) and enable foreign keys on every connection. Keep the database and user-supplied artwork under the app's [XDG data directory](https://specifications.freedesktop.org/basedir/latest/). Store regenerable thumbnails under the cache directory and layout preferences under the config directory. Save discovery settings alongside the library.

| **Logical record** | **Required fields and invariant** |
| --- | --- |
| Source profile | Stable ID, adapter, root, enabled state, last successful scan. A path change preserves profile ID. |
| Game | UUID, profile ID, external key, imported metadata, target, availability, added time. Unique by profile and external key. Give manual entries their own keys. |
| Game preferences | Game ID, sparse field overrides, favorite, hidden, custom cover reference. User choices win on rescan. |
| Discovery exclusions | Profile ID and external key, optionally linked to the manual batch. Reviewed skips can exist without a game record. |
| Playlist and entry | Playlist ID, name, normalized name, revision. Each entry has playlist ID, game ID and position. Unique membership and position per playlist. |
| Import batch | Batch ID, created game IDs, initial revisions and prior view state. Undo checks for changes before deletion. |
| Launch attempt and session | Attempt ID, game ID, dispatch result and optional confirmed start, end and evidence source. One completed duration per session. |
| Migration mapping | Source dataset ID, original record key and destination ID. Reruns reuse mappings and never silently merge titles. |

Reorder by stable ID against the playlist revision. In one transaction verify membership, replace the affected order with dense positions, and advance the revision. A conflicting revision reloads the current order and explains why the move was not saved. Derive visible counts from membership rather than maintaining independent counters.

### Migration and packaging

- **Preview a copy.** Inspect a user-approved legacy folder read-only. Detect its version and produce counts of ready, conflicting, unsupported and malformed records. Unknown formats stop with a report. Validate paths and sizes before copying any artwork.
- **Preserve intent.** Map titles, source keys, launch settings, dates, favorites, hidden state and custom artwork when present. Keep unsupported games as disabled entries with repair actions. Preserve unrecognized records in the original and list them in the report. Never execute imported content.
- **Recover safely.** Stage a fresh database and copied assets. Verify counts, foreign keys and artwork references before activation. Cancel or failure leaves the active library untouched. Back up the current database before future schema changes and test restore with a prior build.
- **Distribute independently.** Start with a native Linux package for integration testing. Qualify Flatpak separately. Test [sandbox permissions](https://docs.flatpak.org/en/latest/sandbox-permissions.html), user-selected roots and [URI portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.OpenURI.html) handoffs. File access alone does not establish that a host process can launch. Report unsupported combinations explicitly. Avoid blanket host access as a default.
- **Release identity.** Cartridges is the working name. Choose a distinct application ID and data path before packaging. Review naming, upstream licensing and artwork redistribution rights before publishing. Reference covers and sample avatars stay in the design fixtures.

## Release gates

### Acceptance tests

Run the following against reproducible local fixtures. The two hidden records are separate from the twelve visible games. Network and provider tests must also run with access denied.

| **ID** | **Exercise** | **Expected result** |
| --- | --- | --- |
| UI-01 | At 1280 × 760, collapse and restore the sidebar with Hades selected. | Six, seven, then six covers per row. At 1845 px wide the sequence is nine, ten, nine. Expanding Game Details preserves the column count. Every cover remains 150 × 225. No title loses its source icon. |
| UI-02 | Hover Firewatch while Hades is selected, then click Play twice during dispatch. | Exactly one Firewatch request. Hades stays selected. Keyboard activation reaches the same launch path. |
| UI-03 | Search, switch to list, hide the selected game, then restore it through Hidden. | The query survives the view switch. Counts and focus reconcile. Prior playlist positions return. |
| IMP-01 | Scan 12 known and six new games. Commit, rescan and undo. | Visible counts are 12, 18, 18 and 12. Only new IDs and their membership links are removed on confirmed undo. |
| IMP-02 | Lose access to Lutris during a scan. Import other results and repeat after restoring access. | Existing titles survive, the failed source is identified and retry creates no duplicates. |
| IMP-03 | Install another game while browsing. | Discover it once without changing focus, sort or view. |
| EDIT-01 | Edit the developer, refresh the source title, restore the developer and restart. | Show the latest title and developer. Preserve other edits and playlist positions. |
| PAD-01 | Navigate the visible grid columns, focus Details, use the sidebar and open a picker. | Focus returns by ID. Held activation never launches twice. |
| PL-01 | Perform the Hades example, reorder the last row to first by keyboard, then restart. | Membership, counts and manual order persist. Canceling another edit changes nothing. |
| PL-02 | Hide a playlist member, reorder visible games, restore the member and delete the playlist. | Its reserved position survives. All games remain installed and in the library. |
| RUN-01 | Simulate a missing runner, a URI handoff and a confirmed process exit. | Only a confirmed session accrues time. Retry is available after failure. |
| SOC-01 | Use two matching friends and two others. Expire the snapshot, switch games, then deliver an old response. | Initial count is two. No stale names, misleading zero, empty divider or delayed launch. |
| MIG-01 | Interrupt migration, retry twice, compare the original and open a backup. | No changes to the original, no duplicates, and a working recovery path. |
| A11Y-01 | Complete import, launch and reorder without a mouse at 100% and 150% scale. | Focus remains visible and predictable. Orca reads the selected title, source, action and resulting position. |

### Performance targets

These are proposed budgets. Record the reference laptop, GPU, driver, compositor and package before measuring a release build with 10,000 fixture entries and a warm thumbnail cache. Measure separately on Wayland and X11.

- Cold process start to a keyboard-responsive cached library within 1.5 seconds at p95 across 30 starts. No scan or network request blocks first paint.
- Search input to updated visible results within 100 ms at p95 across 100 queries. During a 30-second scroll at 60 Hz, target p95 frame time at or below 16.7 ms.
- Click to visible launch feedback within 100 ms at p95 across 100 simulated attempts. Exclude the external game's own startup time.

### Delivery sequence

| **Milestone** | **Exit criterion** |
| --- | --- |
| A · Feasibility | Parse a released fixture read-only, prove one real handoff per proposed source on native Linux and document Flatpak gaps. |
| B · Library | Deliver an internal build with both layouts, editing, import, undo, search and launch. Pass UI, IMP and RUN tests. |
| C · Personalization | Finish playlists, migration, keyboard support and recovery. Pass PL, MIG and A11Y tests. |
| D · Independent release | Publish a tested package matrix, performance results, migration limits and rollback instructions. Verify the hidden state with no provider and run SOC-01 with a simulated provider. Live presence has a separate approval gate. |

### Questions for review

- **Distribution.** Is native Linux sufficient for the first public release if Flatpak cannot hand off every source? The proposal favors a native release with published compatibility limits.
- **Migration coverage.** Which older installations need fixtures beyond v2.12.1? Start with that release and accept additional formats only after round-trip preservation tests.
- **Social scope.** Would a partial public-activity count be useful if it systematically misses friends-only activity? The recommendation is to omit the count until its coverage, privacy and permitted use are understood.
