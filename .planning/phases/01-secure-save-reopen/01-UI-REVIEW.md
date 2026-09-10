# Phase 1 — UI Review

**Audited:** 2026-09-09  
**Baseline:** approved `01-UI-SPEC.md`  
**Evidence boundary:** static code/spec audit only; no independent runtime, visual, keyboard, scaling, or contrast observation  
**Screenshots:** not captured. Ports 3000 and 8080 returned HTTP 200, but `.planning/ui-reviews/.gitignore` was absent and this delegated task permitted writing only this review file, so the screenshot safety gate could not be satisfied without exceeding scope.

---

## Pillar Scores

| Pillar | Score | Key Finding |
|--------|-------|-------------|
| 1. Copywriting | 2/4 | Required vault/authentication/stale messages collapse into one generic secret-entry failure, and an outcome-query failure presents a body-read retry label. |
| 2. Visuals | 2/4 | The three-region hierarchy is encoded, but required text-plus-icon status treatment is absent and visual conformance remains unobserved. |
| 3. Color | 2/4 | Core OKLCH values are present, but success/warning roles are omitted and error/backdrop colors bypass the declared semantic tokens. |
| 4. Typography | 3/4 | The four sizes and two weights are substantially respected, but required 1.5 line height is not applied to controls and labels. |
| 5. Spacing | 3/4 | The approved scale, responsive padding, and 44px targets are mostly encoded; secret-field overflow can introduce forbidden horizontal scrolling. |
| 6. Experience Design | 1/4 | Unknown-outcome drafts can be discarded before reconciliation, while trusted secret submission/cancellation can leave the window permanently inert. |

**Overall: 13/24**

**Shipping classification:** **BLOCKER**. Pillar 6 scores 1/4 and contains defects that can prevent task completion or destroy the only retained draft before its save outcome is known.

---

## Top 3 Priority Fixes

1. **Repair trusted-window completion and cancellation state** — `src/secret-entry/main.tsx:17-23` sets the busy latch but never resets it after submit, and successful cancellation neither clears the claim nor closes the window. If native window destruction is delayed or fails, the form remains disabled and later actions silently return. Model explicit `claiming / ready / submitting / failed / cancelled / completed` states, reset `pending` and the busy latch on recoverable failure, invalidate the claim on terminal results, and close the trusted window only after the native command confirms the terminal state.
2. **Prevent draft discard while a save outcome is unknown** — `src/editor/main.tsx:130-144,244` disables editing/saving for uncertainty but still opens a discard dialog whose “放弃更改” action executes switching, rereading, or exit. Gate `confirmAction` and destructive actions when `secretUnknown` or save state is `unknownOutcome/reading`; require “查询保存结果” first and only enable discard after reconciliation produces a committed, rejected, or conflict state allowed by the contract.
3. **Preserve typed secret and outcome failures through the UI** — `src/secret-entry/main.tsx:19-23` discards the native error code, and `src/editor/main.tsx:149-169,223` maps secret rejection/query failure to unknown or to the wrong retry label. Parse the allowlisted `SafeError`, render the exact vault/auth/stale/cancelled copy, handle `outcome.status === 'rejected'`, and keep the action label “查询保存结果” for unresolved outcomes.

---

## Detailed Findings

### Pillar 1: Copywriting (2/4)

- **WARNING — Secret failures lose the contract copy.** `src/secret-entry/main.tsx:19-21` renders “本次秘密录入已结束，请返回配置查看结果并重新录入。” for every submit failure. This suppresses the approved distinct messages for vault locked/unavailable/denied/cancelled, authentication failure, stale configuration, and cancelled entry (`01-UI-SPEC.md:146-152`). The main workbench defines those messages at `src/editor/main.tsx:36-43`, but the trusted entry never uses them.
- **WARNING — The outcome retry label can describe the wrong operation.** `queryOutcome()` sets `readError='body'` on failure (`src/editor/main.tsx:158,169`), while the error block always labels a body error “重新读取配置正文” (`src/editor/main.tsx:223`) even when its click handler calls `queryOutcome()`. The copy contract reserves “查询保存结果” for an unknown outcome.
- **WARNING — Non-contract fallback text appears in the trusted window.** Claim and cancel failures use “秘密录入会话不可用…” and “无法确认会话状态…” (`src/secret-entry/main.tsx:10,23`) rather than an approved safe error/action pair, leaving recovery intent ambiguous.
- **Conforming code evidence.** Main create/save/empty/unselected/loading/dirty/saving/saved labels substantially match the contract at `src/editor/main.tsx:17-43,218-241`.

### Pillar 2: Visuals (2/4)

- **WARNING — Required status icons are absent.** The contract requires every status to combine text and icon and defines a single local inline stroke-SVG language (`01-UI-SPEC.md:21,87`). `src/editor/main.tsx:214-244` and `src/secret-entry/main.tsx:26-28` render state, errors, warnings, diagnostics, and saved status as text only; there is no SVG or equivalent icon markup.
- **WARNING — Visual hierarchy is only source-supported.** `src/editor/tokens.css:3-6` encodes the 216px/320px/editor desktop grid, responsive list/navigation panels, largest continuous Monaco surface, and subdued navigation/list backgrounds. Without screenshots or independent observation, focal hierarchy, overlap, clipping, and real density at the specified widths/scales remain unverified.
- **WARNING — Responsive trigger relationships are incomplete for assistive presentation.** The navigation trigger has `aria-expanded` but no `aria-controls`, and “选择配置” has neither (`src/editor/main.tsx:215,222`). This weakens the perceivable relationship between the controls and the panels they reveal.

### Pillar 3: Color (2/4)

- **WARNING — Status color roles are missing.** `src/editor/tokens.css:1` defines paper, raised, muted, accent, focus, error, boundary, and rule values, but omits the contract's `--color-success`, `--color-warning`, and error-soft semantic roles. Consequently the saved state at `src/editor/main.tsx:241` and conflict/vault warning states at `src/editor/main.tsx:236` have no contract-specific success/warning treatment.
- **WARNING — Semantic token usage drifts from the approved contract.** The stylesheet renames the design tokens to `--paper`, `--raised`, `--accent`, and similar aliases (`src/editor/tokens.css:1`), while the trusted window duplicates only a reduced subset (`src/secret-entry/style.css:1`). This makes the declared system harder to verify and allows the two surfaces to diverge.
- **WARNING — Two colors are hardcoded outside semantic variables.** The error soft background uses `oklch(94% .035 25)` and dialog/list backdrops use `#0005/#0006` directly (`src/editor/tokens.css:3,4,6`). The error value matches the contract numerically, but bypasses its semantic token; the overlays have no declared contract role.
- **Conforming code evidence.** Accent is restrained to the primary action and selected configuration, and the dominant/secondary surfaces use the approved OKLCH values (`src/editor/tokens.css:1,3`; `src/secret-entry/style.css:1`). Actual 60/30/10 distribution and contrast ratios require visual measurement.

### Pillar 4: Typography (3/4)

- **WARNING — Required control line height is not explicit.** The contract specifies line-height 1.5 for body, form input, label, button, metadata, revision, Monaco, and field path. `src/editor/tokens.css:3` and `src/secret-entry/style.css:1` apply 1.5 only to `p`; inputs, buttons, selects, labels, metadata, and the secret-path textarea inherit browser/default line height.
- **Conforming code evidence.** The implementation stays within 12/14/16/20px and weights 400/600. Headings use 20/600/1.2, labels and buttons use 14/600, metadata uses 12/400, inputs use 16/400, and Monaco is configured as 14/400 (`src/editor/main.tsx:66`; `src/editor/tokens.css:1-3`; `src/secret-entry/style.css:1`).

### Pillar 5: Spacing (3/4)

- **WARNING — Trusted-field overflow can violate the horizontal-scroll rule.** `.fields { overflow:auto }` (`src/secret-entry/style.css:1`) enables both axes, while the contract permits horizontal scrolling only inside Monaco. Use `overflow-y:auto; overflow-x:hidden`, retain `overflow-wrap:anywhere`, and verify long paths and errors at 320/375/414px and Windows scaling.
- **WARNING — Spacing cannot be accepted from source alone at all required environments.** `src/editor/tokens.css:1-6` encodes the 4/8/16/24/32/48/64px scale, 44px control targets, 24px desktop/16px narrow padding, and 959/639px breakpoints. Actual hit areas, footer reachability, panel clipping, and absence of page horizontal scroll require measurement at the contract's six widths and three Windows scale factors.
- **Conforming code evidence.** No off-scale layout margin/padding/gap value was found in the audited CSS. Drawing dimensions (1px borders, 2px focus ring, 4/6/8px radii) align with allowed exceptions.

### Pillar 6: Experience Design (1/4)

- **BLOCKER — An unknown save outcome does not protect the retained draft from discard.** `uncertain` freezes editing and saving (`src/editor/main.tsx:130,135,227-238`), but `confirmAction()` still permits the discard dialog (`src/editor/main.tsx:136-144`), and “放弃更改” always executes the pending switch/reread/exit (`src/editor/main.tsx:244`). This bypasses the required query-before-retry/discard flow and can erase the only local draft before commit status is known.
- **BLOCKER — Trusted submit can leave the UI permanently disabled.** `src/secret-entry/main.tsx:17-21` sets `busy.current=true` and `pending=true`, then clears the claim but never sets `pending=false` or resets the busy latch. A submit error therefore leaves both buttons disabled and the window unable to retry or cancel if native close does not occur immediately.
- **BLOCKER — Successful cancellation can leave an inert live window.** `src/secret-entry/main.tsx:23` sets the busy latch and clears inputs but, on success, does not clear the claim, report cancellation, reset the latch, or close the window. The controls remain visible while subsequent handlers silently return.
- **BLOCKER — Secret outcome rejection is misclassified as unknown.** The secret-specific query branch handles only committed results; every other status, including the declared `rejected` status in `src/shared/contracts.ts:7`, becomes `OUTCOME_UNKNOWN` (`src/editor/main.tsx:149-158`). Users cannot reach the confirmed-failure/re-entry path.
- **WARNING — Zero-field claims are not rejected by the trusted UI.** If a malformed claim contains no fields, the form renders no inputs and `save()` submits an empty value list because no missing input exists (`src/secret-entry/main.tsx:14-19,27`). The contract requires zero declarations never to open the trusted window; the UI should also fail closed defensively.
- **WARNING — Trusted inputs omit invalid-state semantics.** Every password input references `secret-error`, even when that element is absent, and missing-value handling focuses the field without `aria-invalid` (`src/secret-entry/main.tsx:15-16,27-28`). Pending text is inside the submit button with no status live region.
- **WARNING — Panel focus return is incomplete after selection.** Explicit close calls `closeList()` and returns focus to `open-list` (`src/editor/main.tsx:145`), while selecting a configuration calls `setListOpen(false)` directly (`src/editor/main.tsx:179-182`). Under 960px, focus can remain in the hidden list instead of returning to the trigger or moving safely into the loaded editor.
- **WARNING — Loading/validation changes are not consistently announced.** Editor/list/body/validation loading text exists (`src/editor/main.tsx:107,113,219,224`), but lacks `role="status"` or an `aria-live` region. Only query notice and footer save state have explicit live semantics (`src/editor/main.tsx:237,241`).
- **WARNING — A stale startup security message can mask later errors.** `startupFailure` is set for a vault/auth list failure but never cleared after a successful list load; all later read errors prefer it over the current read failure (`src/editor/main.tsx:125,173-176,223`).

---

## Human Review Required

**Yes.** The code defects above should be fixed first. Afterward, a human must independently exercise the exact built Tauri/WebView2 application to verify focal hierarchy, 60/30/10 color distribution, measured contrast, all 37 UI states, keyboard/focus behavior, reduced motion, trusted-window scrolling, and no page horizontal scroll at 320/375/414/768/1366/1440 CSS px with Windows 125%/150%/200% scaling. This review does not adopt earlier automated or manual artifacts as independent observation.

## Files Audited

- `.planning/phases/01-secure-save-reopen/01-UI-SPEC.md`
- `.planning/phases/01-secure-save-reopen/01-01-PLAN.md`
- `.planning/phases/01-secure-save-reopen/01-01-SUMMARY.md`
- `.planning/phases/01-secure-save-reopen/01-02-PLAN.md`
- `.planning/phases/01-secure-save-reopen/01-02-SUMMARY.md`
- `.planning/phases/01-secure-save-reopen/01-03-PLAN.md`
- `.planning/phases/01-secure-save-reopen/01-03-SUMMARY.md`
- `.planning/phases/01-secure-save-reopen/01-04-PLAN.md`
- `.planning/phases/01-secure-save-reopen/01-04-SUMMARY.md`
- `src/editor/main.tsx`
- `src/editor/tokens.css`
- `src/editor/save-state.ts`
- `src/editor/validation-state.ts`
- `src/secret-entry/main.tsx`
- `src/secret-entry/style.css`
- `src/shared/contracts.ts`
