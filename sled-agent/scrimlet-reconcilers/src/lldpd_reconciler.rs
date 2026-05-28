// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Reconciler for configuration of `lldpd` within a scrimlet's switch zone.
//!
//! Unlike most reconcilers in this crate, `lldpd`'s configuration is managed
//! via SMF, not a dropshot server.

use crate::ScrimletReconcilersMode;
use crate::reconciler_task::Reconciler;
use crate::switch_zone_slot::ThisSledSwitchSlot;
use anyhow::anyhow;
use anyhow::bail;
use scuffle::HasComposedPropertyGroups;
use scuffle::Instance;
use scuffle::Scf;
use scuffle::Value;
use scuffle::error::SingleValueError;
use sled_agent_types::early_networking::RackNetworkConfig;
use sled_agent_types::system_networking::SystemNetworkingConfig;
use slog::Logger;
use slog::info;
use slog::warn;
use slog_error_chain::InlineErrorChain;
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::time::Duration;

// TODO-cleanup don't hardcode zone name?
const SWITCH_ZONE_NAME: &str = "oxz_switch";
const LLDPD_SERVICE_NAME: &str = "oxide/lldpd";
const LLDPD_INSTANCE_NAME: &str = "default";

#[derive(Debug, Clone)]
pub enum LldpdReconcilerStatus {
    Failed(String),
    SkippedConfigUpToDate,
    Reconciled {/* TODO fields */},
}

impl slog::KV for LldpdReconcilerStatus {
    fn serialize(
        &self,
        record: &slog::Record<'_>,
        serializer: &mut dyn slog::Serializer,
    ) -> slog::Result {
        todo!()
    }
}

#[derive(Debug)]
pub(crate) struct LldpdReconciler {
    switch_slot: ThisSledSwitchSlot,
    is_running_in_test_mode: bool,
}

impl Reconciler for LldpdReconciler {
    type Status = LldpdReconcilerStatus;

    const LOGGER_COMPONENT_NAME: &'static str = "LldpdReconciler";
    const RE_RECONCILE_INTERVAL: Duration = Duration::from_secs(30);

    fn new(
        mode: ScrimletReconcilersMode,
        switch_slot: ThisSledSwitchSlot,
        _parent_log: &slog::Logger,
    ) -> Self {
        let is_running_in_test_mode = match mode {
            ScrimletReconcilersMode::SwitchZone(_) => false,
            #[cfg(any(test, feature = "testing"))]
            ScrimletReconcilersMode::Test { .. } => true,
        };
        Self { switch_slot, is_running_in_test_mode }
    }

    async fn do_reconciliation(
        &mut self,
        system_networking_config: &SystemNetworkingConfig,
        log: &slog::Logger,
    ) -> Self::Status {
        if self.is_running_in_test_mode {
            // We can't run SMF-based reconcilers in test mode. We could thread
            // through a separate status variant just for this, but that'd be a
            // little painful for upstream callers; it's probably okay to report
            // any status, so we pick `Failed` to give a description of why we
            // didn't run.
            return LldpdReconcilerStatus::Failed(
                "reconcilation disabled \
                 (SMF within the switch zone not available in test mode)"
                    .to_string(),
            );
        }

        let result = {
            let config = system_networking_config.rack_network_config.clone();
            let log = log.clone();
            let switch_slot = self.switch_slot;
            tokio::task::spawn_blocking(move || {
                do_reconciliation_blocking(&config, switch_slot, &log)
            })
            .await
        };

        match result {
            Ok(Ok(status)) => status,
            Ok(Err(err)) => LldpdReconcilerStatus::Failed(format!(
                "reconciliation failed: {}",
                InlineErrorChain::new(&*err)
            )),
            Err(err) => {
                // We don't expect any of these cases, except possibly during
                // tokio runtime shutdown in unit tests, but it's easy to map
                // them to errors instead of panicking ourselves.
                if err.is_cancelled() {
                    LldpdReconcilerStatus::Failed(
                        "do_reconciliation_blocking() \
                         was cancelled unexpectedly"
                            .to_string(),
                    )
                } else if err.is_panic() {
                    LldpdReconcilerStatus::Failed(
                        "do_reconciliation_blocking() panicked".to_string(),
                    )
                } else {
                    LldpdReconcilerStatus::Failed(
                        "tokio::task::spawn_blocking() failed without \
                         being cancelled or panicking ?!"
                            .to_string(),
                    )
                }
            }
        }
    }
}

fn do_reconciliation_blocking(
    config: &RackNetworkConfig,
    our_switch_slot: ThisSledSwitchSlot,
    log: &Logger,
) -> anyhow::Result<LldpdReconcilerStatus> {
    // Connect to SMF inside the zone.
    let scf = Scf::connect_zone(SWITCH_ZONE_NAME)?;

    // Forward to the real function; it's separate so unit tests can connect to
    // an isolated `svc.configd` instead of requiring a real switch zone.
    do_reconciliation_blocking_impl(&scf, config, our_switch_slot, log)
}

fn do_reconciliation_blocking_impl(
    scf: &Scf<'_>,
    config: &RackNetworkConfig,
    our_switch_slot: ThisSledSwitchSlot,
    log: &Logger,
) -> anyhow::Result<LldpdReconcilerStatus> {
    let scope = scf.scope_local()?;
    let Some(service) = scope.service(LLDPD_SERVICE_NAME)? else {
        bail!("no `{LLDPD_SERVICE_NAME}` service present in switch zone");
    };
    let Some(mut instance) = service.instance(LLDPD_INSTANCE_NAME)? else {
        bail!("no `{LLDPD_INSTANCE_NAME}` instance within {}", service.fmri());
    };

    info!(log, "reading properties from running snapshot");
    let current_properties = current_port_configs(&instance, log)?;
    let desired_properties = desired_port_configs(config, our_switch_slot);

    todo!()
}

#[derive(Debug, Clone, Default, daft::Diffable)]
struct DiffablePortConfig {
    status: Option<String>,
    chassis_id: Option<String>,
    port_id: Option<String>,
    port_description: Option<String>,
    system_name: Option<String>,
    system_description: Option<String>,
    management_addrs: Vec<IpAddr>,
}

fn current_port_configs(
    instance: &Instance<'_>,
    log: &Logger,
) -> anyhow::Result<BTreeMap<String, DiffablePortConfig>> {
    let snapshot = instance
        .snapshot("running")?
        .ok_or_else(|| anyhow!("no running snapshot for lldpd"))?;

    let mut port_configs = BTreeMap::new();

    for pg in snapshot.property_groups_composed()? {
        let pg = pg?;

        // skip property groups that we're not responsible for reconciling
        if !pg.name().starts_with("port_") {
            continue;
        }

        let mut config = DiffablePortConfig::default();
        for (prop_name, destination) in [
            ("status", &mut config.status),
            ("chassis_id", &mut config.chassis_id),
            ("port_id", &mut config.port_id),
            ("port_description", &mut config.port_description),
            ("system_name", &mut config.system_name),
            ("system_description", &mut config.system_description),
        ] {
            let Some(prop) = pg.property(prop_name)? else {
                continue;
            };
            match prop.single_value() {
                Ok(Value::AString(value)) => {
                    *destination = Some(value);
                }
                Ok(value) => {
                    warn!(
                        log,
                        "ignoring unexpected SMF property value type";
                        "property" => prop.fmri(),
                        "type" => %value.kind(),
                        "value" => %value.display_smf(),
                    );
                }
                Err(SingleValueError::NoValues { .. }) => {
                    warn!(
                        log, "SMF property exists but has no values";
                        "property" => prop.fmri(),
                    );
                }
                Err(SingleValueError::MultipleValues { .. }) => {
                    warn!(
                        log,
                        "ignoring SMF property with multiple values";
                        "property" => prop.fmri(),
                    );
                }
                Err(err @ SingleValueError::IterError(_)) => bail!(err),
            }
        }

        if let Some(prop) = pg.property("management_addrs")? {
            for value in prop.values()? {
                match value? {
                    Value::AString(value) => match value.parse::<IpAddr>() {
                        Ok(ip) => {
                            config.management_addrs.push(ip);
                        }
                        Err(err) => {
                            warn!(
                                log,
                                "ignoring invalid SMF property value \
                                 (expected IP address)";
                                "property" => prop.fmri(),
                                "value" => value,
                                InlineErrorChain::new(&err),
                            );
                        }
                    },
                    other => {
                        warn!(
                            log,
                            "ignoring unexpected SMF property value type";
                            "property" => prop.fmri(),
                            "type" => %other.kind(),
                            "value" => %other.display_smf(),
                        );
                    }
                }
            }
        }

        port_configs.insert(pg.name().to_string(), config);
    }

    Ok(port_configs)
}

fn desired_port_configs(
    rack_config: &RackNetworkConfig,
    our_switch_slot: ThisSledSwitchSlot,
) -> BTreeMap<String, DiffablePortConfig> {
    rack_config
        .ports
        .iter()
        .filter(|port| port.switch == our_switch_slot)
        .filter_map(|port_config| {
            let config = port_config.lldp.as_ref()?;

            let name = format!("port_{}", port_config.port);
            let value = DiffablePortConfig {
                status: Some(config.status.to_lldpd_smf_property().to_owned()),
                chassis_id: config.chassis_id.clone(),
                port_id: config.port_id.clone(),
                port_description: config.port_description.clone(),
                system_name: config.system_name.clone(),
                system_description: config.system_description.clone(),
                management_addrs: config
                    .management_addrs
                    .clone()
                    .unwrap_or_default(),
            };

            Some((name, value))
        })
        .collect()
}
