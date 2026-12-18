# Color Lens

Inline colour previews for OpenIDEA **outside** CSS/HTML/XML style sheets.

OpenIDEA already shows gutter colour swatches for `#hex`, `rgb()`/`hsl()` and CSS names in CSS, SCSS, HTML, Vue and similar files. Color Lens fills the gap for code and configuration files, where the built-in scanner deliberately skips those literals to avoid false positives.

## What it detects

| Format | Example | Languages |
| --- | --- | --- |
| Bare hex | `#f00`, `#abcd`, `#336699`, `#11223344` | JavaScript/TypeScript, Java, Kotlin, Go, C/C++, C#, Swift, PHP, Dart, Rust, Python… |
| `0x` numeric colour | `0xFF0000`, `0x00000080` | Java/Kotlin/C-like/JS-family languages |
| Named colour constants | `Color.RED`, `Colors.Khaki`, `UIColor.rebeccapurple`, `NSColor.BLUE` | All supported languages (all 148 CSS names) |

Quoted hex (`"#ff0000"`) is intentionally left to the built-in preview so you never get duplicate swatches. Comments and strings are skipped; style-sheet and markup languages are excluded.

Clicking a gutter swatch opens OpenIDEA's colour picker; committing a colour writes back one of:

- `#rrggbb` / `#rrggbbaa` (when alpha < 1)
- `0xRRGGBB` for languages where that form is idiomatic
- `rgb(r, g, b)` / `rgba(r, g, b, a)`
- `hsl(h, s%, l%)`

## Install

Install **Color Lens** from OpenIDEA's plugin marketplace (Settings › Plugins › Marketplace), or download `sengitwang.color-lens-0.1.0.oiplugin` from the [releases](https://github.com/sengitwang/openidea-color-lens/releases) and use **Install from disk**.

No configuration is required. Colour swatches appear in the editor gutter; they can be hidden under *Settings › Editor › General › Gutter Icons › Colors*.

## Supported languages

`javascript`, `javascriptreact`, `typescript`, `typescriptreact`, `java`, `kotlin`, `scala`, `groovy`, `go`, `c`, `cpp`, `csharp`, `swift`, `objective-c`, `objective-cpp`, `php`, `dart`, `rust`, `ruby`, `python`, `r`, `sql`, `json`, `jsonc`, `yaml`, `toml`, `properties`, `ini`, `graphql`, `proto`, `http`.

## How it works

The plugin exports a single WASM component implementing OpenIDEA's `colors` and `color-presentations` language-feature providers (plugin API 1.4+). It is a pure text scanner: no LSP, no project file reads, no processes, no network. All capabilities are empty. A lightweight UTF-8-safe state machine skips strings and comments and produces UTF-16 editor positions via the SDK's text helpers.

## Build from source

```sh
cargo build --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/openidea_color_lens.wasm dist/plugin.wasm
```

The `Cargo.toml` in this repository uses the official SDK:

```toml
openidea-plugin = { git = "https://github.com/l0ng-ai/openidea", tag = "v0.1.50" }
```

Run `cargo test` for the unit tests covering hex forms, `0x` literals, named constants, comment/string skipping, UTF-16 positions and picker presentations.

## License

MIT © 2026 sengitwang
