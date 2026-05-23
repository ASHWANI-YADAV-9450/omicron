// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Version `MCAST_M2P_FORWARDING` of the Sled Agent API.
//!
//! This version adds multicast-to-physical (M2P) mapping and forwarding
//! endpoints, and flattens the VMM-keyed multicast subscription bodies
//! from `InstanceMulticastBody` to `InstanceMulticastMembership`.

pub mod multicast;
