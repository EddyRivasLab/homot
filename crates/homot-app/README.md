# Homot (Rust / egui)

The Homot desktop app: a port of the Flutter app in `homot/` to Rust using
[egui](https://github.com/emilk/egui)/eframe. Data loading and all
UI-independent logic live in `crates/homot-core`; this crate is the UI.

## Running

```sh
# from the repository root
cargo run --release -p homot                                   # pick data on the Select Data page
cargo run --release -p homot -- <annotations-db> <results>...  # load immediately
```

## Packaging (macOS)

```sh
cargo install cargo-packager --locked        # once
cd crates/homot-app && cargo packager --release --formats app,dmg
# -> target/packages/Homot.app and Homot_<version>_aarch64.dmg
```

The bundle is ad-hoc signed, so it runs on the Mac that built it. To
distribute it, set `signing-identity` in `Cargo.toml` to a Developer ID
Application certificate and notarize (see the comments there).
`.github/workflows/packages.yml` builds Linux and Windows packages too.

After changing dependencies, regenerate the licence list shown in About:
`python3 crates/homot-app/gen-licenses.py`.

## Tests

```sh
cargo test --release --workspace -- --nocapture
```

Tests that need real data use `homot/swissprot-26_03_annotated_noclan` and
`~/example.domtblout` (override with `HOMOT_TEST_DB` / `HOMOT_TEST_RESULTS`) and
are skipped if those are missing. They write screenshots of every page to
`target/homot-snapshots/`.

Other tools: `HOMOT_BENCH=1` runs a scripted pan/zoom/rotate/scroll benchmark
in a real window and prints frame times; `HOMOT_STARTUP_TIMING=1` prints the
time to the first frame.

## Source layout

| file | Flutter original |
|---|---|
| `main.rs` | `main.dart` (app, loading, dialogs, export), `MainNavBar`, `HomotAppBar` |
| `data_page.rs` | `main_page.dart`, `AnnDbSelect` / `DomtblSelect` / `DomtblEdit` |
| `graph_page.rs` | `graph_page.dart` (control cards, node and removed-node popups) |
| `graph_view.rs` | `graph_painter.dart` (radial graph, hit-testing) |
| `lists.rs` | the four list pages, `DrawCategory`, `sequence_page.dart` |
| `domain_view.rs` | `draw_data.dart` (domain diagrams) |
| `settings.rs` | `settings_page.dart`, `HSettings` |
| `menus.rs` | `MacMenu` / `NonMacMenuBar`, page list |
| `colors.rs`, `patterns.rs` | colour tables, `patterns_canvas` |
| `homot-core/src/state.rs` | `GraphData` / `SearchData` logic |
| `homot-core/src/{radial,domains,export,paths}.rs` | layout, labels, CSV export, typed paths |
