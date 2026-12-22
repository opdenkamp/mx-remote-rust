// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The network preset of the mesh behind a driver proxy: OneIP or AES67.

use std::collections::VecDeque;
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::Mutex;
use std::time::Duration;

use super::link::{preset_set, PresetReport};
use super::Peer;
use crate::runtime::{lock, ControlError, Remote};
use crate::wire::{DeviceUid, SendError};

/// The network preset of a mesh, as its controller names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProxyMeshPreset(pub u8);

impl ProxyMeshPreset {
    /// The units' settings match no preset. Reported only.
    pub const CUSTOM: Self = Self(0);
    /// Audio as OneIP units send it to each other (AES3).
    pub const ONEIP: Self = Self(1);
    /// Audio as AES67.
    pub const AES67: Self = Self(2);
    /// No unit reports a preset. Reported only.
    pub const NONE: Self = Self(0xFF);
}

/// How a controller answered a change of the mesh preset
/// ([`Remote::proxy_set_preset`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProxyPresetStatus(pub u8);

impl ProxyPresetStatus {
    /// Taken.
    pub const TAKEN: Self = Self(0);
    /// The controller does not know the preset.
    pub const UNKNOWN_PRESET: Self = Self(1);
    /// The controller does not lead its mesh.
    pub const NOT_LEADING: Self = Self(2);
    /// It failed.
    pub const FAILED: Self = Self(3);
    /// Some units took it and some did not.
    pub const PARTLY: Self = Self(4);
    /// The controller refuses it from this driver.
    pub const REFUSED: Self = Self(5);
}

/// Where the AES67 stream of an output stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProxyAes67OutputState(pub u8);

impl ProxyAes67OutputState {
    /// The output was sent its stream.
    pub const SENT: Self = Self(0);
    /// It is still to be sent.
    pub const PENDING: Self = Self(1);
    /// Its source has no AES67 stream.
    pub const NO_FLOW: Self = Self(2);
    /// No source is routed to it.
    pub const UNROUTED: Self = Self(3);
}

/// An output of the mesh and its AES67 stream, as the controller reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct ProxyAes67Output {
    /// The unit the output is on. A mesh has one output per unit, so this
    /// names it.
    pub unit: DeviceUid,
    /// The output's place in the controller's table of the mesh's outputs:
    /// the third output is 3. Not a port number of the unit, and it changes
    /// when the mesh's bays are numbered again.
    ///
    /// 0 is the controller's own place. A unit holds it only if it led the
    /// mesh before the controller did.
    pub bay: u16,
    /// Where its stream stands.
    pub state: ProxyAes67OutputState,
}

/// One change waiting for its answer.
#[derive(Debug)]
struct Ask {
    id: u64,
    preset: ProxyMeshPreset,
    answer: SyncSender<ProxyPresetStatus>,
}

/// The changes waiting for the controller's answer, oldest first.
#[derive(Debug, Default)]
pub(super) struct Asks(Mutex<(u64, VecDeque<Ask>)>);

impl Asks {
    /// Hands `status` to the oldest change to `preset` waiting, if any.
    pub(super) fn answer(&self, preset: ProxyMeshPreset, status: ProxyPresetStatus) {
        let mut asks = lock(&self.0);
        if let Some(i) = asks.1.iter().position(|a| a.preset == preset) {
            if let Some(ask) = asks.1.remove(i) {
                let _ = ask.answer.try_send(status);
            }
        }
    }

    /// Sends a change to `preset` with `send`, and waits up to `timeout` for
    /// its answer. `None` when `send` says it did not go.
    fn ask(
        &self,
        preset: ProxyMeshPreset,
        timeout: Duration,
        send: impl FnOnce() -> bool,
    ) -> Option<Option<ProxyPresetStatus>> {
        let (answer, answered) = sync_channel(1);
        let id = {
            // Waiting before it is sent, so no answer comes too early.
            let mut asks = lock(&self.0);
            asks.0 += 1;
            let id = asks.0;
            asks.1.push_back(Ask { id, preset, answer });
            id
        };
        let status = send().then(|| answered.recv_timeout(timeout).ok());
        lock(&self.0).1.retain(|a| a.id != id);
        status
    }
}

impl Peer {
    fn preset(&self) -> PresetReport {
        lock(&self.link).preset().clone()
    }
}

impl Remote {
    /// The network preset of the mesh behind the driver proxy, as its
    /// controller last reported it; every change arrives at
    /// [`on_proxy_mesh_preset`](crate::EventHandler::on_proxy_mesh_preset).
    ///
    /// `None` before the first report, from a controller that reports none
    /// ([`Remote::proxy_preset_supported`]), and outside peer mode. Kept
    /// while the client joins again.
    pub fn proxy_mesh_preset(&self) -> Option<ProxyMeshPreset> {
        self.shared.peer().and_then(|p| p.preset().preset)
    }

    /// The outputs the controller reported with
    /// [`Remote::proxy_mesh_preset`], and where the AES67 stream of each
    /// stands.
    pub fn proxy_aes67_outputs(&self) -> Vec<ProxyAes67Output> {
        self.shared
            .peer()
            .map(|p| p.preset().outputs)
            .unwrap_or_default()
    }

    /// Whether the controller reports and takes a mesh preset. `None` until
    /// it has reported one, or has not within 5 s of the join.
    pub fn proxy_preset_supported(&self) -> Option<bool> {
        self.shared.peer().and_then(|p| p.preset().supported)
    }

    /// Asks the controller to put its mesh on `preset`,
    /// [`ONEIP`](ProxyMeshPreset::ONEIP) or
    /// [`AES67`](ProxyMeshPreset::AES67), and waits up to `timeout` for its
    /// answer: `Ok(None)` when none came. 5 s is enough for a controller to
    /// answer.
    ///
    /// Not to be called from an [`EventHandler`](crate::EventHandler)
    /// callback: the thread that calls those is the one that takes the
    /// answer.
    ///
    /// Refused for any other preset, outside peer mode, while no session is
    /// up, and for a controller known to take none.
    pub fn proxy_set_preset(
        &self,
        preset: ProxyMeshPreset,
        timeout: Duration,
    ) -> Result<Option<ProxyPresetStatus>, ControlError> {
        if !matches!(preset, ProxyMeshPreset::ONEIP | ProxyMeshPreset::AES67) {
            return Err(ControlError::InvalidRequest(
                "a mesh is put on the OneIP or the AES67 preset only",
            ));
        }
        if !self.shared.through_proxy {
            return Err(ControlError::Unsupported(
                "this client does not reach its mesh through a driver proxy",
            ));
        }
        let peer = self.shared.peer().ok_or(SendError::NotConnected)?;
        if peer.preset().supported == Some(false) {
            return Err(ControlError::Unsupported(
                "the controller takes no mesh preset",
            ));
        }
        let answer = peer
            .preset_asks
            .ask(preset, timeout, || peer.send_proxy(&preset_set(preset)));
        Ok(answer.ok_or(SendError::NotConnected)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOON: Duration = Duration::from_millis(10);
    const ONEIP: ProxyMeshPreset = ProxyMeshPreset::ONEIP;
    const AES67: ProxyMeshPreset = ProxyMeshPreset::AES67;

    #[test]
    fn an_answer_goes_to_a_change_to_its_preset() {
        let asks = Asks::default();
        let answered = asks.ask(AES67, SOON, || {
            asks.answer(ONEIP, ProxyPresetStatus::FAILED);
            asks.answer(AES67, ProxyPresetStatus::TAKEN);
            true
        });
        assert_eq!(answered, Some(Some(ProxyPresetStatus::TAKEN)));
    }

    #[test]
    fn answers_go_to_the_oldest_change_first() {
        let asks = Asks::default();
        let mut second = None;
        let first = asks.ask(AES67, SOON, || {
            second = asks.ask(AES67, SOON, || {
                asks.answer(AES67, ProxyPresetStatus::PARTLY);
                asks.answer(AES67, ProxyPresetStatus::TAKEN);
                true
            });
            true
        });
        assert_eq!(first, Some(Some(ProxyPresetStatus::PARTLY)));
        assert_eq!(second, Some(Some(ProxyPresetStatus::TAKEN)));
    }

    /// A change that stops waiting leaves the others waiting.
    #[test]
    fn a_change_given_up_ends_no_other() {
        let asks = Asks::default();
        let first = asks.ask(AES67, SOON, || {
            assert_eq!(asks.ask(ONEIP, SOON, || true), Some(None));
            asks.answer(AES67, ProxyPresetStatus::TAKEN);
            true
        });
        assert_eq!(first, Some(Some(ProxyPresetStatus::TAKEN)));
    }

    /// A change that stopped waiting takes no answer from a later one.
    #[test]
    fn a_change_given_up_takes_no_answer() {
        let asks = Asks::default();
        assert_eq!(asks.ask(AES67, SOON, || true), Some(None));
        assert_eq!(asks.ask(AES67, SOON, || false), None, "not sent");
        let answered = asks.ask(AES67, SOON, || {
            asks.answer(AES67, ProxyPresetStatus::TAKEN);
            true
        });
        assert_eq!(answered, Some(Some(ProxyPresetStatus::TAKEN)));
    }
}
