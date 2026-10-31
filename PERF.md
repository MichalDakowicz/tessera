# tessera performance budget

Goal: lowest possible CPU and RAM. Resident shell component, so idle cost is the metric.

## Budgets (enforced by review, measured before release)
- Idle CPU: 0.0% (no timers, no polling; blocking `GetMessageW` loop only)
- Idle private working set: < 10 MB while menu hidden
- Menu open: < 40 MB, first frame < 50 ms
- Release binary: < 2 MB

## Rules
1. Event-driven only. Use change notifications, shell hook events and `WM_*` messages, never polling or sleep loops. One exception: a single 60 s-aligned timer for the clock.
2. Allocate UI (swap chains, bitmaps, icon caches) on show, free on hide.
3. Icons and indexes load lazily and live in a bounded LRU cache.
4. No async runtime, no web view, no GC runtime. Native Win32 + Direct2D/DirectComposition.
5. Release profile: `opt-level = "s"`, fat LTO, `panic = "abort"`, stripped.
6. Search index: on-disk, memory-mapped, loaded on demand.

## Measuring
- `Get-Process tessera | Select CPU, PrivateMemorySize64, WorkingSet64`
- Task Manager "Memory" column is private working set; check with menu hidden and shown.
