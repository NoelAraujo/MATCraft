// SPDX-License-Identifier: AGPL-3.0-or-later
//! Entrada desktop. A interface mora na biblioteca.

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result<()> {
    matcraft::run_desktop()
}

#[cfg(target_arch = "wasm32")]
fn main() {}
