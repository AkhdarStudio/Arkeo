# RTL layout and interaction audit

This audit distinguishes UI reading order from literal data and physical media coordinates.
It is not a blanket replacement of every `.flex()`, `.left()` or `.right()` call: vertical stacks,
centred icons, full-width overlays, media, and split-pane coordinates must not be reversed blindly.

## Areas examined and corrected

| Area | Reading order and related geometry |
| --- | --- |
| Window/sidebar/tabs | Existing RTL caption placement, sidebar resize, tab logical-to-physical scroll slots, hover, reorder and cross-window insertion retained. |
| Details and search | Name at the reading start; row cells and headers mirror together. Trailing blank gutter, horizontal overflow starting position, resize delta and column drop marker follow RTL. |
| Names/rename | Names align to the reading start without reversing filename characters; rename frame inset follows the same edge. Input text direction remains content-driven. |
| Icon grid | First item at the right, including short final rows; physical Left/Right navigation maps to logical item order; marquee x coordinates mirror with the grid. |
| Folder tree/groups | Indentation, disclosure chevrons and expand/collapse keys mirror; group headings follow UI order. |
| Column view | Parent column at the right, current folder after it; mirrored divider/drag delta and enter/up keys. |
| Preview | Single-pane preview follows the list at the reading end; its resize handle, drag direction and entrance animation follow its edge. |
| Breadcrumb navigation | Root at the right then descendants towards the left; buttons and chevrons mirror together. This is UI navigation, not a literal path string. |
| List status/toasts | Status starts with Name's edge; toast actions and icon/text layout mirror, with stack at reading end. |
| Sidebar shelf | Header, child indent, labels/actions and disclosure animation mirror. |
| Settings/onboarding | Appearance options, theme/layout examples, menu preferences, shortcut settings (not chord syntax), setup guide and update-page UI rows follow reading order. Existing settings categories/dialog components retain RTL layout. |
| Dialog/common controls | Properties caption row, network form groups, file conflict choices, operation summaries/actions, standalone dropdown text alignment and switch thumb positions follow UI direction. |
| Scrollbars | Vertical chrome uses reading end; horizontal track leaves the matching corner clear. Offset/thumb geometry stays physical, not text-directed. |

## Deliberate physical/literal exceptions

- Editable/copied filesystem paths, URLs, drive identifiers, keyboard shortcuts and protocol syntax
  retain their literal order. Localized navigation controls around them can mirror.
- The left and right panes of a split workspace and their tab halves retain physical pane identity.
  Media seeking, PDF page content, office sheets, text/code/hex views, image/video pixels and timeline
  coordinates are not reversed. Preview chrome and actions are distinct from document content.
- File sorting/storage indices, column preferences and paths retain logical identity. Direction changes
  alter presentation and interaction mapping, never the underlying file order or persisted paths.
- Symmetric padding, overlays pinned to both edges, centred single icons and vertical flex stacks
  are not directional defects.

## Validation

Windows regression coverage includes language switching, details header/name placement, column resizing,
marquee selection versus blank space, narrow overflow, grid order/arrow navigation, parent-column
navigation, captions, tabs/overflow/split halves, sidebar resizing and submenu keys. Existing workspace
regressions must still pass for the LTR view, including column sizing/reordering and scroll alignment.

Manual review remains necessary for mixed-script long filenames, deep/UNC paths and their menus,
renaming with IME, drag/drop across windows and previews, and multiple DPI/display configurations.
Do not interpret a source audit or screenshot capture as exhaustive visual validation.
