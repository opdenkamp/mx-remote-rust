// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! What a mesh asks of the OneIP unit this client is.

use super::handlers::{
    audio_format, ipv4_at, read_mesh_operation, stream_source, u16_at, BAY_HIDE_SIZE,
    MANUAL_SWITCH_SIZE, V2IP_CONFIG_SIZE_BASE,
};
use super::Rx;
use crate::state::{State, UnitRequest};
use crate::types::{
    MeshOperation, StreamKind, V2ipRouteTarget, V2ipStreamSource, V2ipStreamSources,
    V2ipStreamsRequest,
};
use crate::wire::{
    op, DeviceUid, MeshOperationFlag, MeshOperationKind, V2IP_INPUT_PORT, V2IP_OUTPUT_PORT,
};

/// The shortest source switch a unit takes: the sink and two addresses.
const SWITCH_SIZE: usize = 24;

/// Queues what the frame asks of the unit this client is, if it is one. A
/// membership change takes effect here, so the next frame is judged by it.
pub(super) fn request(state: &mut State, rx: &Rx<'_>) {
    let Some(bays) = state.own_bays else {
        return;
    };
    let p = rx.frame.payload();
    let commanded = || rx.uid_or_zero(0) == state.uid && state.manages_this_client(rx.sender());
    let asked = match rx.frame.opcode() {
        op::V2IP_SOURCE_SWITCH if bays.output && p.len() >= SWITCH_SIZE && commanded() => {
            UnitRequest::Switch {
                video: ipv4_at(p, 16),
                audio: ipv4_at(p, 20),
            }
        }
        op::V2IP_MANUAL_SRC_SWITCH
            if bays.output && p.len() >= MANUAL_SWITCH_SIZE && commanded() =>
        {
            UnitRequest::Play {
                streams: V2ipStreamSources {
                    uid: DeviceUid::ZERO,
                    video: stream_source(StreamKind::Video, p, 16),
                    audio: stream_source(StreamKind::Audio, p, 24),
                    anc: stream_source(StreamKind::Anc, p, 32),
                    arc: None,
                },
                format: p.get(40..48).and_then(audio_format),
            }
        }
        // A settings write carries no addresses.
        op::V2IP_DEVICE_CFG
            if bays.input
                && p.len() >= V2IP_CONFIG_SIZE_BASE
                && ipv4_at(p, 16).is_multicast()
                && commanded() =>
        {
            let target = |at| {
                let V2ipStreamSource { ip, port, .. } = stream_source(StreamKind::Video, p, at);
                V2ipRouteTarget { ip, port }
            };
            UnitRequest::Streams(V2ipStreamsRequest::Use {
                video: target(16),
                audio: target(24),
                anc: target(32),
            })
        }
        op::BAY_HIDE if p.len() >= BAY_HIDE_SIZE && commanded() => {
            let port = u16_at(p, 16);
            let own = (bays.input && port == u16::from(V2IP_INPUT_PORT))
                || (bays.output && port == u16::from(V2IP_OUTPUT_PORT));
            if !own {
                return;
            }
            UnitRequest::Hide {
                port,
                hidden: rx.frame.boolean(18),
            }
        }
        op::BAY_SIGNAL_STATUS
            if p.is_empty() || (p.len() == 16 && rx.uid_or_zero(0) == state.uid) =>
        {
            UnitRequest::Signal
        }
        op::MESH_OPERATION => {
            let Some(operation) = read_mesh_operation(&rx.frame) else {
                return;
            };
            let sender = rx.sender();
            let picks = match operation.kind {
                MeshOperationKind::REGENERATE_ADDRESSES => Some(V2ipStreamsRequest::Regenerate),
                MeshOperationKind::AUTO_ADDRESSES => Some(V2ipStreamsRequest::Automatic),
                _ => None,
            };
            match picks {
                Some(_) if !bays.input || operation.target != state.uid => return,
                Some(_) if !state.manages_this_client(sender) => return,
                Some(picks) => UnitRequest::Streams(picks),
                None => match membership(state, sender, &operation) {
                    Some(asked) => asked,
                    None => return,
                },
            }
        }
        _ => return,
    };
    state.unit_requests.push(asked);
}

/// Whether `uid` names a unit other than this one: this client never takes
/// the controller role, so a frame giving it that is none of its concern.
fn another_unit(state: &State, uid: DeviceUid) -> bool {
    !uid.is_zero() && *uid.as_bytes() != [0xFF; 16] && uid != state.uid
}

/// Applies a mesh operation that changes which controller this unit follows,
/// as a unit judges it. `None` for one that is not for this unit, or not its
/// sender's to give.
///
/// With mesh keys held and signing on, frame authentication has dropped every
/// such operation that did not verify before it gets here.
fn membership(state: &mut State, sender: DeviceUid, op: &MeshOperation) -> Option<UnitRequest> {
    if state.authority_withheld {
        return None;
    }
    let (followed, token) = (state.mesh_controller, state.mesh_token);
    let managed = state.manages_this_client(sender);
    let for_me = op.target == state.uid;
    let (controller, token) = match op.kind {
        MeshOperationKind::REGISTER
            if for_me && another_unit(state, op.param) && (managed || sender == op.param) =>
        {
            let keeps = op.param == followed && token != 0 && sender != op.param;
            (op.param, if keeps { token } else { op.token })
        }
        // Having left already, it says so whoever asks.
        MeshOperationKind::UNREGISTER if for_me && (managed || followed.is_zero()) => {
            (DeviceUid::ZERO, 0)
        }
        MeshOperationKind::REPLACE if for_me && managed => (DeviceUid::ZERO, 0),
        MeshOperationKind::REPLACE
            if managed && op.target == followed && another_unit(state, op.param) =>
        {
            (op.param, token)
        }
        MeshOperationKind::PROMOTE_CONTROLLER
            if another_unit(state, op.target)
                && (managed || sender == op.target)
                && !kept_by_dedicated(state, op.target) =>
        {
            let corrects = op.flags.has(MeshOperationFlag::PROMOTE_CORRECTIVE);
            if op.param == state.uid {
                if corrects && token != 0 && op.token != 0 && token != op.token {
                    return None;
                }
                let keeps = corrects && token != 0;
                (op.target, if keeps { token } else { op.token })
            } else if op.target == followed
                || op.param == followed
                || (followed.is_zero() && !another_unit(state, op.param))
            {
                (op.target, token)
            } else {
                return None;
            }
        }
        _ => return None,
    };
    if (controller, token) == (followed, state.mesh_token) {
        return Some(UnitRequest::ReportMembership);
    }
    state.mesh_controller = controller;
    state.mesh_token = token;
    Some(UnitRequest::Followed { before: followed })
}

/// Whether the controller this unit follows is a dedicated one that is
/// online, which only another dedicated one takes over from.
fn kept_by_dedicated(state: &State, by: DeviceUid) -> bool {
    let dedicated = |uid| state.device(uid).filter(|d| d.controller_hello.is_some());
    dedicated(state.mesh_controller).is_some_and(|d| d.online) && dedicated(by).is_none()
}
