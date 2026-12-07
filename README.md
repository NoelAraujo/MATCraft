# MATCraft

A MATLAB-inspired interface written in Rust (`egui` / `eframe`), targeting both **desktop** and **browser (WebAssembly)** and powered by Jupyter kernels (Python, Octave, Julia, R).

![MATCraft interface](app/shots/now.png)

> **Note:** this project is **not complete**. It is in early development and still has many small details, UI rough edges, and behaviors to fix and polish. **Contributors are very welcome!**

## Purpose

Provide a familiar MATLAB-style workspace (editor, Command Window / integrated console, file browser, variable workspace, and figure viewer), fully open-source and backed by Jupyter kernels already installed on your machine.

## Contributing

There is plenty of room for targeted improvements — from fixing small bugs and keyboard shortcuts to polishing panel behavior, kernel compatibility, and the web build. Feel free to open issues or submit pull requests.

## Prerequisites

### 1. System libraries

**Fedora:**
```bash
sudo dnf install -y \
  gcc gcc-c++ pkgconf-pkg-config \
  gtk3-devel webkit2gtk4.1-devel openssl-devel \
  libX11-devel libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel \
  wayland-devel alsa-lib-devel
```

**Ubuntu / Debian:**
```bash
sudo apt-get update && sudo apt-get install -y \
  build-essential pkg-config libssl-dev \
  libgtk-3-dev libwebkit2gtk-4.1-dev \
  libx11-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libasound2-dev
```

### 2. Rust, WebAssembly target, and Trunk

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"
rustup target add wasm32-unknown-unknown
cargo install --locked trunk
```

### 3. Jupyter kernels and console

MATCraft requires at least one Jupyter kernelspec (e.g., Python or Octave) and `jupyter_console` for the integrated console:

```bash
python3 -m pip install --user --break-system-packages ipykernel jupyter_console octave_kernel
python3 -m ipykernel install --user
```

*(Note: `octave_kernel` requires GNU Octave installed on the system. To run the example scripts in `testes/`, also install `numpy` and `matplotlib`.)*

## Building and Running

All commands below are run from inside the `app/` directory:

### Desktop
```bash
cd app
cargo build --release --bin matcraft
./target/release/matcraft
```

### Browser (local web server)
```bash
cd app
trunk build --release --locked
cargo build --release --bin matcraft-serve
./target/release/matcraft-serve --dist dist --bind 127.0.0.1:8731 --project ../testes
```

Open the URL printed in the terminal (`http://127.0.0.1:8731/?session=...`) in your browser.

More details on running, keyboard shortcuts, and environment variables can be found in [`app/COMO_RODAR.md`](app/COMO_RODAR.md).

## License

See [`app/LICENSE`](app/LICENSE) (`AGPL-3.0-or-later`).
