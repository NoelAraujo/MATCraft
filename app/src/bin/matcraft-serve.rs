// SPDX-License-Identifier: AGPL-3.0-or-later
//! Servidor local: a página, a API e o WebSocket na mesma origem.

fn main() {
    if let Err(error) = matcraft::serve::main_from_args() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
