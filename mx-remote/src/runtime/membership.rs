// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The mesh controller this client follows.

use std::time::Instant;

use super::{lock, Remote, Shared};
use crate::types::{MeshMembership, MeshOperation};
use crate::wire::{build_mesh_operation, op, Addressee, DeviceUid, SendError};

impl Remote {
    /// The mesh this client is a member of, to be kept for
    /// [`Config::mesh_membership`](crate::Config::mesh_membership). The token
    /// stays zero on a client that is no
    /// [`Config::v2ip_unit`](crate::Config::v2ip_unit).
    pub fn mesh_membership(&self) -> MeshMembership {
        self.shared.membership()
    }

    /// Sets the mesh controller this client announces it follows: the zero
    /// uid for none, and its own uid while it is the controller.
    ///
    /// The hello then announces mesh membership while there is one, and the
    /// mesh controller role while it is this client and
    /// [`Remote::set_mesh_bays_mapped`] says it has bays. Only the announcement
    /// changes: membership reports, and the units that follow this client,
    /// are the caller's to keep in step. A change is announced at once rather
    /// than at the next scheduled hello.
    ///
    /// A [`Config::v2ip_unit`](crate::Config::v2ip_unit) follows the
    /// controller that takes it in by itself, and reports it. Setting none
    /// there leaves the mesh and tells it so. Its own uid is ignored, as it
    /// never takes the role.
    pub fn set_mesh_controller(&self, controller: DeviceUid) {
        if controller == self.shared.uid && self.shared.own_unit.is_some() {
            return;
        }
        let before = {
            // What a write to this client is judged against.
            let mut state = lock(&self.shared.state);
            let before = std::mem::replace(&mut state.mesh_controller, controller);
            if before != controller {
                state.mesh_token = 0;
            }
            before
        };
        self.shared.follow(before);
    }
}

impl Shared {
    pub(super) fn membership(&self) -> MeshMembership {
        let state = lock(&self.state);
        MeshMembership {
            controller: state.mesh_controller,
            token: state.mesh_token,
        }
    }

    /// Brings everything else in step with the controller the registry holds,
    /// after it was `before`.
    pub(super) fn follow(&self, before: DeviceUid) {
        let controller = lock(&self.state).mesh_controller;
        let changed =
            std::mem::replace(&mut *lock(&self.mesh_controller), controller) != controller;
        #[cfg(feature = "auth")]
        if let Some(auth) = &self.auth {
            crate::auth::lock(auth).set_mesh_controller(controller);
        }
        let unit = self.own_unit.is_some();
        // While it still holds the keys: its old mesh drops what a member
        // sends unsigned.
        if unit && controller.is_zero() && !before.is_zero() {
            let left = MeshOperation::unregister(self.uid, before);
            let _ = self.send(
                &Addressee::Broadcast,
                op::MESH_OPERATION,
                &build_mesh_operation(&left),
            );
        }
        if unit && (controller.is_zero() || !changed) {
            let _ = self.report_membership();
        }
        #[cfg(feature = "auth")]
        if let Some(auth) = &self.auth {
            // Leaving the mesh after its controller's UNREGISTER drops the keys.
            if controller.is_zero() {
                crate::auth::lock(auth).left_mesh(Instant::now());
            }
            self.deliver_auth_events();
        }
        if changed {
            self.announce();
            self.describe_own_unit(Instant::now(), true);
        }
    }

    /// Reports the controller this unit follows, none included, and its
    /// membership token.
    pub(super) fn report_membership(&self) -> Result<(), SendError> {
        let MeshMembership { controller, token } = self.membership();
        let report = MeshOperation::report_membership_with_token(controller, token);
        self.send(
            &Addressee::Broadcast,
            op::MESH_OPERATION,
            &build_mesh_operation(&report),
        )?;
        Ok(())
    }
}
