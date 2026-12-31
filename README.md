# Angii

Angii is not affiliated with or endorsed by Grinding Gear Games.

Angii is a local Path of Exile 2 Currency Exchange ledger. It reads one game-window screenshot per capture, using [XCap](https://github.com/nashaofu/xcap) with a fallback for Niri. The desktop uses GPUI; trades and deduplication state live in SQLite.

## Set up

1. Install the Rust toolchain from `rust-toolchain.toml`, `curl`, and the [GPUI system dependencies](https://gpui.rs/docs/installation/). On Linux, XCap also needs the PipeWire and XCB development libraries plus `libclang`.
2. Build and download the offline reader’s model and starter icon catalog:

   ```sh
   cargo build
   target/debug/angii setup
   ```

3. Run `target/debug/angii` to open the companion and keep it running while you play. **F11** captures and saves new completed orders; **Shift+F11** switches the overlay on or off. Open the English Currency Exchange and capture **before** collecting the orders or their returned payment.
4. Angii reports which global shortcuts were registered. On Wayland it requests shortcuts through the desktop portal; on X11, macOS, and Windows it registers native shortcuts. When global registration is unavailable or declined, use the **Capture** button or press **F11** while Angii has focus. Where floating overlays are unavailable, the companion still shows the result. If your desktop lets you assign a key to a command, you can also point it at the absolute path to `angii capture`. That command works while the companion is closed.

For Linux portal registration, install [`assets/io.github.angii.Angii.desktop`](assets/io.github.angii.Angii.desktop) in `$XDG_DATA_HOME/applications` (usually `~/.local/share/applications`). Set `Exec=` in the installed copy to the absolute path to the Angii binary if `angii` is not on your desktop session’s `PATH`. The desktop also needs a Global Shortcuts portal backend that supports binding keys.

On the tested Niri 26.04 Wayland session, the GNOME portal backend could create a shortcut session but could not bind a key because its `org.gnome.Settings.GlobalShortcutsProvider` service was unavailable. Installing just the Angii desktop entry does not make global F11 available on that session.

In Angii, open **Help → Global shortcut** to open your Niri bindings file and copy a setting for your installed binary. Paste it where the help panel indicates and save the file. If F11 is already in use, the panel suggests an unused modified shortcut instead.

Angii watches new `Client.txt` lines for Ange’s order-registration message and shows a prompt to capture after the order fills. It does not use log lines to trigger screenshots or to infer that an order filled or the Exchange opened. For a custom install, launch Angii with `ANGII_CLIENT_LOG` set to the full path to `Client.txt`.

On the tested Niri 26.04 session, XCap found the Steam PoE2 window but reported that capturing it was unsupported. The existing Niri fallback captured it successfully and also puts the screenshot on the clipboard. Angii does not install compositor bindings.

### Try it on macOS

Build from the same checkout, run `target/debug/angii setup`, then launch `target/debug/angii`. If prompted, grant **Screen & System Audio Recording** permission to the terminal or launcher running Angii. Depending on the keyboard settings, you may need **Fn+F11** to send F11 instead of a media key. macOS and Windows live captures and global shortcuts have not been verified. On other Wayland compositors, XCap's ability to take a window screenshot depends on the session; `inspect IMAGE` is available for checking manually captured screenshots.

On Linux and macOS, Angii stores trades in `$XDG_DATA_HOME/angii/trades.sqlite3`, defaulting to `~/.local/share/angii/trades.sqlite3`. Trade history opens with the 50 newest entries; **Show older trades** loads more. Open **Tools** for capture controls, status, overlay settings, and shortcut setup. OCR runs locally after setup. XCap frames stay in memory; Niri fallback files are temporary.

### Rates and timing

Each trade shows the amount received per unit spent and when Angii captured it. New captures also retain the original offered amount, so trade details can show returned currency and improvement over the posted rate. Existing trades remain readable; their original offered amount is unknown. Capture time does not establish when the order filled. The registration log message does not identify the order or report its completion.

For supported pairs, **Load market comparison** requests the completed hour immediately before capture from [GGG's public PoE2 Currency Exchange API](https://www.pathofexile.com/developer/docs/reference#currencyexchange). The benchmark divides the aggregate received-currency volume by the aggregate spent-currency volume in each league. The percentage compares Angii's saved rate with that benchmark; it is not realized profit and does not include gold fees or acquisition costs. Quotes are labeled by league because Angii cannot recover your league from historic captures. A market request only sends the hour, and trade history works offline.

The documented API has no personal Exchange transaction history or per-order fill times, and the [OAuth scopes](https://www.pathofexile.com/developer/docs/authorization#scopes) do not grant them. A PoE account connection is not required for the public market comparison.

Repeated scans of the same cards do not add rows. Two matching cards shown together count as two. If you replace a collected order with an identical-looking one, capture the cleared list between batches so Angii can tell them apart.

Unrecognized icons, unreadable cards, and ambiguous partial fills are skipped and reported separately from other-league orders. The catalog covers common currencies, standard runes, and Soul Cores. Rerun `angii setup` on existing installs to download the socketable icon references from the official PoE2 trade catalog.

Use one account and league per ledger. The Exchange screen does not reliably supply that identity. A scan containing unavailable foreign-league orders can add readable current orders but cannot retire earlier matches.

## Verify

```sh
cargo test
target/debug/angii setup
cargo test --test exchange -- --ignored
target/debug/angii inspect tests/fixtures/exchange/both-side-panels.png
```

The `inspect` command reads an image without writing trades. Set `ANGII_DEBUG_SCAN=1` when inspecting to see the OCR and icon candidates.
