#!/bin/zsh
export PATH="$HOME/.cargo/bin:$HOME/.local/node/bin:$PATH"
exec npm run tauri dev
