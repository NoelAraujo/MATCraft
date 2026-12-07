// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pedido de redesenho, sem egui e sem Tokio. O desktop e a web implementam isto.

pub trait Wake: Send + Sync {
    fn wake(&self);
}
