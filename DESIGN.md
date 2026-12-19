# Milu Deer Design Standards (`DESIGN.md`)

This document defines the visual language, token system, component architecture, motion inventory, and verification standards for **Milu Deer** (`io.github.dongfengweixiao.milu_deer`), a desktop-first file synchronization client for fnOS NAS built with Native Shell (NSH) and Rust.

---

## 1. Platform Target & Design Thesis

- **Target family**: Desktop-first (**Windows, macOS, Linux**). Pointer + keyboard primary, persistent sidebar navigation, compact control density, anchored popovers/menus, centered dialogs, Escape dismissal, and system tray popup.
- **Visual character**: Native, quiet, precise. File paths, sync status, and device endpoints carry the visual weight; color and elevation clarify hierarchy rather than decorate it.
- **Core constraints**:
  1. **No raw color literals in screens or components.** All colors resolve from semantic tokens defined in [`theme.json`](./theme.json) via Tailwind semantic classes (`bg-background`, `text-foreground`, `text-muted-foreground`, `border-border`, `bg-card`, `bg-primary`, `bg-destructive/10`) or `token(...)`.
  2. **No Unicode characters or emoji as icons.** All UI icons use `nsh-longbridge` built-in Lucide `IconName`s or `nsh-icon` + `nsh-icon-lucide`.
  3. **No `setInterval`-driven UI animations.** Loading indicators use `nsh-longbridge` `<Spinner />` or `<Button loading />`; native transitions and springs come from NSH / `nsh-longbridge` and respect `reduceMotion()`.
  4. **Every action works by keyboard and screen reader.** All icon-only controls, switches, checkboxes, selects, and tabs expose explicit `accessibilityLabel`s and keyboard access.

---

## 2. Token System (`theme.json`)

Configured via `"theme": "./theme.json"` in `nsh.json` and synchronized at runtime via `setColorScheme(darkMode ? "dark" : "light")`.

### 2.1 Seeds & Desktop Density

| Token | Value | Purpose |
| --- | --- | --- |
| `radius` | `8px` | Card and control radius hierarchy (`radius-sm` 4px, `radius-md` 6px, `radius-lg` 8px, `radius-xl` 12px) |
| `control-height` | `32` | Desktop pointer control height (`xs` 24, `sm` 28, `md` 32, `lg` 36) |
| `text-control` | `13` | Compact desktop control label scale |
| `duration` | `150` | Base transition duration in ms (`duration-fast` 100ms, `duration-slow` 250ms) |
| `toast-placement` | `1` | `TopCenter` non-blocking toast stack |
| `toast-close-button-visible` | `2` | `OnHover` close button visibility |

### 2.2 Semantic Color Roles

| Role | Light | Dark | Usage |
| --- | --- | --- | --- |
| `background` / `foreground` | `#FFFFFF` / `#1C1F23` | `#171A1F` / `#F2F5FA` | Main canvas and primary text |
| `sidebar` / `sidebar-foreground` | `#F3F5FA` / `#1C1F23` | `#12151A` / `#F2F5FA` | Persistent left navigation rail |
| `card` / `card-foreground` | `#FFFFFF` / `#1C1F23` | `#1E222A` / `#F2F5FA` | Task cards, settings cards, modal panels |
| `popover` / `popover-foreground` | `#FFFFFF` / `#1C1F23` | `#242933` / `#F2F5FA` | Dropdown menus, select popups, tooltips |
| `muted` / `muted-foreground` | `#F7F9FC` / `#6B7685` | `#262B35` / `#8E98A8` | Secondary surfaces, metadata, timestamps |
| `primary` / `primary-foreground` | `#1D6EF5` / `#FFFFFF` | `#2474E5` / `#FFFFFF` | Primary actions, active selections, focus ring |
| `success` / `warning` / `destructive` | `#00B42A` / `#FF7D00` / `#F53F3F` | `#23C343` / `#FF9A2E` / `#F76560` | Sync status, warnings, errors, delete confirmations |
| `border` / `input` / `ring` | `#E5E9F0` / `#D0D7E2` / `#1D6EF5` | `#2E3440` / `#3F4756` / `#3B82F6` | Hairlines, field borders, keyboard focus rings |

---

## 3. Component Architecture

- **Base styled UI layer**: [`nsh-longbridge`](https://github.com/longbridge/nsh-longbridge) (`Button`, `Input`, `InputGroup`, `NumberInput`, `Switch`, `Checkbox`, `RadioGroup`, `Select`, `Tabs`, `ToggleGroup`, `Card`, `Badge`, `Dialog`, `AlertDialog`, `DropdownMenu`, `Stepper`, `Tree`, `DataTable`, `Item`, `Empty`, `Spinner`, `Separator`, `ScrollArea`, `Toaster` + `toast()`, `Tooltip`, `Kbd`).
- **Vector icon set**: Lucide via `nsh-longbridge` `IconName` and `nsh-icon` + `nsh-icon-lucide` (one stroke family, sizes 14pt dense / 16pt default / 20pt header).
- **App-owned compositions (`src/ui/`)**:
  - `PageHeader`: Standardized desktop page title (`role="header"`), optional subtitle, and trailing actions.
  - `StatusBadge`: Semantic status pill/dot mapping sync tones (`success`, `primary`, `warning`, `danger`, `muted`) onto `nsh-longbridge` `<Badge>`.
  - `AppErrorBoundary`: Resets render faults gracefully with token-styled recovery UI.
- **Localization**: `nsh-longbridge` built-in labels are synchronized via `setTranslator(...)` in `src/presentation/i18n/longbridgeTranslator.ts` whenever the app or system locale changes.

---

## 4. Typography, Spacing & Radius Grammar

- **Typography**: Page title `text-lg font-semibold` (18pt), section/card title `text-sm font-semibold` (14pt), body & control text `text-sm` / `text-xs` (13–14pt), metadata & timestamps `text-xs text-muted-foreground` (12pt). Use `class="truncate"` on paths and endpoints rather than `numberOfLines` on Rust components.
- **Spacing scale**: `gap-1` (4pt) within a control or title/subtitle pair, `gap-2` (8pt) between related controls, `gap-3` (12pt) inside a form/card group, `gap-4` (16pt) between cards or page sections, `p-5` (20pt) outer page inset.
- **Concentric radii**: Outer dialogs/cards `rounded-lg` (8px), inner inputs/buttons/rows `rounded-md` (6px), small badges/checkboxes `rounded-sm` (4px).

---

## 5. Per-Screen Motion Inventory

All motion uses `nsh-longbridge` built-in transitions or NSH native animations and honors `reduceMotion()`.

| Screen / Surface | Trigger | Motion | Source |
| --- | --- | --- | --- |
| Global `Toaster` | Action success / error / sync queued | Slide-in & fade (`duration` 150ms), dismiss on timeout or hover close | `nsh-longbridge` `<Toaster />` |
| `AppSidebar` | Active tab / hover / press | Background & foreground tint transition, subtle press sink | `nsh-longbridge` `<Button>` |
| `TasksPage` | Task card overflow menu & delete confirm | Anchored popover scale/fade; AlertDialog zoom-in/out | `DropdownMenu`, `AlertDialog` |
| `TasksPage` (`OnboardingGuide`) | Step transition (1 -> 2 -> 3) | Stepper progress indicator transition | `Stepper`, `Button` |
| `LogsPage` | Filter switch, clear logs confirmation | Toggle/Select selection feedback; AlertDialog confirmation | `Select`, `ToggleGroup`, `AlertDialog` |
| `SettingsPage` | Switch toggle, Select menu open | Switch thumb spring; Select dropdown anchored popover | `Switch`, `Select`, `NumberInput` |
| `ConnectNasModal` | Modal open/close, LAN scan, login submit | Dialog overlay fade & panel zoom; native `<Spinner />` during scan; `<Button loading />` during probe/login | `Dialog`, `Spinner`, `Button` |
| `TaskWizardModal` | Stepper navigation, NAS folder picker, filter rules | Dialog transitions; Stepper active state; Tabs indicator; Tree expand chevron rotation | `Dialog`, `Stepper`, `Tabs`, `Tree` |
| `TrayPopupWindow` | Tray popup open / hover rows | Native floating window entrance; row hover feedback | `Item`, `Button`, `ScrollArea` |

---

## 6. Finishing Checklist (Verified in P3-1)

- [x] Light & dark semantic theme token switching verified (`#ffffff` / `#171a1f` canvas, cards, sidebar, overlays) via `setColorScheme` and headless style assertions across Tasks, Logs, Settings, Connect NAS modal, Task Wizard modal, and Tray Popup.
- [x] Zero raw hex / `rgba()` / `hsla()` colors in `src/presentation/` and `src/ui/` (audited via static grep).
- [x] Zero Unicode/emoji icons and zero `setInterval` UI animations (`nsh-icon-lucide` + `nsh-longbridge` `Spinner`/`Button loading`).
- [x] All icon-only controls, `Select`, `Switch`, `Checkbox`, `RadioGroup`, `ToggleGroup`, `Stepper`, `Dialog`, and `TabsList` carry `accessibilityLabel` (and desktop `Tooltip`s on icon-only controls).
- [x] Desktop keyboard shortcuts (`mod+n`, `mod+,`, `mod+1`, `mod+2`, `mod+3`, `mod+f`) bound via `keymap.bind` and surfaced with `Kbd` / `Tooltip` (`keymap.label(...)`), verified in `App.test.tsx`.
- [x] `nsh check`, `nsh test`, `cargo test --workspace --offline`, and `node scripts/check-locales.mjs` all pass.
