# tessera performance budget

Goal: lowest possible CPU and RAM. Resident shell component, so idle cost is the metric.

## Budgets (enforced by review, measured before release)
- Idle CPU: 0.0% (no timers, no polling; blocking `GetMessageW` loop only)
- Idle private working set: < 10 MB while menu hidden
- Menu open: < 40 MB, first frame < 50 ms
- Release binary: < 2 MB

## Rules
1. Event-driven only. Use change notifications, shell hook events and `WM_*` messages, never polling or sleep loops. Exceptions: a single 60 s-aligned timer for the clock, and a popover animation timer that exists only for the ~167 ms open or ~100 ms close of Start or a popup.
2. Allocate UI (swap chains, bitmaps, icon caches) on show, free on hide.
3. Icons and indexes load lazily and live in a bounded LRU cache.
4. No async runtime, no web view, no GC runtime. Native Win32 + Direct2D/DirectComposition.
5. Release profile: `opt-level = "s"`, fat LTO, `panic = "abort"`, stripped.
6. Search index: on-disk, memory-mapped, loaded on demand.

## Measuring
- `Get-Process tessera | Select CPU, PrivateMemorySize64, WorkingSet64`
- Task Manager "Memory" column is private working set; check with menu hidden and shown.

### Config reload memory

On current Windows 11, run the offscreen release profile without launching the bar:

```powershell
cargo test -p tessera --release --bin tessera reload_memory -- --ignored --nocapture --test-threads=1
```

The profile draws a 1920 px bar with four window entries and cycles between zero pins at
24 px and 20 System32 app pins at 64 px with titles. It reports private working set, private
commit, Win32 heap totals, and handles. It uses the real shell icon extraction and GDI+
paths without opening the bar or touching the saved config.

Reload replaces the pin and tile vectors and drops stale scaled images. Paint and input
share cached button rectangles, and each tracked window stores one measured title width.
`shellimg` has no app-owned cache. GDI+ stays initialized for the process lifetime.

One opaque run measured private working set at 2,324 → 4,076 → 3,688 KiB. After five
cycles it was 3,716 KiB. Handles returned to 56 GDI and 6 USER, and the default heap's
allocated bytes settled at 598 KiB across reloads. The first heavy load warms Windows
graphics and Shell paths, and heap commit can stay above the live allocations. The probe
does not attribute every resident page or reproduce the full on-screen delta.

The alpha bar releases its DIBs at resize. Before the smaller repaint, private working
set measured 4,976 KiB before the fix and 3,724 KiB after it. In trials,
`HeapCompact` reduced private working set by at most 4 KiB, so reload leaves the default
heap alone. See [Microsoft's HeapCompact documentation](https://learn.microsoft.com/en-us/windows/win32/api/heapapi/nf-heapapi-heapcompact).
