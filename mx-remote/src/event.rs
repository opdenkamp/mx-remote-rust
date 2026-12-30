// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Events and the handler that receives them.

use crate::types::*;
use crate::wire::{
    BayUid, DeviceUid, EdidProfile, LinkFeature, MeshReplaceResult, RcAction, RcKey, RcType,
    V2ipFpgaFeature,
};

/// Declares the event set.
///
/// One declaration produces the [`Event`] enum, the [`EventHandler`] trait and
/// the dispatch that connects them, so a new event cannot reach the enum
/// without reaching the trait, and cannot be dispatched without fanning in to
/// the generic update. The fan-in is written once here rather than repeated at
/// each call site.
///
/// The section an event is declared in decides what it fans in to: `device`
/// events reach `on_device_update`, `bay` events reach `on_bay_update`, and
/// `bay_and_device` events reach both. A link change concerns the bay and the
/// device that owns it, which is why it is neither of the first two.
macro_rules! events {
    (
        device {
            $( $(#[$dmeta:meta])* $dvariant:ident => $dmethod:ident ( $($darg:ident : $dty:ty),* ); )*
        }
        bay {
            $( $(#[$bmeta:meta])* $bvariant:ident => $bmethod:ident ( $($barg:ident : $bty:ty),* ); )*
        }
        bay_and_device {
            $( $(#[$lmeta:meta])* $lvariant:ident => $lmethod:ident ( $($larg:ident : $lty:ty),* ); )*
        }
    ) => {
        /// Something that changed, or a request that arrived.
        ///
        /// Events are collected while the state lock is held and dispatched
        /// after it is released, so a handler may call back into the library.
        #[derive(Clone, Debug, PartialEq)]
        #[non_exhaustive]
        pub enum Event {
            $(
                $(#[$dmeta])*
                $dvariant {
                    /// The device the event concerns.
                    device: DeviceUid,
                    $( #[allow(missing_docs)] $darg: $dty, )*
                },
            )*
            $(
                $(#[$bmeta])*
                $bvariant {
                    /// The bay the event concerns.
                    bay: BayUid,
                    $( #[allow(missing_docs)] $barg: $bty, )*
                },
            )*
            $(
                $(#[$lmeta])*
                $lvariant {
                    /// The bay the event concerns.
                    bay: BayUid,
                    $( #[allow(missing_docs)] $larg: $lty, )*
                },
            )*
        }

        /// Receives events.
        ///
        /// Every method has a no-op default, so an implementation names only
        /// the events it cares about. Handlers run one at a time from the
        /// thread that produced the event, with no lock held: calling back into
        /// the library from one is safe, but blocking for long stalls the
        /// receive path.
        #[allow(unused_variables)]
        pub trait EventHandler: Send + Sync {
            $(
                $(#[$dmeta])*
                fn $dmethod(&self, device: DeviceUid $(, $darg: $dty)*) {}
            )*
            $(
                $(#[$bmeta])*
                fn $bmethod(&self, bay: BayUid $(, $barg: $bty)*) {}
            )*
            $(
                $(#[$lmeta])*
                fn $lmethod(&self, bay: BayUid $(, $larg: $lty)*) {}
            )*

            /// Fired after every device-level event above.
            fn on_device_update(&self, device: DeviceUid) {}

            /// Fired after every bay-level event above.
            fn on_bay_update(&self, bay: BayUid) {}

            /// Reading the source addresses of hellos
            /// ([`Config::capture_hello_mac`](crate::Config::capture_hello_mac))
            /// failed and stopped: each [`DeviceInfo::mac`](crate::DeviceInfo::mac)
            /// keeps its value until [`Remote::start`](crate::Remote::start)
            /// opens it again.
            fn on_hello_capture_stopped(&self, error: &std::io::Error) {}

            /// A frame on the mesh, whole, for a caller relaying the mesh
            /// elsewhere ([`crate::raw`]).
            ///
            /// - [`Received`](crate::raw::Direction::Received): every
            ///   datagram a mesh endpoint receives that a unit would take
            ///   ([`FrameHeader::parse_accepted`](crate::raw::FrameHeader::parse_accepted)),
            ///   before the copy arriving by the other endpoint is dropped,
            ///   with the endpoint it came in on. One sent from an address of
            ///   this host is left out: it is this client's own coming back,
            ///   or another client's on this host.
            /// - [`Sent`](crate::raw::Direction::Sent): every frame this
            ///   client builds and writes to a mesh endpoint, once for each
            ///   endpoint it goes by. A frame handed to
            ///   [`Remote::send_raw`](crate::Remote::send_raw) is left out,
            ///   its caller having it already.
            ///
            #[cfg_attr(
                feature = "auth",
                doc = "While this client authenticates frames, each comes here as it"
            )]
            #[cfg_attr(
                feature = "auth",
                doc = "would have arrived or gone unsigned, after the checks a signed"
            )]
            #[cfg_attr(
                feature = "auth",
                doc = "frame passes; one frame authentication drops never comes."
            )]
            #[cfg_attr(
                feature = "auth",
                doc = "[`on_mesh_frame_auth`](Self::on_mesh_frame_auth) says which"
            )]
            #[cfg_attr(feature = "auth", doc = "were signed.")]
            #[cfg_attr(feature = "auth", doc = "")]
            ///
            /// Nothing an announce interface carries
            /// ([`Config::announce_interfaces`](crate::Config::announce_interfaces))
            /// comes here. It runs on the thread that received or sent the
            /// frame, a receive thread or the caller's own, so it should copy
            /// the frame and return.
            fn on_mesh_frame(
                &self,
                frame: &[u8],
                direction: crate::raw::Direction,
                endpoint: crate::raw::Endpoint,
            ) {
            }

            /// [`on_mesh_frame`](Self::on_mesh_frame) while this client
            /// authenticates frames ([`Config::auth`](crate::Config::auth)),
            /// with whether the frame was signed: received, that its tag
            /// verified; sent, that this client signed it.
            ///
            /// The default hands the frame to `on_mesh_frame`.
            #[cfg(feature = "auth")]
            fn on_mesh_frame_auth(
                &self,
                frame: &[u8],
                direction: crate::raw::Direction,
                endpoint: crate::raw::Endpoint,
                signed: bool,
            ) {
                let _ = signed;
                self.on_mesh_frame(frame, direction, endpoint);
            }

            /// Where this client's pairing with and join to a controller's
            /// driver proxy stand ([`Config::proxy`](crate::Config::proxy)):
            /// called on every answer to a join, on each change in the answer
            /// to a pairing request, when either goes unanswered, when
            /// pairing stops, when a session ends, and when the controller
            /// shows a key or version this client does not take.
            #[cfg(feature = "proxy")]
            fn on_proxy_join_status(&self, status: crate::ProxyJoinStatus) {}

            /// The controller of the driver proxy reported another network
            /// preset for its mesh, or another state of an output's AES67
            /// stream ([`Remote::proxy_mesh_preset`](crate::Remote::proxy_mesh_preset)).
            /// `None` and no outputs when it reports none.
            #[cfg(feature = "proxy")]
            fn on_proxy_mesh_preset(
                &self,
                preset: Option<crate::ProxyMeshPreset>,
                outputs: &[crate::ProxyAes67Output],
            ) {
            }

            /// The mesh told the output of the OneIP unit this client is
            /// ([`Config::v2ip_unit`](crate::Config::v2ip_unit)) to play
            /// this, `None` for nothing. It has been reported as the unit's
            /// route already. Called for the route it has already too, which
            /// is how one is asked for again.
            fn on_v2ip_unit_route(&self, route: Option<crate::V2ipUnitRoute>) {}

            /// The mesh asks the input of the OneIP unit this client is to
            /// send to other groups.
            /// [`Remote::set_v2ip_unit`](crate::Remote::set_v2ip_unit) with
            /// the groups it sends to from then on answers it. Not called for
            /// the groups it reports already.
            fn on_v2ip_unit_streams(&self, request: crate::V2ipStreamsRequest) {}

            /// The mesh asks the OneIP unit this client is to hide one of its
            /// bays from the user interface, or to show it again: port 0 for
            /// the input, 127 for the output.
            /// [`Remote::set_v2ip_unit`](crate::Remote::set_v2ip_unit) with
            /// that bay's `hidden` answers it; until then the bay is reported
            /// as it was, and a controller that sees no change soon gives up.
            /// To be kept for the next start.
            fn on_v2ip_unit_hide(&self, port: u16, hidden: bool) {}

            /// The mesh took in the OneIP unit this client is, moved it to
            /// another controller or token, or let it go. To be kept for
            /// [`Config::mesh_membership`](crate::Config::mesh_membership).
            fn on_mesh_membership(&self, membership: crate::MeshMembership) {}

            /// Something frame authentication reports
            /// ([`Config::auth`](crate::Config::auth)).
            #[cfg(feature = "auth")]
            fn on_auth(&self, event: crate::AuthEvent) {}
        }

        impl Event {
            /// The bay a bay-level event concerns.
            fn bay(&self) -> Option<BayUid> {
                match self {
                    $( Self::$bvariant { bay, .. } => Some(*bay), )*
                    _ => None,
                }
            }

            /// This bay-level event about another bay.
            pub(crate) fn for_bay(&self, to: BayUid) -> Self {
                let mut event = self.clone();
                match &mut event {
                    $( Self::$bvariant { bay, .. } => *bay = to, )*
                    _ => {}
                }
                event
            }

            /// Delivers this event to `handler`, then the generic update it
            /// fans in to.
            pub(crate) fn dispatch(self, handler: &dyn EventHandler) {
                match self {
                    $(
                        Self::$dvariant { device $(, $darg)* } => {
                            handler.$dmethod(device $(, $darg)*);
                            handler.on_device_update(device);
                        }
                    )*
                    $(
                        Self::$bvariant { bay $(, $barg)* } => {
                            handler.$bmethod(bay $(, $barg)*);
                            handler.on_bay_update(bay);
                        }
                    )*
                    $(
                        Self::$lvariant { bay $(, $larg)* } => {
                            handler.$lmethod(bay $(, $larg)*);
                            handler.on_bay_update(bay);
                            handler.on_device_update(bay.device);
                        }
                    )*
                }
            }
        }
    };
}

impl Event {
    /// The bay whose state this event says changed, for a change the mesh
    /// bays standing for that bay share. A bay's registration and the
    /// requests that arrive on it concern that bay alone.
    pub(crate) fn mirrored_bay(&self) -> Option<BayUid> {
        match self {
            Self::BayRegistered { .. }
            | Self::KeyPressed { .. }
            | Self::ActionReceived { .. }
            | Self::VolumeStep { .. }
            | Self::AudioClipped { .. }
            | Self::IrCaptured { .. } => None,
            _ => self.bay(),
        }
    }
}

/// Ignores every event.
///
/// The handler a client that only reads state through [`Remote`] needs, since
/// the trait is not optional and its methods all default to nothing.
///
/// [`Remote`]: crate::Remote
impl EventHandler for () {}

events! {
    device {
        /// The device's configuration changed.
        DeviceConfigChanged => on_device_config_changed();
        /// The device has reported every part of its configuration.
        DeviceConfigComplete => on_device_config_complete();
        /// The device started or stopped answering.
        DeviceOnlineChanged => on_device_online_changed(online: bool);
        /// The device was forgotten, as a unit forgets one: nothing was heard
        /// from it for three times the silence that takes it offline. It is
        /// no longer listed, and a hello from it later registers it as a new
        /// device.
        DeviceUnregistered => on_device_unregistered();
        /// The device reported new temperatures.
        DeviceTemperatureChanged => on_device_temperature_changed(temperatures: Vec<i8>);
        /// A firmware component reported its version.
        FirmwareVersionChanged => on_firmware_version_changed(version: FirmwareVersion);
        /// The device reported a system status.
        SystemStatusChanged => on_system_status_changed(status: u16, message: String);
        /// A network port reported its link state.
        NetworkStatusChanged => on_network_status_changed(status: NetworkPortStatus);
        /// The device reported OneIP statistics.
        V2ipStatsChanged => on_v2ip_stats_changed(stats: V2ipDeviceStats);
        /// The streams the device's source bays advertise changed.
        V2ipSourcesChanged => on_v2ip_sources_changed(sources: Vec<V2ipStreamSources>);
        /// The device's OneIP encoder configuration changed.
        V2ipDetailsChanged => on_v2ip_details_changed(details: DeviceV2ipDetails);
        /// The streams the device's sink is subscribed to changed. A request
        /// addressed to it fires this too - see [`DeviceV2ipSink`].
        V2ipSinkChanged => on_v2ip_sink_changed(sink: DeviceV2ipSink);
        /// A multiviewer reported its state.
        MultiviewerStatusChanged => on_multiviewer_status_changed(status: MultiviewerStatus);
        /// The device reported a different audio endpoint tree, or an
        /// endpoint's status or its AES67 export changed, or that export was
        /// dropped because the device may have restarted
        /// ([`AudioEndpoints::aes67`]).
        AudioEndpointsChanged => on_audio_endpoints_changed(endpoints: AudioEndpoints);
        /// The device reported its mesh master for the first time, or a
        /// different one, or flagged lost settings differently
        /// ([`DeviceInfo::mesh_membership_lost`](crate::DeviceInfo::mesh_membership_lost)),
        /// or carried a different membership token
        /// ([`DeviceInfo::mesh_membership_token`](crate::DeviceInfo::mesh_membership_token)).
        /// A first report naming none fires too, which is what tells a device
        /// in no mesh from one that has not reported yet.
        MeshMasterChanged => on_mesh_master_changed(master: DeviceUid);
        /// The device announced itself as a mesh controller differently.
        MeshControllerReportChanged => on_mesh_controller_report_changed(report: MeshControllerReport);
        /// The device sent a mesh operation other than a membership or
        /// controller report, which [`Event::MeshMasterChanged`] and
        /// [`Event::MeshControllerReportChanged`] cover. A client that is a
        /// OneIP unit ([`Config::v2ip_unit`](crate::Config::v2ip_unit)) acts
        /// on those that concern it by itself.
        MeshOperationReceived => on_mesh_operation_received(operation: MeshOperation);
        /// A unit outside any mesh asked which units it can replace. A
        /// controller answers with its offline units, and a member whose
        /// controller is offline with that controller.
        MeshReplaceQueried => on_mesh_replace_queried();
        /// The device listed units this client can ask it to have replaced:
        /// the whole list it has sent so far, which
        /// [`Remote::mesh_replaceable`](crate::Remote::mesh_replaceable) also
        /// reads.
        MeshReplaceUnitsReceived => on_mesh_replace_units_received(units: MeshReplaceUnits);
        /// A unit outside any mesh asked the device to replace `unit` with
        /// it.
        MeshReplaceRequested => on_mesh_replace_requested(unit: DeviceUid);
        /// The device answered this client's request to replace `unit`.
        MeshReplaceAnswered => on_mesh_replace_answered(unit: DeviceUid, result: MeshReplaceResult);
        /// The device announced a different length or crc32 of its kept
        /// settings.
        MeshConfigDigestChanged => on_mesh_config_digest_changed(digest: MeshConfigDigest);
        /// The device asked for the kept settings of `subject`: its own when
        /// it is the addressee, otherwise the copy the addressee keeps.
        MeshConfigRequested => on_mesh_config_requested(subject: DeviceUid);
        /// The device sent a unit's kept settings whole, which
        /// [`Remote::mesh_config`](crate::Remote::mesh_config) also reads.
        MeshConfigReceived => on_mesh_config_received(config: MeshConfig);
        /// The controller this client follows told it to take these kept
        /// settings, and reset every other one to its default.
        MeshConfigSetRequested => on_mesh_config_set_requested(settings: Vec<MeshSetting>);
        /// The device asked for the numbering of controller `subject`: its own
        /// when it is the addressee and controller, otherwise the copy the
        /// addressee keeps.
        MeshBaysRequested => on_mesh_bays_requested(subject: DeviceUid);
        /// The device sent a controller's numbering whole, which
        /// [`Remote::mesh_bays`](crate::Remote::mesh_bays) also reads.
        MeshBaysReceived => on_mesh_bays_received(bays: MeshBays);
        /// The port metadata this client holds changed: the device sent it,
        /// or an index from it dropped a port it no longer names, or this
        /// client set it itself. No fields means the port's was removed.
        /// [`Remote::port_metadata`](crate::Remote::port_metadata) also reads
        /// it.
        PortMetadataChanged => on_port_metadata_changed(metadata: PortMetadata);
        /// The long name of `port` this client holds changed, `None` when it
        /// was removed. [`Remote::port_long_name`](crate::Remote::port_long_name)
        /// also reads it.
        PortLongNameChanged => on_port_long_name_changed(port: MeshPort, name: Option<String>);
        /// The generation of the port metadata this client holds changed:
        /// it took the device's index whole, or set metadata itself. What a
        /// controller persists, with
        /// [`Remote::port_metadata_store`](crate::Remote::port_metadata_store).
        PortMetadataGenerationChanged => on_port_metadata_generation_changed(generation: u32);
        /// The device sent a `CONTROLLER_STATE` hello other than its last: it
        /// is a dedicated controller, such as a router, which
        /// [`DeviceInfo::dedicated_controller`](crate::DeviceInfo::dedicated_controller)
        /// says from then on, and
        /// [`Remote::controller_hello`](crate::Remote::controller_hello) reads.
        ControllerHelloChanged => on_controller_hello_changed(hello: ControllerHello);
        /// A part of the device's state that
        /// [`Remote::pull_controller_part`](crate::Remote::pull_controller_part)
        /// asked for arrived whole, its crc32 matching.
        ControllerPartReceived => on_controller_part_received(part: u8, generation: u32, bytes: Vec<u8>);
        /// A pull of a part of the device's state ended without it: the device
        /// no longer holds that generation, sent a part other than the one
        /// asked for, went offline, or sent nothing through ten asks in a row.
        ControllerPartFailed => on_controller_part_failed(part: u8, generation: u32);
        /// The device reported its view of the mesh topology.
        TopologyChanged => on_topology_changed(topology: Vec<TopologyEntry>);
        /// A ProAmp8 reported its Dolby settings.
        AmpDolbySettingsChanged => on_amp_dolby_settings_changed(settings: AmpDolbySettings);
        /// A ProAmp8 reported whether it restores its volumes on startup.
        AmpVolumeBackupChanged => on_amp_volume_backup_changed(enabled: bool);
        /// Installer setup was completed or cleared.
        SetupStatusChanged => on_setup_status_changed(completed: bool);
        /// The installer id changed.
        InstallerIdChanged => on_installer_id_changed(installer_id: u16);
        /// The sink was told to show a window.
        TilingChanged => on_tiling_changed(tiling: V2ipTilingConfig);
        /// The device reported what its video processor supports.
        V2ipFeaturesChanged => on_v2ip_features_changed(features: V2ipFpgaFeature);
        /// The device's settings changed.
        V2ipDeviceSettingsChanged => on_v2ip_device_settings_changed(settings: V2ipDeviceSettings);
        /// The device reported a different VLAN configuration.
        V2ipVlanChanged => on_v2ip_vlan_changed(vlan: V2ipVlan);
        /// The output reported something different about what it plays from
        /// a session description.
        V2ipSinkSdpChanged => on_v2ip_sink_sdp_changed(sdp: V2ipSinkSdp);
        /// The output reported a different session description it plays, or
        /// that it plays none.
        V2ipSinkDescriptionChanged => on_v2ip_sink_description_changed(description: Option<String>);
        /// The source unit reported its streams or its live preview encrypted
        /// differently, or may have restarted since it reported.
        V2ipPrivacyChanged => on_v2ip_privacy_changed(privacy: Option<V2ipPrivacy>);
        /// The management unit sent a new overlay sync.
        OsdSyncChanged => on_osd_sync_changed(sync: OsdSync);
        /// The unit reported something different about the overlay sync it
        /// takes.
        OsdSyncReportChanged => on_osd_sync_report_changed(report: OsdSyncReport);
        /// The unit asked for an overlay sync, or for settings of one.
        OsdSyncRequested => on_osd_sync_requested(request: OsdSyncRequest);
        /// The management unit sent one setting of an overlay sync to a unit.
        OsdSyncSettingReceived => on_osd_sync_setting_received(setting: OsdSyncSetting);
        /// The unit reported something different about the message on its
        /// output.
        OsdMessageChanged => on_osd_message_changed(message: OsdMessage);
        /// The device became a proxy controller, a OneIP controller a driver
        /// can join to reach the mesh behind it (`announced`), or stopped
        /// being one. It is one while it announces its driver proxy, and
        /// stops 30 s after its last announcement. Anyone can announce under
        /// any uid, so being one proves nothing.
        ProxyControllerChanged => on_proxy_controller_changed(announced: bool);
        /// The unit reported a different status.
        UnitStatusChanged => on_unit_status_changed(status: UnitStatus);
        /// The device reported a different PTP state, or stopped reporting
        /// one.
        V2ipPtpChanged => on_v2ip_ptp_changed(ptp: Option<V2ipPtpState>);
        /// The device reported a different downmix, or stopped reporting
        /// one.
        V2ipDownmixChanged => on_v2ip_downmix_changed(downmix: Option<V2ipDownmix>);
        /// The device reported a different locale, or stopped reporting one.
        V2ipLocaleChanged => on_v2ip_locale_changed(locale: Option<String>);
        /// The device reported a different live preview group, or stopped
        /// reporting one.
        V2ipPreviewChanged => on_v2ip_preview_changed(preview: Option<std::net::Ipv4Addr>);
        /// The sink reported its test card.
        V2ipTestcardChanged => on_v2ip_testcard_changed(testcard: V2ipTestcard);
        /// The device announced a different time zone for its mesh.
        TimeZoneChanged => on_time_zone_changed(time_zone: TimeZone);
        /// A source bay's remote-control configuration changed.
        RcSettingsChanged => on_rc_settings_changed(settings: RcSettings);
        /// A OneIP device was linked to a remote peer.
        V2ipLinkChanged => on_v2ip_link_changed(target: DeviceUid);
        /// A multiviewer command arrived.
        MultiviewerCommand => on_multiviewer_command(command: MultiviewerCommand);
        /// Management asked the device to route a source endpoint to one of
        /// its sink endpoints. Its next audio report says what it did.
        AudioSelectInput => on_audio_select_input(change: AudioChangeSource);
        /// Management asked the device to mute or unmute one of its audio
        /// endpoints.
        AudioEndpointMute => on_audio_endpoint_mute(endpoint: u16, muted: bool);
        /// Management asked the device to set one of its endpoints' trigger.
        AudioEndpointTrigger => on_audio_endpoint_trigger(endpoint: u16, active: bool);
        /// Management asked the device to lock or unlock one of its endpoints'
        /// audio source.
        AudioEndpointLock => on_audio_endpoint_lock(endpoint: u16, locked: bool);
        /// Management asked the device to set one of its endpoints' volume,
        /// which no unit acts on.
        AudioEndpointVolume => on_audio_endpoint_volume(endpoint: u16, volume: u32);
        /// A peer asked this client, or every device, to announce itself.
        DiscoverRequest => on_discover_request();
        /// A peer asked a device to switch a sink.
        SetRouteRequested => on_set_route_requested(request: SetRouteRequest);
        /// A peer asked a device for its EDID.
        EdidRequested => on_edid_requested(request: EdidRequest);
        /// A device answered with its EDID.
        EdidReceived => on_edid_received(edid: EdidRecord);
        /// Management asked a device to rename a bay, as a unit takes it. An
        /// empty name, which asks the bay's owner to reset it to its default,
        /// is reported only when this client owns the bay.
        BayNameChangeRequested => on_bay_name_change_requested(change: BayNameChange);
        /// A peer asked a device to switch its EDID profile. One for this
        /// client is reported only from management: the controller it
        /// follows, or a management application.
        EdidProfileChangeRequested => on_edid_profile_change_requested(change: EdidProfileChange);
        /// A peer asked a device to reboot. One for this client or for every
        /// unit is reported only from management: the controller this client
        /// follows, or a management application.
        RebootRequested => on_reboot_requested(request: RebootRequest);
        /// A peer sent a command to one unit. One for this client is reported
        /// only from management: the controller it follows, or a management
        /// application.
        UnitCommandRequested => on_unit_command_requested(command: UnitCommand);
        /// A peer asked devices to factory-reset. One for this client or for
        /// every unit is reported only from management: the controller this
        /// client follows, or a management application.
        FactoryResetRequested => on_factory_reset_requested(request: FactoryResetRequest);
        /// A device told every unit to check for new firmware now.
        MonitoringPulse => on_monitoring_pulse();
        /// Management asked every unit to upgrade its FPGA: the controller
        /// this client follows, or a management application.
        UpgradeFpgaRequested => on_upgrade_fpga_requested();
        /// A peer asked a device to re-detect its bays.
        DetectBaysRequested => on_detect_bays_requested();
        /// A peer asked a sink to enter or leave power save. One for this
        /// client or for every unit is reported only from management: the
        /// controller this client follows, or a management application.
        PowerSaveRequested => on_power_save_requested(request: V2ipPowerSaveRequest);
        /// A peer asked a device to send a remote-control key.
        KeyTransmitRequested => on_key_transmit_requested(request: KeyTransmitRequest);
        /// A peer asked a device to perform a remote-control action.
        ActionTransmitRequested => on_action_transmit_requested(request: ActionTransmitRequest);
        /// A peer asked a device to blast raw infrared.
        IrTransmitRequested => on_ir_transmit_requested(request: IrTransmitRequest);
        /// Multicast groups were added to or removed from the list automatic
        /// address assignment avoids.
        BlacklistChanged => on_blacklist_changed(change: V2ipBlacklistChange);
        /// A video wall command arrived.
        VideoWallCommand => on_video_wall_command(command: VideoWallCommand);
        /// An application sent a message under its own vendor id. `device`
        /// is the sender.
        ///
        /// A message from a sender this client has not yet heard announce
        /// itself is dropped, as every frame is, and this client never
        /// receives its own.
        ThirdPartyMessage => on_third_party_message(message: ThirdPartyMessage);
    }
    bay {
        /// A bay was seen for the first time.
        BayRegistered => on_bay_registered();
        /// The bay's routed video source changed.
        VideoSourceChanged => on_video_source_changed(source: Option<BayUid>);
        /// The bay's routed audio source changed.
        AudioSourceChanged => on_audio_source_changed(source: Option<BayUid>);
        /// The output was routed on its own unit, by the unit's API, IR, CEC
        /// or a unit other than the mesh controller, rather than by the
        /// controller or a route the unit restored itself. Raised for every
        /// such route, after the sources it names are applied, even when
        /// they are the sources the output had: a mesh controller keeping
        /// linked outputs on one route follows each. Units before protocol
        /// 0x36 flag no route.
        OwnRouteReported => on_own_route_reported();
        /// The bay's volume or mute state changed.
        VolumeChanged => on_volume_changed(volume: VolumeMuteStatus);
        /// The attached device's power state changed.
        PowerChanged => on_power_changed(power: PowerStatus);
        /// A power command went out, or ended: the unit reported the power
        /// it asked for, or did not in time.
        /// [`BayInfo::power_transition`](crate::BayInfo::power_transition)
        /// reads the same.
        PowerTransitionChanged => on_power_transition_changed(transition: Option<PowerStatus>);
        /// The bay was renamed.
        NameChanged => on_name_changed(name: String);
        /// A signal appeared or disappeared.
        SignalDetectedChanged => on_signal_detected_changed(detected: bool);
        /// The bay started or stopped reporting a fault.
        FaultyChanged => on_faulty_changed(faulty: bool);
        /// The bay was hidden or shown.
        HiddenChanged => on_hidden_changed(hidden: bool);
        /// The amplifier zone the bay drives was powered on or off.
        ZonePoweredChanged => on_zone_powered_changed(powered: bool);
        /// The HDBaseT link came up or went down.
        HdbtConnectedChanged => on_hdbt_connected_changed(connected: bool);
        /// The signal format description changed.
        SignalTypeChanged => on_signal_type_changed(signal_type: String);
        /// Hot-plug detect was asserted or released.
        HpdDetectedChanged => on_hpd_detected_changed(detected: bool);
        /// A CEC device answered or stopped answering.
        CecDetectedChanged => on_cec_detected_changed(detected: bool);
        /// The audio return channel changed.
        ArcChanged => on_arc_changed(arc: ArcStatus);
        /// The input's EDID profile changed.
        EdidProfileChanged => on_edid_profile_changed(profile: EdidProfile);
        /// The input's remote-control type changed.
        RcTypeChanged => on_rc_type_changed(rc_type: RcType);
        /// A remote-control key was pressed on the bay.
        KeyPressed => on_key_pressed(key: RcKey);
        /// A remote-control action was received on the bay.
        ActionReceived => on_action_received(action: RcAction);
        /// The bay started or stopped mirroring another output.
        MirrorStatusChanged => on_mirror_status_changed(mirror: BayMirrorStatus);
        /// A ProAmp8 zone's settings changed.
        AmpZoneSettingsChanged => on_amp_zone_settings_changed(settings: AmpZoneSettings);
        /// A volume step was requested on the bay.
        VolumeStep => on_volume_step(up: bool);
        /// The bay reported its audio clip level: zero when clipping ended.
        /// Raised for every report, repeats included.
        AudioClipped => on_audio_clip(clip: AudioClip);
        /// The clip level held for the bay changed:
        /// [`BayInfo::clip_level`](crate::BayInfo::clip_level). `None` when
        /// it was dropped because the device went offline or may have
        /// restarted.
        AudioClipChanged => on_audio_clip_changed(level: Option<u8>);
        /// Raw infrared was captured on the bay.
        IrCaptured => on_ir_captured(capture: IrCapture);
        /// The devices filtered out of this sink's picker changed.
        FilteredDevicesChanged => on_filtered_devices_changed(filtered: Vec<DeviceUid>);
        /// The audio endpoint the bay carries changed.
        AudioEndpointChanged => on_audio_endpoint_changed(endpoint: u8);
        /// The bay's OneIP encoder was enabled or disabled.
        EncoderDisabledChanged => on_encoder_disabled_changed(disabled: bool);
        /// The bay's OneIP decoder was enabled or disabled.
        DecoderDisabledChanged => on_decoder_disabled_changed(disabled: bool);
        /// The input's source reported different content, empty when it
        /// shows none.
        ContentChanged => on_content_changed(content: Vec<BayContentField>);
    }
    bay_and_device {
        /// The bay was linked to a bay on another device.
        ///
        /// `linked_serial` is the serial of the device at the other end of the
        /// link, and `bay_name` the name of the bay whose link record changed:
        /// this bay on the device that reported the change, and the far bay on
        /// its peer. Both ends are told, so both fire.
        BayLinked => on_bay_linked(linked_serial: String, bay_name: String, features: LinkFeature);
        /// The bay's link to another device was removed.
        ///
        /// The arguments describe the link that was removed, and mean what
        /// they do on [`Event::BayLinked`].
        BayUnlinked => on_bay_unlinked(linked_serial: String, bay_name: String);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Recorder {
        calls: Mutex<Vec<String>>,
    }

    impl Recorder {
        fn record(&self, what: &str) {
            if let Ok(mut calls) = self.calls.lock() {
                calls.push(what.to_owned());
            }
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().map(|c| c.clone()).unwrap_or_default()
        }
    }

    impl EventHandler for Recorder {
        fn on_power_changed(&self, _bay: BayUid, power: PowerStatus) {
            self.record(&format!("power={power}"));
        }

        fn on_setup_status_changed(&self, _device: DeviceUid, completed: bool) {
            self.record(&format!("setup={completed}"));
        }

        fn on_bay_update(&self, _bay: BayUid) {
            self.record("bay_update");
        }

        fn on_device_update(&self, _device: DeviceUid) {
            self.record("device_update");
        }
    }

    const DEVICE: DeviceUid = DeviceUid::from_array([9; 16]);

    #[test]
    fn a_bay_event_fires_its_own_method_then_the_generic_bay_update() {
        let recorder = Recorder::default();
        Event::PowerChanged {
            bay: BayUid::new(DEVICE, 3),
            power: PowerStatus::On,
        }
        .dispatch(&recorder);
        assert_eq!(recorder.calls(), ["power=on", "bay_update"]);
    }

    #[test]
    fn a_device_event_fires_its_own_method_then_the_generic_device_update() {
        let recorder = Recorder::default();
        Event::SetupStatusChanged {
            device: DEVICE,
            completed: true,
        }
        .dispatch(&recorder);
        assert_eq!(recorder.calls(), ["setup=true", "device_update"]);
    }

    #[test]
    fn a_link_event_fires_both_generic_updates() {
        let recorder = Recorder::default();
        Event::BayUnlinked {
            bay: BayUid::new(DEVICE, 3),
            linked_serial: "AB1234".to_owned(),
            bay_name: "Output 1".to_owned(),
        }
        .dispatch(&recorder);
        assert_eq!(recorder.calls(), ["bay_update", "device_update"]);
    }

    #[test]
    fn an_event_a_handler_does_not_name_still_fires_the_generic_update() {
        let recorder = Recorder::default();
        Event::MonitoringPulse { device: DEVICE }.dispatch(&recorder);
        assert_eq!(
            recorder.calls(),
            ["device_update"],
            "the default no-op must not swallow the fan-in"
        );
    }
}
