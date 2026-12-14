# Application boundaries and lifecycle

The shell is format-neutral. Rust Document/Library/publication services own source parsing,
edition identity and storage. JavaScript receives bounded binary RGBA and metadata through
Tauri; no decoder, publication or book persistence is part of Tæt UI.

## Rendering and annotations

ReaderViewHost and ContinuousView own semantic page/spread geometry, scroll synchronization,
accepted raster identity and progress. The continuous cache retains only previous/current/next.
The local viewport extension receives generic raster requests and owned ImageBitmap results.
The app owns annotation page transforms, document identity, save queues and the tool rail.
Only the local Painter engine knows drawing gestures and the DenseUI.Painter v1 model.
Neither annotation marks nor appearance settings alter immutable edition layouts.

The reading workspace spans the window width above the bottom bar, without side
rails or a reserved scrollbar strip. New/remembered documents open at 100%:
one logical page unit is one CSS pixel, independently of window size and DPR.
Page geometry remains immutable. ReaderViewHost keeps a fixed numeric zoom;
Fit/Fit Width/Actual (including Home) select that zoom once, then use the generic
viewport's manual mode so resizing cannot refit the page. The generic extension
still supports persistent fit modes for other hosts.

An axis that fits is centered; an overflowing axis scrolls/pans. Resizing keeps
the scale and the logical point at the viewport center, constrained to page
bounds. Thus a window matching the scaled paper can have zero workspace margins;
a larger window reveals symmetric margins. DOM scrolling remains native with
scrollbar chrome hidden in every mode. Wheel, keyboard and dragging still work.
New Single/Facing pages start at the top when taller than the workspace.
Their raster providers depend on page geometry, scale, DPR and appearance, not
viewport dimensions. The host opts out of rerendering on viewport-only resize;
accepted pixels/readiness and annotations stay present while centering changes.
The display canvas restores accepted pixels synchronously after resizing.

Continuous uses the same fixed percentage, no mandatory outer page padding,
centered short axes, the inter-page gap and a bounded three-page window. Resizing
preserves the current page and its logical vertical offset while tall; a page
that fits vertically centers inside its viewport slot. Fit commands are one-time
calculations here too; transitions between views retain the numeric scale.

## Public UI contracts

The bottom bar switches below 640 logical pixels, independently of the publishing
profile. Compact controls keep editable page number/count, a zoom menu, and
Single/Continuous modes between fixed Settings/render-status controls. Library is
reached by its side tab; import lives in Library at every width. Page-edge areas
and reading keyboard commands handle navigation. Facing mode resolves to Single
on narrowing without moving the logical page; drawing exits edit mode, while saved
annotations remain visible. Wide windows expose the complete controls again.
The strip retains horizontal overflow as a fallback, including wheel/trackpad and
keyboard focus behavior. Ctrl/Meta wheel gestures are not intercepted. Windows can
shrink to 360 logical pixels; resizing never changes edition/page geometry.

All Tæt imports resolve to one pinned framework instance. The local extensions are separate:
viewport does not import Painter. ThemeDesigner/ThemeApplicator remain the published editor and
color service; the app confirms nested drafts and adapts persisted flat families to {tokens}.

The screen owns a document-level bubbling contextmenu listener that cancels the
WebView's default browser menu. Application controls handle the event first;
propagation and keyboard editing shortcuts remain untouched. Library/resource
menus and annotation color pickers keep their own behavior, while unhandled
right-clicks (including text fields and page images) show no browser popup.

Resource menus are application-owned ContextMenu controls. CommandRegistry.state/execute use
an explicit item ID; no TreeExplorer.menu or private command context is read. A small DOM
adapter on the parent Panel intercepts contextmenu, menu-button clicks and Shift+F10 before
TreeExplorer. It recognizes application data-library-id markup and ARIA row/button semantics,
never private Dense CSS classes or fields. The built-in action column remains in wide
windows. The drawer has one padded Library title, then Import book, Recent Books
and the tree. There is no separate command toolbar, selection caption or duplicate
tree heading (TreeExplorer's public showHeader:false). Row menus and shortcuts
use the existing confirmation/clipboard/provider flows for mutations.
Tree/list row-height CSS variables mirror the public rowHeight/itemHeight options.
TreeExplorer drag/drop and shortcuts retain their internal row mapping. Preserve ARIA
semantics or revise this adapter when replacing the tree control.

Below 640 pixels the tree and Recent are hidden. CompactLibrary
composes owned public Panel/Button/TextInput controls into a flat list of all books,
including nested folders, without changing native storage or book locations. Only
the actually open book has aria-pressed/highlighting; activation toggles open/close.
Opening closes the drawer, closing a book keeps the drawer available. Import remains
at the top. Compact rows are created only while compact mode is active, and disposed
when returning to the tree. Progress updates do not replace rows or interrupt editing.

The application owns data-compact-book markup and pointer gestures: a 550 ms hold
starts inline rename, movement cancels the hold, vertical panning stays native,
and a left swipe of at least 48 pixels reveals a red delete action. Swiping never
deletes. The action uses the existing confirmation and beforeDelete/close flow.
F2, Delete and Escape provide keyboard alternatives; the title remains a normal
button. Inline rename has Save/Cancel and Enter/Escape, validates nonempty names,
keeps failed drafts visible, and guards async completions after disposal. Gesture
timers/capture/editors are canceled on view changes and disposal. No framework
internals or mobile filesystem assumptions are involved.

## FileUpload stage presentation: explicit application DOM exception

Publication stages appear directly above the progressbar of each queued file.
Published Tæt UI 0.6.0-rc.4 has no public row render/status slot. A small application
adapter supplies this missing presentation slot in frontend/import-stage-adapter.js.
It is not an entirely public framework contract.

The adapter uses only the pinned data-file-id entry identity, the row's ARIA
progressbar and its immediate parent as insertion host. It inserts and owns one
plain status node; it never mutates the framework's existing filename, indicator,
progress, buttons or queue fields. Browse/queue/progress/cancel/retry remain Tæt UI.
Each upload attempt gets an identity token; stale callbacks and settlement cannot
remove another attempt/row. Public getEntries checks active status. Only the owned
node is removed on completion/error/cancel/disposal. The short localized stage text
contains no filename, so a long name cannot push it out of view.

This is a pinned semantic DOM dependency and must be covered by browser geometry,
event-to-visible-text, multiple-entry, retry/cancel and stale-callback regressions.
Replace this adapter with an upstream public row slot if one becomes available;
do not add application publication behavior to the Tæt UI core.

Close is disabled and beforeClose vetoes header/Escape while queued uploads or
native jobs exist. Cancel all remains available; canceled native work can commit,
so refresh after drain. concurrency=1 and importTail retain native serialization.

## Ownership and teardown

Container controls own their children. Separately mounted menus and externally supplied footer
buttons register cleanup functions: DisposableBag accepts functions/dispose/off, not a generic
Control.destroy method. Cleanup remains idempotent and asynchronous completions check destroyed
state. The app never weakens framework ownership checks or changes baseline lifecycle behavior.

## Validation evidence

Browser screenshots use tests/test-artifacts.mjs. Set GJOA_EVIDENCE_DIR to an absolute
folder outside the checkout for CI collection; the default is the system temporary
folder. This helper rejects traversal and checkout-local output. Synthetic browser
fixtures exercise the real controls/extensions with a mocked native bridge; they do
not certify native publication, physical input, IME or other operating systems.


## First-launch publishing choices

An empty Library without saved publishing choices, completed tutorial, or remembered
book opens the publishing modal before import guidance. The native window is shown
before awaiting the modal result. Continue must save preferences successfully before
the modal closes or guidance becomes active; Escape/outside clicks do not bypass it.
Appearance Settings (including Restore Defaults) retain publishing choices. A saved
choice suppresses the modal even if the Library is still empty at the next launch.
Existing populated profiles keep their editions and original tutorial behavior.

The page-proportion diagram is illustrative; native Rust composes the real books.
Frontend hosts, Painter and viewport receive the same format-neutral page metadata
and RGBA contract as before. Preset names describe publishing formats, not supported
device ports or a promise that the desktop UI runs on a phone.

## Interface language

Application presentation is English regardless of OS locale. Legacy language values
remain accepted without a startup settings rewrite; Settings presents English only
and saves en when accepted. resolveLocale/setLocale retain their call contracts for
legacy callers. The legacy ru catalog module re-exports English. Interpolation never
translates, normalizes or otherwise transforms book titles, content, paths or names.

OS-native dialogs and regional dates produced by the upstream FileUpload control
may follow Windows/WebView conventions. Application-owned labels remain English;
owned byte-size formatting uses en-US. The app does not patch global Intl behavior,
WebView language internals, native security defaults or upstream date-row markup.
