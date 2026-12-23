# Vendetta

Vendetta is a third-party launcher for Minecraft: Java Edition on macOS and Linux. It is currently in development.

## Features

- Separate game instances
- Mod loader support
- Mods and modpacks from Modrinth
- Sign-in with your own Microsoft account

## Sign-in and privacy

Sign-in happens on Microsoft's website in your browser. Vendetta never sees your password. Sign-in tokens are stored in the system keychain.

## Project layout

- `crates/core`: accounts, instances, game files, Modrinth and running the game
- `crates/launcher`: the GPUI app
  - `features`: screens and panels
  - `ui`: shared components
  - `state`: app state
  - `render/metal`: the macOS renderer
  - `render/portable`: the renderer for other systems
- `packaging`: installers and icons
- `tools`: scripts that generate the logo and the in-game theme

## Development

```sh
cargo run -p cobble-launcher
cargo test --workspace
```

Release packages:

```sh
packaging/macos/package.sh
cargo build --release -p cobble-launcher && packaging/linux/package.sh
```

## Disclaimer

NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.
