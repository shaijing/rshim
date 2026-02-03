# rshim

`rshim` is a lightweight, high-performance executable shim for Windows, written in Rust. It acts as a transparent proxy for command-line and GUI applications.

This project is inspired by [kiennq-shim](https://github.com/chawyehsu/kiennq-shim) and is designed to serve as the core shim mechanism for the **Spade** package manager.

## 🚀 Features

* **Ultra-Low Overhead:** Written in pure Rust with direct Win32 API calls via `windows-sys`.
* **Small Binary Size:** Optimized for minimal footprint using LTO and symbol stripping.
* **Smart Subsystem Detection:** Automatically detects if the target is a GUI or Console application and handles the terminal window accordingly.
* **Job Object Integration:** Ensures that child processes are terminated when the shim is closed (no "zombie" processes).
* **UAC Awareness:** Automatically requests elevation (UAC prompt) if the target executable requires administrator privileges.
* **Macro Support:** Supports the `%~dp0` macro in shim configuration to represent the shim's directory.

## 🛠 How it Works

When you run `app.exe` (which is actually `rshim.exe`), it looks for a file named `app.shim` in the same directory.

### Configuration Format (`.shim`)

The `.shim` file is a simple text file defining the path to the real executable and any mandatory arguments:

```ini
path = C:\Tools\ActualApp.exe
args = --config "%~dp0\config.toml"

```

1. **Path Resolution:** The shim reads the target path.
2. **Argument Merging:** It combines the `args` from the `.shim` file with any arguments passed to the shim at runtime.
3. **Process Creation:** It launches the target using `CreateProcessW`.
4. **Signal Forwarding:** It captures `Ctrl+C` and other signals, forwarding them to the child process.

## 📦 Installation

If you have Rust installed, you can build it from source:

```bash
cargo build --release

```

The resulting binary will be located at `target/release/rshim.exe`.

## 🔧 Usage

1. Rename `rshim.exe` to your desired name (e.g., `git.exe`).
2. Create a file named `git.shim` in the same folder.
3. Define the `path` to the actual binary in the `.shim` file.
4. Add the folder to your Windows `PATH`.

## 🏗 Build Optimizations

To keep the binary as small as possible, this project uses the following `Cargo.toml` profile:

* **Panic to Abort:** Removes stack unwinding code.
* **LTO (Link Time Optimization):** Performs aggressive cross-crate optimizations.
* **Strip:** Removes all debug symbols and table information.
* **Opt-level 'z':** Focuses strictly on reducing binary size.

## ⚖️ License

Distributed under the MIT or Apache-2.0 License. See `LICENSE` for more information.

