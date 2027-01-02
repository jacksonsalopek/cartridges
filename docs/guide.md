# Using Cartridges

[Installation](installation.md) · [Layout](#layout-and-settings) · [Keyboard](#keyboard) · [Controllers](#steam-controller-and-gamepads)

## Adding and editing games

**Manage Sources** opens from the plus beside Sources, the collapsed sidebar or Settings. Steam, Heroic, Lutris and itch.io games appear automatically by default. Cartridges reads local installation records when you open the app, return to it or change a watched installation index. Turn off **Add installed games automatically** to refresh known games while holding new ones for review. Choose a new folder on the existing row to move a library. **Done** saves the settings. **Cancel** discards the draft.

**Review Games** opens the import preview with the draft folders and settings. Ctrl+I opens the preview directly. Confirm the games you want to add. Skipped and undone games stay unchecked until you select them again. Undo is available for the latest manual batch until another batch commits or the launcher closes. If a drive disappears, Cartridges keeps your games and replaces Play with **Reconnect**. Reattach the drive and use **Retry** on the affected folder.

**Add Game** takes an absolute executable path with individually quoted arguments. Review the argument preview before saving. Commands run directly, without an implicit shell. In **Edit Game**, use the source value beside a changed field to restore just that field, then choose **Save Changes**. Clearing the developer field explicitly keeps it empty across refreshes.

In Settings, **Copy an older library** previews the legacy folder before copying. See [migration and recovery](migration.md) for format limits, command review and restore instructions. Read [source compatibility](sources.md) before trying a launch. A store accepting a handoff does not establish how long the game ran.

## Layout and settings

Open **Settings** from the sidebar to choose Grid or List and the wide-window sidebar layout. Changes are saved immediately. You can also review game sources, restore hidden games, copy an older library and open the keyboard shortcuts there.

In Grid and List, click the **handle at the top center of the bottom bar** to show or hide Game Details at any window width. By default, the bar opens just enough to fit the cover with space above and below. Drag up or down to set a height the bar will remember. In a narrow window, scroll inside the pane to reach **Launch settings → Edit**. Play stays at the bottom.

[See Game Details in a narrow window](images/mobile-details.png)

On a controller, press **X** to focus the same bottom bar in Grid or List at any window width. The **left stick** and **D-pad** keep browsing the Gallery. The bar follows your selection. Use the **right stick** to scroll the selected game’s details, **X** to toggle favorite, **Y** for More actions and **B** to return to the selected game. If the bar was collapsed, it opens temporarily. If you already had it open, it stays open.

For the reading view, press **Ctrl+D** or choose **More actions → Game Details** with the mouse. Use Up and Down to scroll and Escape to return. This view opens as a dialog in windows narrower than 1020 logical pixels. Playlists always use the dialog.

Drag the right edge of the navigation sidebar to resize it between 200 and 400 px. The sidebar width and bottom bar height are saved independently. A smaller window temporarily limits them to leave room for browsing. Press Escape during a drag to cancel.

Tab to the bottom bar handle and press Enter or Space to toggle Game Details. Use Up and Down to resize the bar in 16 px steps, or Left and Right on the sidebar divider. Home and End select the minimum and maximum sizes.

When the sidebar is collapsed, select **Playlists** to expand it. Use Up and Down to browse playlists and Enter to choose one. If RetroArch has system filters, selecting **RetroArch** opens a dialog where you can choose a system or **All RetroArch games**. Press Escape to keep your current selection.

Below 1080 logical pixels, the sidebar opens over the library. Click the same button again, click outside the sidebar or press Escape to close it. Below 600 pixels the button stays in the header so the library can use the full window width. Returning to a wide window restores the saved preference. Click the scrollbar track to jump or drag the thumb to scroll. RetroArch entries use the system icon next to the game title.

The sort button opens a dropdown below the toolbar control. Choose **Last played**, **Date added** or **Title**. Use the arrow keys and Enter, or click an option. Escape and clicking outside close the menu without changing the order. Playlists keep their manual order.

Empty Playlists and Sources sections offer **New Playlist** and **Manage Sources**. If every game is hidden, Sources offers **View Hidden Games**. The selected title and history stay in place when you switch input devices. Wide layouts show the history alongside the title. Import confirmations briefly take the place of play history. Undo stays available for the session or until another import commits.

## Keyboard

| Keys | Action |
| --- | --- |
| F1, Tab, Shift+Tab | Shortcuts, next control, previous control |
| Ctrl+K, Escape | Search, dismiss a layer or clear search |
| Arrows, Enter | Select a game, play the focused game |
| Ctrl+B, Ctrl+1, Ctrl+2 | Toggle navigation, grid, list |
| Ctrl+D | Focus Game Details |
| Ctrl+N, Ctrl+E, Ctrl+I | Add, edit, import |
| Ctrl+F, Ctrl+H | Favorite, hide or restore |
| Ctrl+Shift+N, Ctrl+P | New playlist, edit membership for the selected game |
| Arrows, Space, Ctrl+Enter | Move in a picker, toggle a choice, confirm |
| Alt+Up, Alt+Down | Move a playlist entry with search cleared |
| Ctrl+Z | Undo a recent removal or the current import |

## Steam Controller and gamepads

Install the SDL3 runtime (`libSDL3.so.0`) for controller input. Cartridges can read a mapped gamepad directly or use the virtual gamepad that Steam Input provides. No Steam account or Steamworks integration is required for direct input.

**If Steam reacts to the D-pad while Cartridges has focus**, hold the right-side **Menu / Start** button on the Steam Controller to switch the default desktop layout to **Gamepad** mode. Release it and try the D-pad. Hold Menu again to return to Desktop mode. With a custom layout, check **Steam → Settings → Controller → Desktop Layout** for the equivalent binding. See the [Steam Input desktop layout notes](https://wiki.archlinux.org/title/Steam#Steam_Input).

In **Cartridges → Settings → Input**, **Steam Input detected** means the virtual controller is available. **Steam Input active** means Cartridges received its most recent input from that gamepad. Switching back to the keyboard or mouse changes the status to detected even if the gamepad remains connected.

Use the **left stick** or **D-pad** to move the selection. Tilt the **right stick** up or down to scroll the active view without changing the selection. A gentle tilt moves slowly. Push farther to scroll faster. Button hints follow the last input you use. Connecting a controller alone leaves the keyboard prompts in place. Move the mouse, click, scroll or press a key to switch back. The launcher releases gamepads while its window is inactive. Release held controls after switching back to the launcher.

**Steam Controller touchpads** can move the selection while Steam Input handles the buttons. Look for **Swipe a touchpad to navigate** under **Settings → Input**. Swipe down on either pad to move down one row. The library scrolls when the selection reaches the edge of the view. Lift your finger before pressing a button. Taps alone never launch games.

Cartridges uses [finger positions from SDL](https://wiki.libsdl.org/SDL3/SDL_GetGamepadTouchpadFinger). If Steam's virtual gamepad lacks them, Cartridges can use the pads on a single physical Valve controller alongside a single Steam Input gamepad. It skips pairing when several controllers could match. Pad clicks still follow your Steam layout.

If you feel haptics but the swipe hint is missing, check that SDL can access the physical controller. As a fallback, map the pad to the left stick for navigation or the right stick for scrolling in Steam’s Gamepad layout. A mouse mapping controls the pointer.

Press **B** or move left from the first column to focus the sidebar. Move up or down to choose a section and press **A** to open it. Press **B** or **Right** to return to the same game. Use **X** to expand or collapse the sidebar. In the mobile layout, **X** closes the drawer and **B** opens it again.

The table uses Xbox labels. When SDL reports a different button layout, the on-screen prompts follow the device.

| Button | Action |
| --- | --- |
| A | Play the selected game, select a control or toggle a choice |
| B | Return from Details, dismiss a dialog, clear a search, or move between the library and sidebar |
| X | Open Details, toggle favorite in Details, expand or collapse the sidebar, or toggle all import choices |
| Y | Edit playlist membership, open More in Details or for hidden games, create a playlist in the picker, or add a source folder in Import |
| LB / RB | Cycle through All Games, Favorites, playlists, populated sources and emulator systems. Hidden games require an explicit selection. |
| LT | Search the current section with the on-screen keyboard |
| RT | Open the sort dropdown. Move to an option and press A to apply it, or B or RT to cancel. |
| View (overlapping rectangles) | Show controller shortcuts |
| Menu (three lines) | Open Settings, save a form or confirm an import |

In **Search**, move to a character and press **A** to type. **X** deletes and **Y** adds a space. Results update as you type. Press **Menu** or **LT** to browse the results, or **B** to restore the previous query and selection. A physical keyboard also works. Use Enter to accept the query or Escape to cancel. Other text forms use the physical keyboard and the desktop file chooser handles paths.

For a Steam Input setup, Cartridges opts in to [SDL’s virtual gamepad support](https://github.com/libsdl-org/SDL/blob/release-3.4.22/src/joystick/SDL_gamepad.c#L3074-L3086) unless the session already sets `SDL_GAMECONTROLLER_ALLOW_STEAM_VIRTUAL_GAMEPAD`. The launcher leaves explicit preferences intact and removes its own default from commands it starts.
