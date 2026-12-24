// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! What the OneIP unit this client is reports, and what a mesh asks of it.

use super::{BayVideoDetails, V2ipAudioFormat, V2ipRouteTarget, V2ipStreamSources};
use crate::wire::DeviceUid;

/// The signal on the input or the output of the OneIP unit this client is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct V2ipUnitSignal {
    /// The picture. A receiver takes the size from
    /// [`svd`](BayVideoDetails::svd) when it names a mode, so that is 0
    /// unless the picture has that mode's size.
    pub video: BayVideoDetails,
    /// Frames per second, rounded up: 60 for 59.94.
    pub frame_rate: u16,
    /// Whether the actual rate is that over 1.001.
    pub non_integer: bool,
    /// The sound, `None` without any. It is reported as LPCM.
    pub audio: Option<V2ipAudioFormat>,
}

impl V2ipUnitSignal {
    /// A signal with this picture and rate, and no sound.
    pub fn new(video: BayVideoDetails, frame_rate: u16) -> Self {
        Self {
            video,
            frame_rate,
            ..Self::default()
        }
    }
}

/// What the output of the OneIP unit this client is plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct V2ipUnitRoute {
    /// The groups to play, and the unit the video is of: the zero uid when no
    /// unit reports the address.
    pub streams: V2ipStreamSources,
    /// The unit whose input the audio is of: the zero uid when no unit's
    /// input has it, as for another output's audio return.
    pub audio_source: DeviceUid,
    /// The audio's format, when the route names one.
    pub audio_format: Option<V2ipAudioFormat>,
}

impl V2ipUnitRoute {
    /// A route to these streams, video and audio both of
    /// [`uid`](V2ipStreamSources::uid).
    pub fn new(streams: V2ipStreamSources) -> Self {
        Self {
            streams,
            audio_source: streams.uid,
            audio_format: None,
        }
    }
}

/// What a mesh asks about the groups the input of the OneIP unit this client
/// is sends to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum V2ipStreamsRequest {
    /// Send to these groups.
    Use {
        /// The group for the video.
        video: V2ipRouteTarget,
        /// The group for the audio, the unspecified address for none.
        audio: V2ipRouteTarget,
        /// The group for the ancillary data, the unspecified address for
        /// none.
        anc: V2ipRouteTarget,
    },
    /// Drop every group in use and pick new ones.
    Regenerate,
    /// Pick the groups rather than use assigned ones, keeping those that are
    /// usable.
    Automatic,
}

/// The mesh a OneIP unit is a member of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MeshMembership {
    /// The controller it follows, the zero uid for none.
    pub controller: DeviceUid,
    /// The membership token that controller gave it, zero for none.
    pub token: u32,
}
