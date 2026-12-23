//! Метрики в формате Prometheus.

use crate::EdgeGateway;
use cryptox_storage::EncryptedStorageEngine;
use std::fmt::Write as _;

impl EdgeGateway {
    /// Экспорт метрик телеметрии и безопасности в стандартном формате **Prometheus Exposition Format (`0.0.4`)**.
    #[must_use]
    pub fn render_prometheus_metrics(
        &self,
        disk_storage: Option<&EncryptedStorageEngine>,
    ) -> String {
        let mut out = String::with_capacity(2048);
        let _ = writeln!(
            out,
            "# HELP cryptox_hotpath_messages_routed_total Total E2EE envelopes routed on the hot path"
        );
        let _ = writeln!(out, "# TYPE cryptox_hotpath_messages_routed_total counter");
        let _ = writeln!(
            out,
            "cryptox_hotpath_messages_routed_total {}",
            self.hotpath_messages_routed()
        );

        let _ = writeln!(
            out,
            "# HELP cryptox_absorbed_sidecar_failures_total Sidecar failures absorbed by Bulkhead without dropping chats"
        );
        let _ = writeln!(
            out,
            "# TYPE cryptox_absorbed_sidecar_failures_total counter"
        );
        let _ = writeln!(
            out,
            "cryptox_absorbed_sidecar_failures_total {}",
            self.absorbed_sidecar_failures()
        );

        let _ = writeln!(
            out,
            "# HELP cryptox_zero_trust_intrusions_blocked_total Unauthorized or replayed internal RPC frames blocked"
        );
        let _ = writeln!(
            out,
            "# TYPE cryptox_zero_trust_intrusions_blocked_total counter"
        );
        let _ = writeln!(
            out,
            "cryptox_zero_trust_intrusions_blocked_total {}",
            self.zero_trust_intrusions_blocked()
        );

        let _ = writeln!(
            out,
            "# HELP cryptox_rate_limited_requests_blocked_total Requests rejected by per-user TokenBucketRateLimiter"
        );
        let _ = writeln!(
            out,
            "# TYPE cryptox_rate_limited_requests_blocked_total counter"
        );
        let _ = writeln!(
            out,
            "cryptox_rate_limited_requests_blocked_total {}",
            self.rate_limited_requests_blocked()
        );

        let _ = writeln!(
            out,
            "# HELP cryptox_circuit_breaker_state Current 3-state circuit breaker state (0=Closed, 1=HalfOpen, 2=Open)"
        );
        let _ = writeln!(out, "# TYPE cryptox_circuit_breaker_state gauge");
        for (name, cb) in [
            ("messaging_svc", self.messaging_circuit_breaker()),
            ("auth_vault_svc", self.auth_circuit_breaker()),
            ("user_directory_svc", self.directory_circuit_breaker()),
            ("presence_receipts_svc", self.presence_circuit_breaker()),
        ] {
            let _ = writeln!(
                out,
                "cryptox_circuit_breaker_state{{service=\"{name}\"}} {}",
                cb.state() as u8
            );
            let _ = writeln!(
                out,
                "cryptox_circuit_breaker_trips_total{{service=\"{name}\"}} {}",
                cb.trip_count()
            );
            let _ = writeln!(
                out,
                "cryptox_circuit_breaker_auto_heals_total{{service=\"{name}\"}} {}",
                cb.auto_heal_count()
            );
        }

        if let Some(storage) = disk_storage {
            let snap = storage.metrics();
            let _ = writeln!(
                out,
                "cryptox_storage_l1_cache_hits_total {}",
                snap.l1_cache_hits
            );
            let _ = writeln!(
                out,
                "cryptox_storage_l2_disk_reads_total {}",
                snap.l2_disk_reads
            );
            let _ = writeln!(
                out,
                "cryptox_storage_disk_batch_commits_total {}",
                snap.disk_group_commits
            );
        }

        out
    }
}
