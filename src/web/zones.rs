//! Keeps the page current (spec §7): renders every zone after each snapshot
//! and pushes only the zones whose HTML changed.

use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::{broadcast, watch};

use super::view::{Ctx, Zone, render_zone};
use crate::snapshot::Snapshot;

/// Every zone's current HTML, in page order.
pub type ZoneSet = Vec<(Zone, String)>;

/// Last rendered HTML of each zone.
#[derive(Debug)]
pub struct ZoneCache {
    ctx: Ctx,
    html: HashMap<Zone, String>,
}

impl ZoneCache {
    pub fn new(ctx: Ctx) -> Self {
        Self {
            ctx,
            html: HashMap::new(),
        }
    }

    /// Renders every zone; returns those whose HTML changed (all of them the
    /// first time).
    pub fn update(&mut self, snapshot: &Snapshot) -> Vec<(Zone, String)> {
        let mut changed = vec![];
        for zone in Zone::ALL {
            let html = render_zone(zone, &self.ctx, snapshot).into_string();
            if self.html.get(&zone) != Some(&html) {
                self.html.insert(zone, html.clone());
                changed.push((zone, html));
            }
        }
        changed
    }

    pub fn all(&self) -> ZoneSet {
        Zone::ALL
            .iter()
            .filter_map(|z| self.html.get(z).map(|h| (*z, h.clone())))
            .collect()
    }
}

/// Runs until the snapshot sender is gone.
pub async fn publish(
    mut cache: ZoneCache,
    mut snapshots: watch::Receiver<Arc<Snapshot>>,
    zones: watch::Sender<Arc<ZoneSet>>,
    updates: broadcast::Sender<(Zone, String)>,
) {
    loop {
        let snapshot = snapshots.borrow_and_update().clone();
        let changed = cache.update(&snapshot);
        if !changed.is_empty() {
            zones.send_replace(Arc::new(cache.all()));
            for update in changed {
                // No receivers just means no page is open.
                let _ = updates.send(update);
            }
        }
        if snapshots.changed().await.is_err() {
            break;
        }
    }
}
