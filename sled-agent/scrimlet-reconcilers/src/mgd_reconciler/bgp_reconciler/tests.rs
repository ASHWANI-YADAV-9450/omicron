// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use assert_matches::assert_matches;
use gateway_messages::SpPort;
use mg_admin_client::types::Neighbor as MgdNeighbor;
use mg_admin_client::types::Origin4 as MgdOrigin4;
use mg_admin_client::types::Origin6 as MgdOrigin6;
use proptest::collection::vec;
use proptest::prelude::Strategy;
use proptest::prelude::any;
use proptest::prelude::proptest as proptest_macro;
use sled_agent_types::early_networking::LinkSpeed;
use sled_agent_types::early_networking::MaxPathConfig;
use sled_agent_types::early_networking::PortConfig;
use sled_agent_types::early_networking::RouterLifetimeConfig;
use sled_agent_types::early_networking::RouterPeerIpAddr;
use sled_agent_types::early_networking::SwitchSlot;
use std::collections::BTreeMap;
use test_strategy::proptest;
use tokio::task::block_in_place;

/*
/// Build a minimal `BgpPeerConfig` with a numbered peer address.
fn numbered_peer(asn: u32, addr: &str) -> BgpPeerConfig {
    BgpPeerConfig {
        asn,
        port: String::new(),
        addr: RouterPeerType::Numbered { ip: addr.parse().unwrap() },
        hold_time: None,
        idle_hold_time: None,
        delay_open: None,
        connect_retry: None,
        keepalive: None,
        remote_asn: None,
        min_ttl: None,
        md5_auth_key: None,
        multi_exit_discriminator: None,
        communities: Vec::new(),
        local_pref: None,
        enforce_first_as: false,
        allowed_import: ImportExportPolicy::NoFiltering,
        allowed_export: ImportExportPolicy::NoFiltering,
        vlan_id: None,
    }
}

/// Build a minimal `BgpPeerConfig` with an unnumbered peer.
fn unnumbered_peer(asn: u32) -> BgpPeerConfig {
    BgpPeerConfig {
        asn,
        port: String::new(),
        addr: RouterPeerType::Unnumbered {
            router_lifetime: RouterLifetimeConfig::default(),
        },
        hold_time: None,
        idle_hold_time: None,
        delay_open: None,
        connect_retry: None,
        keepalive: None,
        remote_asn: None,
        min_ttl: None,
        md5_auth_key: None,
        multi_exit_discriminator: None,
        communities: Vec::new(),
        local_pref: None,
        enforce_first_as: false,
        allowed_import: ImportExportPolicy::NoFiltering,
        allowed_export: ImportExportPolicy::NoFiltering,
        vlan_id: None,
    }
}

fn bgp_config(asn: u32) -> BgpConfig {
    BgpConfig {
        asn,
        originate: Vec::new(),
        shaper: None,
        checker: None,
        max_paths: MaxPathConfig::default(),
    }
}
*/

/// Build a minimal `PortConfig` on the given switch with the given BGP peers.
fn port_config(
    switch: SwitchSlot,
    port: &str,
    bgp_peers: Vec<BgpPeerConfig>,
) -> PortConfig {
    PortConfig {
        routes: Vec::new(),
        addresses: Vec::new(),
        switch,
        port: port.to_string(),
        uplink_port_speed: LinkSpeed::Speed100G,
        uplink_port_fec: None,
        bgp_peers,
        autoneg: false,
        lldp: None,
        tx_eq: None,
    }
}

fn rack_config(
    ports: Vec<PortConfig>,
    bgp: Vec<BgpConfig>,
) -> RackNetworkConfig {
    RackNetworkConfig {
        rack_subnet: "fd00::/48".parse().unwrap(),
        infra_ip_first: "10.0.0.1".parse().unwrap(),
        infra_ip_last: "10.0.0.100".parse().unwrap(),
        ports,
        bgp,
        bfd: Vec::new(),
    }
}

/*
#[test]
fn no_bgp_config() {
    let logctx = omicron_test_utils::dev::test_setup_log("no_bgp_config");
    let config = rack_config(vec![], vec![]);

    let result = build_apply_request(
        &config,
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    );
    assert!(
        matches!(result, BuildApplyRequestResult::SkippedNoConfig),
        "expected SkippedNoConfig, got {result:?}"
    );

    logctx.cleanup_successful();
}

#[test]
fn no_ports_on_our_switch() {
    let logctx =
        omicron_test_utils::dev::test_setup_log("no_ports_on_our_switch");

    // Port on Switch1, but we are Switch0 (TEST_FAKE).
    let config = rack_config(
        vec![port_config(
            SwitchSlot::Switch1,
            "qsfp0",
            vec![numbered_peer(65000, "10.0.0.1")],
        )],
        vec![bgp_config(65000)],
    );

    let result = build_apply_request(
        &config,
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    );
    assert!(
        matches!(result, BuildApplyRequestResult::SkippedNoConfig),
        "expected SkippedNoConfig, got {result:?}"
    );

    logctx.cleanup_successful();
}

#[test]
fn single_numbered_peer() {
    let logctx =
        omicron_test_utils::dev::test_setup_log("single_numbered_peer");

    let config = rack_config(
        vec![port_config(
            SwitchSlot::Switch0,
            "qsfp0",
            vec![numbered_peer(65000, "10.0.0.1")],
        )],
        vec![bgp_config(65000)],
    );

    let result = build_apply_request(
        &config,
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    );
    let BuildApplyRequestResult::Ok {
        bgp_request,
        fanout_request,
        bad_peer_asns,
    } = result
    else {
        panic!("expected Ok, got {result:?}");
    };

    assert_eq!(bgp_request.asn, 65000);
    assert_eq!(bgp_request.peers.len(), 1);
    assert!(bgp_request.unnumbered_peers.is_empty());
    assert_eq!(bgp_request.peers["qsfp0"].len(), 1);
    assert_eq!(bgp_request.peers["qsfp0"][0].host, "10.0.0.1:179");
    assert_eq!(fanout_request.fanout.get(), 1);
    assert!(bad_peer_asns.is_empty());

    logctx.cleanup_successful();
}

#[test]
fn single_unnumbered_peer() {
    let logctx =
        omicron_test_utils::dev::test_setup_log("single_unnumbered_peer");

    let config = rack_config(
        vec![port_config(
            SwitchSlot::Switch0,
            "qsfp0",
            vec![unnumbered_peer(65000)],
        )],
        vec![bgp_config(65000)],
    );

    let result = build_apply_request(
        &config,
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    );
    let BuildApplyRequestResult::Ok { bgp_request, bad_peer_asns, .. } = result
    else {
        panic!("expected Ok, got {result:?}");
    };

    assert_eq!(bgp_request.asn, 65000);
    assert!(bgp_request.peers.is_empty());
    assert_eq!(bgp_request.unnumbered_peers.len(), 1);
    assert_eq!(bgp_request.unnumbered_peers["qsfp0"].len(), 1);
    assert_eq!(
        bgp_request.unnumbered_peers["qsfp0"][0].name,
        "unnumbered-qsfp0"
    );
    assert_eq!(
        bgp_request.unnumbered_peers["qsfp0"][0].interface,
        "tfportqsfp0_0"
    );
    assert!(bad_peer_asns.is_empty());

    logctx.cleanup_successful();
}

#[test]
fn multiple_peers_on_multiple_ports() {
    let logctx = omicron_test_utils::dev::test_setup_log(
        "multiple_peers_on_multiple_ports",
    );

    let config = rack_config(
        vec![
            port_config(
                SwitchSlot::Switch0,
                "qsfp0",
                vec![numbered_peer(65000, "10.0.0.1")],
            ),
            port_config(
                SwitchSlot::Switch0,
                "qsfp1",
                vec![
                    numbered_peer(65000, "10.0.1.1"),
                    numbered_peer(65000, "10.0.1.2"),
                ],
            ),
        ],
        vec![bgp_config(65000)],
    );

    let result = build_apply_request(
        &config,
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    );
    let BuildApplyRequestResult::Ok { bgp_request, bad_peer_asns, .. } = result
    else {
        panic!("expected Ok, got {result:?}");
    };

    assert_eq!(bgp_request.peers.len(), 2);
    assert_eq!(bgp_request.peers["qsfp0"].len(), 1);
    assert_eq!(bgp_request.peers["qsfp1"].len(), 2);
    assert!(bad_peer_asns.is_empty());

    logctx.cleanup_successful();
}

#[test]
fn filters_other_switch_slot() {
    let logctx =
        omicron_test_utils::dev::test_setup_log("filters_other_switch_slot");

    // Ports on both switches; we should only get Switch0's peer.
    let config = rack_config(
        vec![
            port_config(
                SwitchSlot::Switch0,
                "qsfp0",
                vec![numbered_peer(65000, "10.0.0.1")],
            ),
            port_config(
                SwitchSlot::Switch1,
                "qsfp0",
                vec![numbered_peer(65000, "10.1.0.1")],
            ),
        ],
        vec![bgp_config(65000)],
    );

    let result = build_apply_request(
        &config,
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    );
    let BuildApplyRequestResult::Ok { bgp_request, .. } = result else {
        panic!("expected Ok, got {result:?}");
    };

    assert_eq!(bgp_request.peers.len(), 1);
    assert_eq!(bgp_request.peers["qsfp0"][0].host, "10.0.0.1:179");

    logctx.cleanup_successful();
}

#[test]
fn peer_asn_not_in_bgp_config_all_fail() {
    let logctx = omicron_test_utils::dev::test_setup_log(
        "peer_asn_not_in_bgp_config_all_fail",
    );

    // Peer references ASN 65000, but no top-level BgpConfig has that ASN.
    let config = rack_config(
        vec![port_config(
            SwitchSlot::Switch0,
            "qsfp0",
            vec![numbered_peer(65000, "10.0.0.1")],
        )],
        vec![bgp_config(65001)],
    );

    let result = build_apply_request(
        &config,
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    );
    let BuildApplyRequestResult::SkippedInvalidConfig { bad_peer_asns } =
        result
    else {
        panic!("expected SkippedInvalidConfig, got {result:?}");
    };

    assert_eq!(bad_peer_asns, BTreeSet::from([65000]));

    logctx.cleanup_successful();
}

#[test]
fn mismatched_asn_across_ports() {
    let logctx =
        omicron_test_utils::dev::test_setup_log("mismatched_asn_across_ports");

    // First port has ASN 65000 (matches a config), second port has ASN 65001
    // (different ASN, should be skipped).
    let config = rack_config(
        vec![
            port_config(
                SwitchSlot::Switch0,
                "qsfp0",
                vec![numbered_peer(65000, "10.0.0.1")],
            ),
            port_config(
                SwitchSlot::Switch0,
                "qsfp1",
                vec![numbered_peer(65001, "10.0.1.1")],
            ),
        ],
        vec![bgp_config(65000), bgp_config(65001)],
    );

    let result = build_apply_request(
        &config,
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    );
    let BuildApplyRequestResult::Ok { bgp_request, bad_peer_asns, .. } = result
    else {
        panic!("expected Ok with bad_peer_asns, got {result:?}");
    };

    // First peer should succeed, second should be skipped.
    assert_eq!(bgp_request.asn, 65000);
    assert_eq!(bgp_request.peers.len(), 1);
    assert!(bgp_request.peers.contains_key("qsfp0"));
    assert_eq!(bad_peer_asns, BTreeSet::from([65001]));

    logctx.cleanup_successful();
}

#[test]
fn originate_prefixes() {
    let logctx = omicron_test_utils::dev::test_setup_log("originate_prefixes");

    let mut bgp = bgp_config(65000);
    bgp.originate =
        vec!["10.0.0.0/24".parse().unwrap(), "2001:db8::/48".parse().unwrap()];

    let config = rack_config(
        vec![port_config(
            SwitchSlot::Switch0,
            "qsfp0",
            vec![numbered_peer(65000, "10.0.0.1")],
        )],
        vec![bgp],
    );

    let result = build_apply_request(
        &config,
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    );
    let BuildApplyRequestResult::Ok { bgp_request, .. } = result else {
        panic!("expected Ok, got {result:?}");
    };

    assert_eq!(bgp_request.originate.len(), 2);

    logctx.cleanup_successful();
}

#[test]
fn checker_and_shaper() {
    let logctx = omicron_test_utils::dev::test_setup_log("checker_and_shaper");

    let mut bgp = bgp_config(65000);
    bgp.checker = Some("checker_code".to_string());
    bgp.shaper = Some("shaper_code".to_string());

    let config = rack_config(
        vec![port_config(
            SwitchSlot::Switch0,
            "qsfp0",
            vec![numbered_peer(65000, "10.0.0.1")],
        )],
        vec![bgp],
    );

    let result = build_apply_request(
        &config,
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    );
    let BuildApplyRequestResult::Ok { bgp_request, .. } = result else {
        panic!("expected Ok, got {result:?}");
    };

    let checker = bgp_request.checker.unwrap();
    assert_eq!(checker.asn, 65000);
    assert_eq!(checker.code, "checker_code");

    let shaper = bgp_request.shaper.unwrap();
    assert_eq!(shaper.asn, 65000);
    assert_eq!(shaper.code, "shaper_code");

    logctx.cleanup_successful();
}

#[test]
fn max_paths_fanout() {
    let logctx = omicron_test_utils::dev::test_setup_log("max_paths_fanout");

    let mut bgp = bgp_config(65000);
    bgp.max_paths = MaxPathConfig::new(8).unwrap();

    let config = rack_config(
        vec![port_config(
            SwitchSlot::Switch0,
            "qsfp0",
            vec![numbered_peer(65000, "10.0.0.1")],
        )],
        vec![bgp],
    );

    let result = build_apply_request(
        &config,
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    );
    let BuildApplyRequestResult::Ok { fanout_request, .. } = result else {
        panic!("expected Ok, got {result:?}");
    };

    assert_eq!(fanout_request.fanout.get(), 8);

    logctx.cleanup_successful();
}

#[test]
fn mixed_numbered_and_unnumbered_peers() {
    let logctx = omicron_test_utils::dev::test_setup_log(
        "mixed_numbered_and_unnumbered_peers",
    );

    let config = rack_config(
        vec![
            port_config(
                SwitchSlot::Switch0,
                "qsfp0",
                vec![numbered_peer(65000, "10.0.0.1")],
            ),
            port_config(
                SwitchSlot::Switch0,
                "qsfp1",
                vec![unnumbered_peer(65000)],
            ),
        ],
        vec![bgp_config(65000)],
    );

    let result = build_apply_request(
        &config,
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    );
    let BuildApplyRequestResult::Ok { bgp_request, bad_peer_asns, .. } = result
    else {
        panic!("expected Ok, got {result:?}");
    };

    assert_eq!(bgp_request.peers.len(), 1);
    assert_eq!(bgp_request.unnumbered_peers.len(), 1);
    assert!(bgp_request.peers.contains_key("qsfp0"));
    assert!(bgp_request.unnumbered_peers.contains_key("qsfp1"));
    assert!(bad_peer_asns.is_empty());

    logctx.cleanup_successful();
}

#[test]
fn peer_defaults_applied() {
    let logctx =
        omicron_test_utils::dev::test_setup_log("peer_defaults_applied");

    let config = rack_config(
        vec![port_config(
            SwitchSlot::Switch0,
            "qsfp0",
            vec![numbered_peer(65000, "10.0.0.1")],
        )],
        vec![bgp_config(65000)],
    );

    let result = build_apply_request(
        &config,
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    );
    let BuildApplyRequestResult::Ok { bgp_request, .. } = result else {
        panic!("expected Ok, got {result:?}");
    };

    let peer = &bgp_request.peers["qsfp0"][0];
    assert_eq!(peer.hold_time, BgpPeerConfig::DEFAULT_HOLD_TIME);
    assert_eq!(peer.idle_hold_time, BgpPeerConfig::DEFAULT_IDLE_HOLD_TIME);
    assert_eq!(peer.delay_open, BgpPeerConfig::DEFAULT_DELAY_OPEN);
    assert_eq!(peer.connect_retry, BgpPeerConfig::DEFAULT_CONNECT_RETRY);
    assert_eq!(peer.keepalive, BgpPeerConfig::DEFAULT_KEEPALIVE);
    assert_eq!(peer.resolution, BGP_SESSION_RESOLUTION);
    assert!(!peer.passive);

    logctx.cleanup_successful();
}

#[test]
fn import_export_policies_carried_through() {
    let logctx = omicron_test_utils::dev::test_setup_log(
        "import_export_policies_carried_through",
    );

    let mut peer = numbered_peer(65000, "10.0.0.1");
    peer.allowed_import =
        ImportExportPolicy::Allow(vec!["10.0.0.0/24".parse().unwrap()]);
    peer.allowed_export =
        ImportExportPolicy::Allow(vec!["10.1.0.0/24".parse().unwrap()]);

    let config = rack_config(
        vec![port_config(SwitchSlot::Switch0, "qsfp0", vec![peer])],
        vec![bgp_config(65000)],
    );

    let result = build_apply_request(
        &config,
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    );
    let BuildApplyRequestResult::Ok { bgp_request, .. } = result else {
        panic!("expected Ok, got {result:?}");
    };

    let mgd_peer = &bgp_request.peers["qsfp0"][0];
    let ipv4_unicast = mgd_peer.ipv4_unicast.as_ref().unwrap();

    match &ipv4_unicast.import_policy {
        MgdImportExportPolicy4::Allow(prefixes) => {
            assert_eq!(prefixes.len(), 1);
        }
        other => panic!("expected Allow, got {other:?}"),
    }

    match &ipv4_unicast.export_policy {
        MgdImportExportPolicy4::Allow(prefixes) => {
            assert_eq!(prefixes.len(), 1);
        }
        other => panic!("expected Allow, got {other:?}"),
    }

    logctx.cleanup_successful();
}
*/

#[derive(Debug, Clone, test_strategy::Arbitrary)]
struct TestInput {
    asn: u32,

    #[strategy(any::<BgpConfig>().prop_map(move |mut config| {
        config.asn = #asn;
        config
    }))]
    bgp_config: BgpConfig,

    #[strategy(
        vec(any::<(RouterPeerIpAddr, BgpPeerConfig)>(), 1..=8)
            .prop_map(move |items| {
                items
                    .into_iter()
                    .map(|(ip, mut peer)| {
                        peer.asn = #asn;
                        peer.addr = RouterPeerType::Numbered { ip };
                        (ip, peer)
                    })
                    .collect()
            })
    )]
    numbered_peers: BTreeMap<RouterPeerIpAddr, BgpPeerConfig>,

    #[strategy(
        vec(any::<(String, RouterLifetimeConfig, BgpPeerConfig)>(), 1..=8)
            .prop_map(move |items| {
                items
                    .into_iter()
                    .map(|(port, router_lifetime, mut peer)| {
                        peer.asn = #asn;
                        peer.addr = RouterPeerType::Unnumbered {
                            router_lifetime,
                        };
                        (port, peer)
                    })
                    .collect()
            })
    )]
    unnumbered_peers: BTreeMap<String, BgpPeerConfig>,
}

impl TestInput {
    fn rack_network_config(&self) -> RackNetworkConfig {
        // port name for numbered peers doesn't matter - see
        // https://github.com/oxidecomputer/maghemite/issues/768
        let mut qsfp0 =
            self.numbered_peers.values().cloned().collect::<Vec<_>>();
        if let Some(unnumbered_qsfp0) = self.unnumbered_peers.get("qsfp0") {
            qsfp0.push(unnumbered_qsfp0.clone());
        }
        let mut all_ports =
            vec![port_config(SwitchSlot::Switch0, "qsfp0", qsfp0)];
        for (port, config) in &self.unnumbered_peers {
            if port != "qsfp0" {
                all_ports.push(port_config(
                    SwitchSlot::Switch0,
                    port,
                    vec![config.clone()],
                ));
            }
        }
        rack_config(all_ports, vec![self.bgp_config.clone()])
    }

    fn numbered_peers(&self) -> impl Iterator<Item = &BgpPeerConfig> {
        self.numbered_peers.values()
    }

    fn unnumbered_peers(&self) -> impl Iterator<Item = &BgpPeerConfig> {
        self.unnumbered_peers.values()
    }

    fn expected_origin4(&self) -> BTreeSet<MgdPrefix4> {
        self.bgp_config
            .originate
            .iter()
            .filter_map(|net| match net {
                IpNet::V4(net) => Some(oxnet4_to_mgdprefix4(*net)),
                IpNet::V6(_) => None,
            })
            .collect()
    }

    fn expected_origin6(&self) -> BTreeSet<MgdPrefix6> {
        self.bgp_config
            .originate
            .iter()
            .filter_map(|net| match net {
                IpNet::V6(net) => Some(oxnet6_to_mgdprefix6(*net)),
                IpNet::V4(_) => None,
            })
            .collect()
    }
}

// Simple proptest to confirm our `Arbitrary` impl for `TestInput` produces
// valid desired configurations
#[proptest]
fn proptest_valid_input(input: TestInput) {
    let logctx =
        omicron_test_utils::dev::test_setup_log("proptest_valid_input");

    match DiffableBgpConfig::from_desired_config(
        &input.rack_network_config(),
        ThisSledSwitchSlot::TEST_FAKE,
    ) {
        Ok(_) => (),
        Err(err) => panic!("invalid config: {err:#}"),
    }
    /*
    match build_apply_request(
        &input.rack_network_config(),
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    ) {
        BuildApplyRequestResult::Ok {
            bgp_request,
            fanout_request,
            bad_peer_asns,
        } => {
            let MgdBgpApplyRequest {
                asn,
                checker,
                originate,
                peers,
                shaper,
                unnumbered_peers,
            } = bgp_request;
            assert_eq!(asn, input.asn);
            assert_eq!(
                checker.as_ref().map(|s| &s.code),
                input.bgp_config.checker.as_ref()
            );
            assert_eq!(
                shaper.as_ref().map(|s| &s.code),
                input.bgp_config.shaper.as_ref()
            );

            // The mgd API types don't implement PartialEq, so for these vec /
            // map types we only assert that the counts match.
            assert_eq!(originate.len(), input.bgp_config.originate.len());

            // our test input only configures port qsfp0
            assert!(peers.len() <= 1);
            assert!(unnumbered_peers.len() <= 1);

            if peers.len() == 1 {
                let peers = peers.get("qsfp0").unwrap();
                assert_eq!(peers.len(), input.numbered_peers().count());
            }

            if unnumbered_peers.len() == 1 {
                let unnumbered_peers = unnumbered_peers.get("qsfp0").unwrap();
                assert_eq!(
                    unnumbered_peers.len(),
                    input.unnumbered_peers().count()
                );
            }

            let MgdBestpathFanoutRequest { fanout } = fanout_request;
            assert_eq!(fanout, input.bgp_config.max_paths.as_nonzero_u8());

            assert_eq!(bad_peer_asns, BTreeSet::new());
        }
        result @ (BuildApplyRequestResult::SkippedNoConfig
        | BuildApplyRequestResult::SkippedInvalidConfig { .. }) => {
            panic!("unexpected result: {result:?}")
        }
    }
    */

    logctx.cleanup_successful();
}

fn check_mgd_state_against_expected_config(
    neighbor: &MgdNeighbor,
    config: &BgpPeerConfig,
) {
    let BgpPeerConfig {
        asn,
        // TODO-correctness Confirm this isn't reported in `MgdNeighbor` - I'm
        // not sure we even use it at all in the reconciler? If that's right
        // there's no way for MGD to report it back to us.
        port: _,
        addr,
        hold_time,
        idle_hold_time,
        delay_open,
        connect_retry,
        keepalive,
        remote_asn,
        min_ttl,
        md5_auth_key,
        multi_exit_discriminator,
        communities,
        local_pref,
        enforce_first_as,
        allowed_import,
        allowed_export,
        vlan_id,
    } = config;

    assert_eq!(neighbor.asn, *asn);
    match addr {
        RouterPeerType::Unnumbered { .. } => todo!(),
        RouterPeerType::Numbered { .. } => {
            // Our test input attaches all numbered peers to qsfp0.
            assert_eq!(neighbor.group, "qsfp0");
        }
    }

    // MGD fills in defaults for many fields if we don't specify a desired
    // value. This macro checks that if we set a value, MGD's value matches. If
    // we didn't set a value, we don't check that field.
    macro_rules! check_if_set {
        ($name:ident) => {
            if let Some(expected) = *$name {
                assert_eq!(
                    neighbor.$name, expected,
                    concat!("unexpected ", stringify!($name)),
                );
            }
        };
    }
    check_if_set!(hold_time);
    check_if_set!(idle_hold_time);
    check_if_set!(delay_open);
    check_if_set!(connect_retry);
    check_if_set!(keepalive);

    // These fields can be compared directly.
    assert_eq!(neighbor.remote_asn, *remote_asn);
    assert_eq!(neighbor.min_ttl, *min_ttl);
    assert_eq!(neighbor.md5_auth_key, *md5_auth_key);
    assert_eq!(neighbor.multi_exit_discriminator, *multi_exit_discriminator);
    assert_eq!(neighbor.communities, *communities);
    assert_eq!(neighbor.local_pref, *local_pref);
    assert_eq!(neighbor.enforce_first_as, *enforce_first_as);
    assert_eq!(neighbor.vlan_id, *vlan_id);

    // Checking import/export policy is more complicated.
    fn check_policy(
        config_policy: &ImportExportPolicy,
        ipv4_unicast: &MgdImportExportPolicy4,
        ipv6_unicast: &MgdImportExportPolicy6,
    ) {
        match config_policy {
            ImportExportPolicy::NoFiltering => {
                assert_matches!(
                    ipv4_unicast,
                    MgdImportExportPolicy4::NoFiltering
                );
                assert_matches!(
                    ipv6_unicast,
                    MgdImportExportPolicy6::NoFiltering
                );
            }
            ImportExportPolicy::Allow(nets) => {
                let mut nets4 = nets
                    .iter()
                    .filter_map(|x| match x {
                        IpNet::V4(p) => Some(oxnet4_to_mgdprefix4(*p)),
                        IpNet::V6(_) => None,
                    })
                    .collect::<Vec<_>>();
                let mut nets6 = nets
                    .iter()
                    .filter_map(|x| match x {
                        IpNet::V6(p) => Some(oxnet6_to_mgdprefix6(*p)),
                        IpNet::V4(_) => None,
                    })
                    .collect::<Vec<_>>();

                // MGD current sorts these lists; if that changes in the future,
                // we could change this comparison to use sets instead of vecs,
                // or we could sort both vecs.
                nets4.sort_unstable();
                nets6.sort_unstable();

                assert_matches!(
                    ipv4_unicast,
                    MgdImportExportPolicy4::Allow(allowed) if *allowed == nets4
                );
                assert_matches!(
                    ipv6_unicast,
                    MgdImportExportPolicy6::Allow(allowed) if *allowed == nets6
                );
            }
        }
    }
    check_policy(
        allowed_import,
        &neighbor.ipv4_unicast.as_ref().unwrap().import_policy,
        &neighbor.ipv6_unicast.as_ref().unwrap().import_policy,
    );
    check_policy(
        allowed_export,
        &neighbor.ipv4_unicast.as_ref().unwrap().export_policy,
        &neighbor.ipv6_unicast.as_ref().unwrap().export_policy,
    );
}

async fn run_one_proptest_input(
    input: &TestInput,
    client: &Client,
    log: &Logger,
) {
    let status = reconcile(
        &client,
        &input.rack_network_config(),
        ThisSledSwitchSlot::TEST_FAKE,
        &log,
    )
    .await;

    match status {
        MgdBgpReconcilerStatus::Success { .. } => {}
        _ => {
            panic!("unspected status: {status:?}")
        }
    }

    // --- post-reconciliation checks of mgd state ---

    // confirm our bgp_config.originate is set
    let MgdOrigin4 { asn, prefixes } =
        client.read_origin4(input.asn).await.unwrap().into_inner();
    assert_eq!(asn, input.asn);
    assert_eq!(
        prefixes.into_iter().collect::<BTreeSet<_>>(),
        input.expected_origin4()
    );
    let MgdOrigin6 { asn, prefixes } =
        client.read_origin6(input.asn).await.unwrap().into_inner();
    assert_eq!(asn, input.asn);
    assert_eq!(
        prefixes.into_iter().collect::<BTreeSet<_>>(),
        input.expected_origin6()
    );

    // TODO
    let numbered_neighbors =
        client.read_neighbors(input.asn).await.unwrap().into_inner();
    for neighbor in &numbered_neighbors {
        let addr: RouterPeerIpAddr = neighbor.name.parse().unwrap();
        let config = input.numbered_peers.get(&addr).unwrap();
        check_mgd_state_against_expected_config(neighbor, config);
    }
    assert_eq!(numbered_neighbors.len(), input.numbered_peers.len());

    let unnumbered_neighbors = client
        .read_unnumbered_neighbors_v2(input.asn)
        .await
        .unwrap()
        .into_inner();
    /*
    for neighbor in &unnumbered_neighbors {
        //assert_eq!(neighbor.name, "unnumbered-qsfp0");
        //assert_eq!(neighbor.interface, "tfportqsfp0_0");
    }
    assert_eq!(unnumbered_neighbors.len(), input.unnumbered_peers.len());
    */
}

#[tokio::test(flavor = "multi_thread")]
async fn proptest_full_reconciliation() {
    let logctx =
        omicron_test_utils::dev::test_setup_log("proptest_full_reconciliation");
    let mgsctx = gateway_test_utils::setup::test_setup(
        "proptest_full_reconciliation",
        SpPort::One,
    )
    .await;
    let mut mgdctx = omicron_test_utils::dev::maghemite::MgdInstance::start(
        0,
        mgsctx.address().into(),
    )
    .await
    .expect("started mgd");
    let client = Client::new(
        &format!("http://{}", mgdctx.address()),
        logctx.log.clone(),
    );
    let rt = tokio::runtime::Handle::current();

    proptest_macro!(|(input: TestInput)| {
        // Do a little dance to call our async `one_test_invocation` within the
        // non-async `proptest_macro!()` context.
        block_in_place(|| rt.block_on(run_one_proptest_input(
            &input,
            &client,
            &logctx.log,
        )));
    });

    mgdctx.cleanup().await.expect("mgd cleanup succeeded");
    mgsctx.teardown().await;
    logctx.cleanup_successful();
}

/*
#[tokio::test]
async fn deleteme() {
    let input = TestInput {
        asn: 1687105222,
        bgp_config: BgpConfig {
            asn: 1687105222,
            originate: vec![
                "42.53.174.58/32".parse().unwrap(),
                "4b0b:4469:751b:ee61:5999:3aa5:2c6c:da55/128".parse().unwrap(),
            ],
            shaper: Some("Uዂ𑦼�f𝓔".to_owned()),
            checker: Some(
                "Ⱥ$𐮙{𑘆\u{10a05}\u{ac3}ø瞧{⁰𞹂杁{🚑\"xBజ(Ὼ⁐𑛓'‼;-E\u{11a8c}𐀂H"
                    .to_owned(),
            ),
            max_paths: MaxPathConfig::new(15).unwrap(),
        },
        bgp_peers: BTreeMap::from_iter([
            (
                "iힸe𞺡P%2Ù𝒪\\ݳ𞥕�r𝃰`=`�ਅ`ⶼKA\".".to_owned(),
                vec![BgpPeerConfig {
                    asn: 1687105222,
                    port: ":𑍐".to_owned(),
                    addr: RouterPeerType::Numbered {
                        ip: "56.187.16.16".parse().unwrap(),
                    },
                    hold_time: Some(17243948975950442344),
                    idle_hold_time: None,
                    delay_open: Some(81092252211919734),
                    connect_retry: Some(15085891654825706687),
                    keepalive: None,
                    remote_asn: None,
                    min_ttl: Some(61),
                    md5_auth_key: None,
                    multi_exit_discriminator: Some(262443968),
                    communities: vec![
                        1131908996, 3015443602, 3322325144, 3043049219,
                        3738293565, 2907653003, 517518200, 1005505392,
                        2700338545, 2049059121, 3032448093, 3137690728,
                        242903789, 3626660299, 62908760, 386857107, 1124408887,
                        1175155609, 3209379819, 1755446234, 2880755586,
                        919582531, 2902716127, 2475004085, 2202286701,
                        4253614089, 2786251778, 2476545217, 3063328962,
                        2708678823, 1392298196, 4205700850, 2991701550,
                        2486848942, 1328263316, 4080287857, 1526711698,
                    ],
                    local_pref: None,
                    enforce_first_as: false,
                    allowed_import: ImportExportPolicy::NoFiltering,
                    allowed_export: ImportExportPolicy::Allow(vec![
                        "d5c0:e188:941d:9ac6:65b:7e95:d1ac:41d8/128"
                            .parse()
                            .unwrap(),
                        "22.180.80.202/32".parse().unwrap(),
                    ]),
                    vlan_id: None,
                }],
            ),
            (
                "𚿳ç\u{11c94}{𝔼ﬆX𝕌CU'L$?\\Ѩ/&p\u{dca}+}ਸ<ፙ".to_owned(),
                vec![BgpPeerConfig {
                    asn: 1687105222,
                    port: "🈤\"lx5[&𞹶'¥nvcꫢ[.Ѩ𐤿J`tJ:*𑎈ôv\u{1e135}𑴅🕴".to_owned(),
                    addr: RouterPeerType::Numbered {
                        ip: "70.37.36.183".parse().unwrap(),
                    },
                    hold_time: None,
                    idle_hold_time: Some(3365647035819719550),
                    delay_open: None,
                    connect_retry: None,
                    keepalive: None,
                    remote_asn: Some(1890152383),
                    min_ttl: Some(11),
                    md5_auth_key: Some("_{🛵𐳯¥.k𑑡`9ﶛ𐋰X%ਭDባ".to_owned()),
                    multi_exit_discriminator: Some(2012134954),
                    communities: vec![
                        1988200616, 2111520716, 2959860358, 4264300867,
                        1241973974, 104114769, 3532458273, 2645310555,
                        3141845332, 2503702469, 2696290443, 4118829410,
                        2531731159, 3836146557, 2329526681, 1852413972,
                        753280122, 1254517594, 452862345, 1585352717,
                        1027117877, 2679477255, 3271477130, 3127359201,
                        2976313839, 3069653082, 3362608220, 601882242,
                        1027866936, 3461056991, 1987849923, 3982706391,
                        3080595618, 3284257648, 1132754209, 2893702129,
                        1623756029, 936524079, 1923582932, 4238707894,
                        2184896502, 1636397915, 1457127395, 1670110833,
                        2868422324, 3198909825, 1629387494, 1508514840,
                        2474391343, 2065533251, 1247437220, 2431102649,
                        1315002407, 149724973, 1897669088, 3949101446,
                        624587109, 3009712004, 1974123590, 2727357846,
                        2843685660, 2844439461, 4147989669,
                    ],
                    local_pref: None,
                    enforce_first_as: false,
                    allowed_import: ImportExportPolicy::NoFiltering,
                    allowed_export: ImportExportPolicy::NoFiltering,
                    vlan_id: None,
                }],
            ),
        ]),
    };

    let logctx =
        omicron_test_utils::dev::test_setup_log("proptest_full_reconciliation");
    let mgsctx = gateway_test_utils::setup::test_setup(
        "proptest_full_reconciliation",
        SpPort::One,
    )
    .await;
    let mut mgdctx = omicron_test_utils::dev::maghemite::MgdInstance::start(
        0,
        mgsctx.address().into(),
    )
    .await
    .expect("started mgd");
    let client = Client::new(
        &format!("http://{}", mgdctx.address()),
        logctx.log.clone(),
    );
    let rt = tokio::runtime::Handle::current();

    let status = reconcile(
        &client,
        &input.rack_network_config(),
        ThisSledSwitchSlot::TEST_FAKE,
        &logctx.log,
    )
    .await;

    match status {
        MgdBgpReconcilerStatus::Reconciled {
            bgp_config,
            fanout,
            bad_peer_asns,
        } => {
            assert_matches!(bgp_config, MgdBgpReconcilerApplyResult::Ok);
            assert_matches!(fanout, MgdBgpReconcilerApplyResult::Ok);
            assert_eq!(bad_peer_asns, BTreeSet::new());
        }
        MgdBgpReconcilerStatus::SkippedNoBgpConfig
        | MgdBgpReconcilerStatus::SkippedInvalidBgpConfig { .. } => {
            panic!("unspected status: {status:?}")
        }
    }

    mgdctx.cleanup().await.expect("mgd cleanup succeeded");
    mgsctx.teardown().await;
    logctx.cleanup_successful();
}
*/
