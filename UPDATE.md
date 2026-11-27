# tessera — update notes

User-facing changes only. See CLAUDE.md section 5 for how to write them.

## 0.1.0 — Unreleased

- Pins the intended app even if windows change while its menu is open

- Labels the folder search toggle clearly

- Uses less CPU when opening Start and indexing search results
- Restores the bar and its window and pin lists after Explorer restarts
- Rescales the bar, icons and text when the display scale changes
- Repositions the bar when the display layout or available work area changes
- Moves the bar out of the way of fullscreen apps and restores it when they close
- Keeps the bar below fullscreen apps on its display and restores it when they minimise
- Improves Start menu launch, search and selection behavior
- Closing Start hands focus back to the app you were using
- Adds a taskbar that sits on the screen edge and keeps other windows clear of it
- Shows running windows as icon buttons, grouped under the pinned app they belong to
- Pins apps and folders to the taskbar from your own grids
- Opens a group slot as a popup, so one slot can hold a whole set of apps
- Group and overflow popups use the Windows 11 look: rounded corners, shadow, larger rows
- Group and overflow popups widen to fit long names, and sit 12 px from a floating bar
- Adds a Start menu with pinned tiles and search over apps and folders you choose
- Sorts search results by relevance, name, date modified or size
- Adds a settings app for theme, taskbar position and size, grids and search folders
- Reloads the taskbar as soon as you change a setting
- Follows the Windows light or dark mode and accent colour when the theme is set to System
- Lets you pick your own accent, bar colour and text colour
- Scales icons, buttons and the bar together with the icon size setting
- Sets the corner roundness of buttons and the spacing between them
- Hides the Start button or the clock, and shows 12 or 24 hour time with or without the date
- Shows settings in plain words, grouped into sections, with a reset for appearance and taskbar
- Starts tessera with Windows from the new General page in settings
- Shows the clock date and time in your Windows region format
- Keeps a copy of a settings file it cannot read as config.json.bad instead of losing it
- Bar buttons show hover and pressed states
- Hovering a taskbar button shows the window title, the pin name or today's date
- Tells you when Start with Windows points to another copy of tessera
- Highlights the active app with a larger, squarer button and a thicker accent line under it
- Shows changes made to the settings file outside the settings app while it is open
- Keeps edits made elsewhere when you save, and saves a copy of the other version on a clash
- Keeps filled slots when you make a grid smaller
- Sets how see-through the bar, popups and Start menu are with the opacity setting
- Adds Acrylic and Mica backdrops behind the bar, popups and Start menu
- Floats the bar off the screen edge with rounded corners and an adjustable margin
- Picks readable white or black text automatically when you set your own bar colour
- Outlines the Start search box and keeps typing in it visible on a translucent menu
- Draws text on translucent bars and menus with natural, evenly spaced letters
- Keeps vivid custom text colours true at letter edges, with no faint light fringe
- Brings back the Start search hint when you clear the box, and hides it while typing with an IME
- Clicking anywhere in the Start search box puts the cursor in it
- Keeps the selected grid and file warnings when settings reloads outside changes
- Taskbar buttons can show the window title next to the icon, or down the bar on side bars
- Buttons that do not fit shrink, then move into an overflow menu instead of under the clock
- Shows a generic app or folder icon on pins whose target is missing
- Start opens next to its button on every screen edge and stays in the monitor work area
- Clicking the Start button again closes the menu and keeps it closed, however fast you click
- Shift+click on Start opens the Windows Start menu even while tessera's Start is open
- Moves through Start tiles and search results with the arrow keys and opens them with Enter
- Finds Store apps such as Calculator in Start search, even without a shortcut
- Start menu has a power button with lock, sign out, sleep, restart and shut down
- Asks before signing out, restarting or shutting down from the Start power button
- Start menu opens tessera settings from its footer
- Reaches the Start footer buttons with Tab or Down and opens them with Enter
- Scrolls the Start menu's pinned tiles with the mouse wheel or the arrow keys
