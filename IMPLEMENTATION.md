# Angii implementation plan

Build a Rust/GPUI ledger for the English desktop Currency Exchange on Linux/Niri. One manually invoked shortcut captures one game window. An offline reader recognizes the Exchange, extracts completed orders and reconciles them with the last reliable observation. SQLite is the source of truth.

- [x] Save the four original screenshots and verify panel recognition when the surrounding game windows move it.
- [x] Implement and test occurrence reconciliation and transactional persistence independently of OCR.
- [x] Recognize the panel and the two-column order grid, check the visible card count against the order counter, and extract quantities and currencies from completed cards. Reject untrustworthy scans for disappearance tracking.
- [x] Expose the Niri shortcut command, and display history and the last capture result in GPUI. Provide an image-reading command for repeatable verification.
- [x] Review error paths and add a regression for incomplete scans replacing prior matches.

Review focus: distinguish requested quantities from actual fills and refunds; avoid taking counts from listed or foreign-league cards; never reset on an unreadable, closed or clipped panel; retain multiplicity across application restarts; never use panel position as order identity. A same-looking replacement between captures is indistinguishable unless a visible identity or an intervening disappearance establishes it.

Implementation choices:

- The shortcut runs a short-lived capture command, so it works with the GPUI window closed. A file lock serializes actual captures, and the UI reads the same SQLite ledger.
- Title template matching locates the panel; OCR reads card text and quantities; the icon catalog provides item names. The scope is English Steam PoE2 on Niri with one league/account per ledger.
- A foreign-league card or unrecognized read prevents retirement of prior matches. The screenshot matcher has no reliable account or league identity.
- Capture before collecting any currency. The offer and received counts identify the visible card even if its unclaimed refund later changes. A partially collected card is ambiguous and is not used to calculate a new trade.
